//! Extra behavior tests for OPS-0903 alert routing (audit bounds,
//! round-trip and validation).

use super::*;

#[test]
fn severity_filters_and_default_disabled_route() {
    let disabled = AlertRoute::new(
        "disabled",
        AlertRouteTarget::LocalNotification {
            channel_id: "desk".into(),
        },
    );
    assert!(!disabled.enabled);
    let policy = policy(vec![
        disabled.clone(),
        audit_route("info"),
        route(
            "warn",
            AlertRouteTarget::LocalNotification {
                channel_id: "desk".into(),
            },
            AlertSeverity::Warning,
        ),
        route(
            "crit",
            AlertRouteTarget::Webhook {
                endpoint_id: "ops-hook".into(),
            },
            AlertSeverity::Critical,
        ),
    ]);
    let mut router = AlertRouter::new();
    let warning = eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Warning, 1_000),
    );
    let recipients: Vec<_> = warning
        .recipients
        .iter()
        .map(|recipient| recipient.route_id.as_str())
        .collect();
    assert_eq!(recipients, vec!["info", "warn"]);
    assert_eq!(
        skip_reason(&warning.route_outcomes[0]),
        &RouteSkipReason::RouteDisabled
    );
    assert_eq!(
        skip_reason(&warning.route_outcomes[3]),
        &RouteSkipReason::BelowMinimumSeverity {
            minimum: AlertSeverity::Critical
        }
    );
    assert!(has_event(&warning.audit, |event| matches!(
        event,
        RoutingAuditEvent::RouteSkipped { .. }
    )));
    let critical = eval(
        &mut router,
        &policy,
        &trigger("mem", AlertSeverity::Critical, 2_000),
    );
    assert_eq!(critical.recipients.len(), 3);
    let info = eval(
        &mut router,
        &policy,
        &trigger("disk", AlertSeverity::Info, 3_000),
    );
    assert_eq!(info.recipients.len(), 1);
    assert_eq!(info.recipients[0].route_id, "info");
    assert_eq!(router.history().len(), 3);
}

#[test]
fn silence_suppresses_delivery_but_retains_history_fact() {
    let policy = AlertRoutingPolicy {
        routes: vec![audit_route("audit")],
        silence_windows: vec![SilenceWindow::new("maintenance", abs(1_000, 2_000))],
        ..AlertRoutingPolicy::default()
    };
    let mut router = AlertRouter::new();
    let decision = eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Critical, 1_500),
    );
    assert_eq!(
        decision.suppression,
        Some(RoutingSuppression::SilenceWindow {
            window_id: "maintenance".into()
        })
    );
    assert_eq!(
        decision.silence,
        Some(SilenceWindowMatch {
            window_id: "maintenance".into()
        })
    );
    assert!(decision.recipients.is_empty());
    assert!(decision.delivery_requests.is_empty());
    assert!(matches!(
        decision.history_entry.disposition,
        AlertHistoryDisposition::Suppressed { .. }
    ));
    assert_eq!(router.history().len(), 1);
    assert_eq!(router.history()[0].fact.instance_id, instance("cpu"));
    assert!(has_event(&decision.audit, |event| matches!(
        event,
        RoutingAuditEvent::SilenceSuppressed { .. }
    )));
    assert_eq!(
        skip_reason(&decision.route_outcomes[0]),
        &RouteSkipReason::SuppressedBySilence
    );
    let after = eval(
        &mut router,
        &policy,
        &trigger("cpu-after", AlertSeverity::Warning, 2_000),
    );
    assert!(after.suppression.is_none());
    assert_eq!(after.recipients.len(), 1);
    assert_eq!(router.history().len(), 2);
}

#[test]
fn paused_and_disabled_silence_windows_do_not_suppress() {
    let policy = AlertRoutingPolicy {
        routes: vec![audit_route("audit")],
        silence_windows: vec![
            SilenceWindow::new("paused", abs(0, 1_000)).paused(),
            SilenceWindow::new("disabled", abs(0, 1_000)).disabled(),
        ],
        ..AlertRoutingPolicy::default()
    };
    let mut router = AlertRouter::new();
    let decision = eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Critical, 500),
    );
    assert!(decision.silence.is_none());
    assert!(decision.suppression.is_none());
    assert_eq!(decision.recipients.len(), 1);
}

#[test]
fn weekly_timezone_offset_boundaries_and_overnight_wrap() {
    // 1970-01-05 is Monday 00:00 UTC.
    let monday = 4 * 86_400_000u64;
    let schedule = weekly(vec![Weekday::Monday], 9 * 60, 10 * 60, 120);
    let local_monday_9 = monday + 7 * 3_600_000;
    assert!(!schedule.contains(local_monday_9 - 1));
    assert!(schedule.contains(local_monday_9));
    assert!(schedule.contains(local_monday_9 + 3_599_999));
    assert!(!schedule.contains(local_monday_9 + 3_600_000));
    let west = weekly(vec![Weekday::Monday], 9 * 60, 10 * 60, -300);
    let west_start = monday + 14 * 3_600_000;
    assert!(west.contains(west_start));
    assert!(!west.contains(west_start - 1));
    let overnight = weekly(vec![Weekday::Friday], 22 * 60, 2 * 60, 0);
    // 1970-01-02 is Friday 00:00 UTC.
    let friday = 86_400_000u64;
    assert!(overnight.contains(friday + 23 * 3_600_000));
    assert!(overnight.contains(friday + 24 * 3_600_000 + 60_000));
    assert!(!overnight.contains(friday + 24 * 3_600_000 + 2 * 3_600_000));
    assert!(!overnight.contains(friday + 10 * 3_600_000));
    assert!(!overnight.contains(friday + 2 * 86_400_000 - 3_600_000));
}

#[test]
fn dedupe_collapses_occurrences_and_tracks_first_last_until_window_elapsed() {
    let policy = AlertRoutingPolicy {
        routes: vec![audit_route("audit")],
        dedupe: Some(DedupePolicy {
            suppression_window_ms: 10_000,
        }),
        ..AlertRoutingPolicy::default()
    };
    let mut router = AlertRouter::new();
    let first = eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Warning, 1_000),
    );
    match &first.dedupe {
        DedupeResolution::FirstOccurred { entry } => {
            assert_eq!(entry.occurrence_count, 1);
            assert_eq!(entry.first_seen_ms, 1_000);
            assert_eq!(entry.last_seen_ms, 1_000);
        }
        other => panic!("expected first occurrence, got {other:?}"),
    }
    assert_eq!(first.recipients.len(), 1);
    let second = eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Warning, 3_000),
    );
    match &second.dedupe {
        DedupeResolution::Suppressed {
            entry,
            suppress_until_ms,
        } => {
            assert_eq!(entry.occurrence_count, 2);
            assert_eq!(entry.suppressed_count, 1);
            assert_eq!(entry.first_seen_ms, 1_000);
            assert_eq!(entry.last_seen_ms, 3_000);
            assert_eq!(*suppress_until_ms, 11_000);
        }
        other => panic!("expected suppressed duplicate, got {other:?}"),
    }
    assert_eq!(
        second.suppression,
        Some(RoutingSuppression::Deduplication {
            key: instance_key("cpu")
        })
    );
    assert!(second.recipients.is_empty());
    assert_eq!(
        skip_reason(&second.route_outcomes[0]),
        &RouteSkipReason::SuppressedByDedupe
    );
    assert!(has_event(&second.audit, |event| matches!(
        event,
        RoutingAuditEvent::DedupeSuppressed { .. }
    )));
    let boundary = eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Warning, 10_999),
    );
    assert!(matches!(
        boundary.dedupe,
        DedupeResolution::Suppressed { .. }
    ));
    assert_eq!(router.history().len(), 3);
    let elapsed = eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Warning, 11_000),
    );
    match &elapsed.dedupe {
        DedupeResolution::WindowElapsed { entry } => {
            assert_eq!(entry.occurrence_count, 4);
            assert_eq!(entry.suppressed_count, 2);
            assert_eq!(entry.last_seen_ms, 11_000);
            assert_eq!(entry.last_emitted_ms, 11_000);
        }
        other => panic!("expected elapsed window, got {other:?}"),
    }
    assert_eq!(elapsed.recipients.len(), 1);
    assert_eq!(router.dedupe_entries().len(), 1);
    assert_eq!(router.dedupe_entries()[0].first_seen_ms, 1_000);
    assert_eq!(router.dedupe_entries()[0].last_seen_ms, 11_000);
    assert_eq!(router.dedupe_entries()[0].suppressed_count, 2);
}

#[test]
fn dedupe_key_variants_distinguish_rule_metric_and_explicit_identities() {
    let policy = AlertRoutingPolicy {
        routes: vec![audit_route("audit")],
        dedupe: Some(DedupePolicy {
            suppression_window_ms: 5_000,
        }),
        ..AlertRoutingPolicy::default()
    };
    let mut router = AlertRouter::new();
    let rule_key = AlertDedupeKey::RuleTarget {
        rule_id: AlertRuleId::from("cpu"),
        target: "CPU".into(),
    };
    let metric_key = AlertDedupeKey::MetricTarget {
        metric: AlertMetric::CpuUsagePercent,
        target: "CPU".into(),
    };
    let explicit_key = AlertDedupeKey::explicit("incident-42");
    let first = eval(
        &mut router,
        &policy,
        &trigger_keyed("r1", rule_key.clone(), 100),
    );
    assert!(matches!(
        first.dedupe,
        DedupeResolution::FirstOccurred { .. }
    ));
    let second = eval(&mut router, &policy, &trigger_keyed("r2", metric_key, 200));
    assert!(matches!(
        second.dedupe,
        DedupeResolution::FirstOccurred { .. }
    ));
    let third = eval(
        &mut router,
        &policy,
        &trigger_keyed("r3", explicit_key.clone(), 300),
    );
    assert!(matches!(
        third.dedupe,
        DedupeResolution::FirstOccurred { .. }
    ));
    let duplicate = eval(&mut router, &policy, &trigger_keyed("r2", rule_key, 400));
    assert!(matches!(
        duplicate.dedupe,
        DedupeResolution::Suppressed { .. }
    ));
    let cleared = eval(
        &mut router,
        &policy,
        &recover_keyed("r2", explicit_key, 500),
    );
    assert!(matches!(
        cleared.dedupe,
        DedupeResolution::RecoveryCleared {
            occurrence_count: 1,
            ..
        }
    ));
    assert_eq!(router.dedupe_entries().len(), 2);
}

#[test]
fn recovery_notification_and_dedupe_reset_behavior() {
    let policy = AlertRoutingPolicy {
        routes: vec![
            audit_route("audit"),
            audit_route("quiet").without_recovery(),
        ],
        dedupe: Some(DedupePolicy {
            suppression_window_ms: 10_000,
        }),
        ..AlertRoutingPolicy::default()
    };
    let mut router = AlertRouter::new();
    let triggered = eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Critical, 1_000),
    );
    assert_eq!(triggered.recipients.len(), 2);
    assert!(router.has_open_incident(&instance("cpu")));
    let recovery = eval(
        &mut router,
        &policy,
        &recover("cpu", AlertSeverity::Critical, 2_000),
    );
    assert!(recovery.suppression.is_none());
    assert_eq!(recovery.recipients.len(), 1);
    assert_eq!(recovery.recipients[0].route_id, "audit");
    assert_eq!(
        recovery.delivery_requests[0].payload.fact_kind,
        AlertFactKind::Recovered
    );
    assert_eq!(
        recovery.delivery_requests[0].payload.origin,
        AlertDeliveryOrigin::Recovery
    );
    assert_eq!(
        skip_reason(&recovery.route_outcomes[1]),
        &RouteSkipReason::RecoveryOptOut
    );
    assert!(matches!(
        recovery.dedupe,
        DedupeResolution::RecoveryCleared { .. }
    ));
    assert!(!router.has_open_incident(&instance("cpu")));
    assert!(has_event(&recovery.audit, |event| matches!(
        event,
        RoutingAuditEvent::RecoveryQueued { .. }
    )));
    assert!(has_event(&recovery.audit, |event| matches!(
        event,
        RoutingAuditEvent::DedupeRecoveryCleared { .. }
    )));
    let next = eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Critical, 3_000),
    );
    assert!(matches!(
        next.dedupe,
        DedupeResolution::FirstOccurred { .. }
    ));
    assert_eq!(next.recipients.len(), 2);
    let mut no_recovery = policy.clone();
    no_recovery.recovery = RecoveryPolicy { notify: false };
    let suppressed = eval(
        &mut router,
        &no_recovery,
        &recover("cpu", AlertSeverity::Critical, 4_000),
    );
    assert_eq!(
        suppressed.suppression,
        Some(RoutingSuppression::RecoveryDisabled)
    );
    assert!(suppressed.recipients.is_empty());
    assert!(has_event(&suppressed.audit, |event| matches!(
        event,
        RoutingAuditEvent::RecoverySuppressed { .. }
    )));
    assert_eq!(
        router.history().last().map(|entry| entry.fact.kind),
        Some(AlertFactKind::Recovered)
    );
}

#[test]
fn escalation_timing_is_deterministic_and_bounded() {
    let disabled = AlertRoute::new("disabled", AlertRouteTarget::AuditOnly);
    let policy = AlertRoutingPolicy {
        routes: vec![audit_route("primary"), audit_route("escalate"), disabled],
        escalation: Some(EscalationPolicy {
            steps: vec![
                step(1_000, &["escalate"]),
                step(5_000, &["escalate", "disabled"]),
                step(9_000, &["escalate"]),
            ],
            max_escalations: 2,
        }),
        ..AlertRoutingPolicy::default()
    };
    let mut router = AlertRouter::new();
    eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Warning, 10_000),
    );
    assert!(
        router
            .evaluate_escalations(&policy, 10_999)
            .expect("valid policy")
            .is_empty()
    );
    let first = router
        .evaluate_escalations(&policy, 11_000)
        .expect("valid policy");
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].step_index, 0);
    assert_eq!(first[0].delay_ms, 1_000);
    assert_eq!(first[0].triggered_at_ms, 11_000);
    assert_eq!(first[0].delivery_requests.len(), 1);
    assert_eq!(first[0].delivery_requests[0].route_id, "escalate");
    assert_eq!(
        first[0].delivery_requests[0].payload.origin,
        AlertDeliveryOrigin::Escalation { step_index: 0 }
    );
    assert!(has_event(&first[0].audit, |event| matches!(
        event,
        RoutingAuditEvent::EscalationTriggered { step_index: 0, .. }
    )));
    assert!(
        router
            .evaluate_escalations(&policy, 11_500)
            .expect("valid policy")
            .is_empty()
    );
    let second = router
        .evaluate_escalations(&policy, 15_000)
        .expect("valid policy");
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].step_index, 1);
    assert_eq!(second[0].recipients.len(), 1);
    assert_eq!(second[0].delivery_requests.len(), 1);
    assert_eq!(
        skip_reason(&second[0].route_outcomes[1]),
        &RouteSkipReason::RouteDisabled
    );
    assert!(has_event(&second[0].audit, |event| matches!(
        event,
        RoutingAuditEvent::EscalationRouteSkipped { .. }
    )));
    assert!(
        router
            .evaluate_escalations(&policy, 100_000)
            .expect("valid policy")
            .is_empty()
    );
    assert!(has_event(router.audit(), |event| matches!(
        event,
        RoutingAuditEvent::EscalationTriggered { step_index: 1, .. }
    )));
}

#[test]
fn external_routes_default_off_and_payload_redaction_boundary() {
    let default_webhook = AlertRoute::new(
        "hook",
        AlertRouteTarget::Webhook {
            endpoint_id: "ops-hook".into(),
        },
    );
    assert!(!default_webhook.enabled);
    assert!(default_webhook.target.is_external());
    let mut router = AlertRouter::new();
    let off = eval(
        &mut router,
        &policy(vec![default_webhook.clone()]),
        &trigger("cpu", AlertSeverity::Critical, 1_000),
    );
    assert!(off.recipients.is_empty());
    assert_eq!(
        skip_reason(&off.route_outcomes[0]),
        &RouteSkipReason::RouteDisabled
    );
    assert!(has_event(&off.audit, |event| matches!(
        event,
        RoutingAuditEvent::RouteSkipped { .. }
    )));
    let enabled_policy = policy(vec![default_webhook.enabled()]);
    let fact = fact(
        AlertFactKind::Triggered,
        AlertSeverity::Critical,
        "cpu",
        "disk API_TOKEN=super-secret value",
        instance_key("cpu"),
        2_000,
    );
    let decision = eval(&mut router, &enabled_policy, &fact);
    assert_eq!(decision.delivery_requests.len(), 1);
    let request = &decision.delivery_requests[0];
    assert_eq!(
        request.target,
        AlertRouteTarget::Webhook {
            endpoint_id: "ops-hook".into()
        }
    );
    assert_eq!(request.payload.redaction, AlertPayloadRedaction::Redacted);
    assert!(request.payload.redaction.redacts());
    assert_eq!(
        request.payload.target_label,
        "disk API_TOKEN=[redacted] value"
    );
    assert!(!request.payload.target_label.contains("super-secret"));
    let json = serde_json::to_string(&decision).expect("serialize decision");
    assert!(!json.contains("super-secret"));
}

#[test]
fn adapter_injection_returns_typed_attempts_and_bounded_retries() {
    let policy = AlertRoutingPolicy {
        routes: vec![route(
            "hook",
            AlertRouteTarget::Webhook {
                endpoint_id: "ops-hook".into(),
            },
            AlertSeverity::Info,
        )],
        retry: DeliveryRetryPolicy { max_attempts: 3 },
        ..AlertRoutingPolicy::default()
    };
    let mut router = AlertRouter::new();
    let decision = eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Critical, 1_000),
    );
    let request = decision.delivery_requests[0].clone();
    let mut failing = ScriptedAdapter::new(vec![
        fail(AlertDeliveryFailureReason::TransportError),
        fail(AlertDeliveryFailureReason::RateLimited),
        fail(AlertDeliveryFailureReason::AdapterUnavailable),
    ]);
    let report = dispatch_alert_delivery(&mut failing, &request, &policy.retry, 2_000);
    assert_eq!(failing.calls, 3);
    assert_eq!(report.attempts.len(), 3);
    assert_eq!(
        report.final_outcome,
        fail(AlertDeliveryFailureReason::AdapterUnavailable)
    );
    assert!(report.retries_exhausted);
    assert_eq!(report.audit.len(), 4);
    assert!(has_event(&report.audit, |event| matches!(
        event,
        RoutingAuditEvent::DeliveryRetriesExhausted { attempts: 3, .. }
    )));
    assert!(report.audit.iter().all(|entry| entry.at_ms == 2_000));
    let mut recovering = ScriptedAdapter::new(vec![
        fail(AlertDeliveryFailureReason::TimedOut),
        AlertDeliveryOutcome::Delivered,
    ]);
    let report = dispatch_alert_delivery(&mut recovering, &request, &policy.retry, 3_000);
    assert_eq!(recovering.calls, 2);
    assert_eq!(report.final_outcome, AlertDeliveryOutcome::Delivered);
    assert!(!report.retries_exhausted);
    let mut skipped = ScriptedAdapter::new(vec![AlertDeliveryOutcome::Skipped {
        reason: AlertDeliverySkipReason::ExternalSendingDisabled,
    }]);
    let report = dispatch_alert_delivery(&mut skipped, &request, &policy.retry, 4_000);
    assert_eq!(skipped.calls, 1);
    assert_eq!(
        report.final_outcome,
        AlertDeliveryOutcome::Skipped {
            reason: AlertDeliverySkipReason::ExternalSendingDisabled
        }
    );
    assert!(!report.retries_exhausted);
    let mut over = ScriptedAdapter::new(vec![
        fail(AlertDeliveryFailureReason::AdapterUnavailable);
        usize::from(MAX_DELIVERY_ATTEMPTS) + 2
    ]);
    let report = dispatch_alert_delivery(
        &mut over,
        &request,
        &DeliveryRetryPolicy { max_attempts: 250 },
        5_000,
    );
    assert_eq!(over.calls, usize::from(MAX_DELIVERY_ATTEMPTS));
    assert_eq!(report.attempts.len(), usize::from(MAX_DELIVERY_ATTEMPTS));
    assert!(report.retries_exhausted);
}

#[test]
fn audit_and_history_ledgers_are_bounded() {
    let policy = policy(vec![audit_route("audit")]);
    let mut router = AlertRouter::new();
    for index in 0..400u64 {
        let fact = trigger(&format!("rule-{index}"), AlertSeverity::Warning, index * 10);
        eval(&mut router, &policy, &fact);
    }
    assert_eq!(router.history().len(), MAX_ROUTING_HISTORY_ENTRIES);
    assert_eq!(router.audit().len(), MAX_ROUTING_AUDIT_ENTRIES);
    assert!(router.history().last().expect("history").id > router.history()[0].id);
}

#[test]
fn policy_and_decision_types_round_trip_through_json() {
    let policy = AlertRoutingPolicy {
        routes: vec![
            audit_route("info"),
            AlertRoute::new(
                "hook",
                AlertRouteTarget::Webhook {
                    endpoint_id: "ops-hook".into(),
                },
            )
            .with_min_severity(AlertSeverity::Critical)
            .without_recovery(),
            AlertRoute::new(
                "desk",
                AlertRouteTarget::LocalNotification {
                    channel_id: "desk-main".into(),
                },
            )
            .enabled(),
        ],
        silence_windows: vec![
            SilenceWindow::new("abs", abs(10, 20)),
            SilenceWindow::new(
                "weekly",
                weekly(vec![Weekday::Monday, Weekday::Saturday], 1_320, 420, 480),
            )
            .paused(),
        ],
        dedupe: Some(DedupePolicy {
            suppression_window_ms: 5_000,
        }),
        escalation: Some(EscalationPolicy {
            steps: vec![step(1_000, &["info"])],
            max_escalations: 1,
        }),
        recovery: RecoveryPolicy { notify: false },
        retry: DeliveryRetryPolicy { max_attempts: 2 },
    };
    let json = serde_json::to_string(&policy).expect("serialize policy");
    let parsed: AlertRoutingPolicy = serde_json::from_str(&json).expect("parse policy");
    assert_eq!(parsed, policy);
    let value: serde_json::Value = serde_json::from_str(&json).expect("json value");
    assert_eq!(value["routes"][0]["min_severity"], "info");
    assert_eq!(value["routes"][1]["min_severity"], "critical");
    assert_eq!(value["routes"][1]["enabled"], false);
    let mut router = AlertRouter::new();
    let decision = eval(
        &mut router,
        &policy,
        &trigger("cpu", AlertSeverity::Critical, 25),
    );
    let decision_json = serde_json::to_string(&decision).expect("serialize decision");
    let round_trip: AlertRoutingDecision =
        serde_json::from_str(&decision_json).expect("parse decision");
    assert_eq!(round_trip, decision);
    let outcome = fail(AlertDeliveryFailureReason::RateLimited);
    let outcome_json = serde_json::to_string(&outcome).expect("serialize outcome");
    assert!(outcome_json.contains("rate_limited"));
    assert_eq!(
        serde_json::from_str::<AlertDeliveryOutcome>(&outcome_json).expect("parse outcome"),
        outcome
    );
    let fact = trigger("cpu", AlertSeverity::Warning, 42);
    let fact_json = serde_json::to_string(&fact).expect("serialize fact");
    assert!(fact_json.contains("\"warning\""));
    assert_eq!(
        serde_json::from_str::<AlertRoutingFact>(&fact_json).expect("parse fact"),
        fact
    );
}

#[test]
fn invalid_policies_return_typed_validation_errors() {
    use AlertRoutingValidationError;
    let base = base_route();
    assert_eq!(
        policy(vec![base.clone(), base.clone()]).validate(),
        Err(AlertRoutingValidationError::DuplicateRouteId {
            route_id: "route".into()
        })
    );
    let bad_target = policy(vec![
        AlertRoute::new(
            "hook",
            AlertRouteTarget::Webhook {
                endpoint_id: "https://example.invalid/hook".into(),
            },
        )
        .enabled(),
    ]);
    assert_eq!(
        bad_target.validate(),
        Err(AlertRoutingValidationError::InvalidRouteTargetReference {
            route_id: "hook".into()
        })
    );
    let many: Vec<_> = (0..=MAX_ROUTING_ROUTES)
        .map(|index| audit_route(&format!("r{index}")))
        .collect();
    assert_eq!(
        policy(many).validate(),
        Err(AlertRoutingValidationError::TooManyRoutes {
            count: MAX_ROUTING_ROUTES + 1
        })
    );
    assert_invalid!(
        with_window(abs(10, 10)),
        Err(AlertRoutingValidationError::EmptyAbsoluteWindow { .. })
    );
    assert_invalid!(
        with_window(weekly(vec![], 0, 1, 0)),
        Err(AlertRoutingValidationError::EmptyWeekdays { .. })
    );
    assert_invalid!(
        with_window(weekly(vec![Weekday::Monday, Weekday::Monday], 0, 1, 0)),
        Err(AlertRoutingValidationError::DuplicateWeekday { .. })
    );
    assert_invalid!(
        with_window(weekly(vec![Weekday::Monday], 1_440, 1, 0)),
        Err(AlertRoutingValidationError::MinuteOutOfRange { minute: 1_440, .. })
    );
    assert_invalid!(
        with_window(weekly(vec![Weekday::Monday], 60, 60, 0)),
        Err(AlertRoutingValidationError::EmptyWeeklyWindow { .. })
    );
    assert_invalid!(
        with_window(weekly(vec![Weekday::Monday], 60, 120, 900)),
        Err(AlertRoutingValidationError::TimezoneOffsetOutOfRange {
            offset_minutes: 900,
            ..
        })
    );
    let zero_dedupe = AlertRoutingPolicy {
        dedupe: Some(DedupePolicy {
            suppression_window_ms: 0,
        }),
        ..AlertRoutingPolicy::default()
    };
    assert_invalid!(
        zero_dedupe,
        Err(AlertRoutingValidationError::ZeroDedupeWindow)
    );
    assert_invalid!(
        with_escalation(EscalationPolicy {
            steps: vec![],
            max_escalations: 1,
        }),
        Err(AlertRoutingValidationError::EmptyEscalationSteps)
    );
    assert_invalid!(
        with_escalation(EscalationPolicy {
            steps: vec![step(0, &["route"])],
            max_escalations: 1,
        }),
        Err(AlertRoutingValidationError::ZeroEscalationDelay { step: 0 })
    );
    assert_invalid!(
        with_escalation(EscalationPolicy {
            steps: vec![step(10, &["route"]), step(10, &["route"])],
            max_escalations: 2,
        }),
        Err(AlertRoutingValidationError::NonIncreasingEscalationDelay { step: 1 })
    );
    assert_invalid!(
        with_escalation(EscalationPolicy {
            steps: vec![step(10, &[])],
            max_escalations: 1,
        }),
        Err(AlertRoutingValidationError::EmptyEscalationRoutes { step: 0 })
    );
    assert_invalid!(
        with_escalation(EscalationPolicy {
            steps: vec![step(10, &["missing"])],
            max_escalations: 1,
        }),
        Err(AlertRoutingValidationError::UnknownEscalationRoute { step: 0, .. })
    );
    assert_invalid!(
        with_escalation(EscalationPolicy {
            steps: vec![step(10, &["route", "route"])],
            max_escalations: 1,
        }),
        Err(AlertRoutingValidationError::DuplicateEscalationRoute { step: 0, .. })
    );
    assert_invalid!(
        with_escalation(EscalationPolicy {
            steps: vec![step(10, &["route"])],
            max_escalations: 0,
        }),
        Err(AlertRoutingValidationError::InvalidMaxEscalations { max_escalations: 0 })
    );
    assert_invalid!(
        with_escalation(EscalationPolicy {
            steps: vec![step(10, &["route"])],
            max_escalations: 2,
        }),
        Err(AlertRoutingValidationError::InvalidMaxEscalations { max_escalations: 2 })
    );
    assert_invalid!(
        AlertRoutingPolicy {
            retry: DeliveryRetryPolicy { max_attempts: 0 },
            ..AlertRoutingPolicy::default()
        },
        Err(AlertRoutingValidationError::InvalidRetryAttempts { max_attempts: 0 })
    );
    assert_invalid!(
        AlertRoutingPolicy {
            retry: DeliveryRetryPolicy {
                max_attempts: MAX_DELIVERY_ATTEMPTS + 1,
            },
            ..AlertRoutingPolicy::default()
        },
        Err(AlertRoutingValidationError::InvalidRetryAttempts { .. })
    );
    let mut bad_fact = trigger("", AlertSeverity::Warning, 1);
    assert_eq!(
        bad_fact.validate(),
        Err(AlertRoutingValidationError::EmptyRuleId)
    );
    bad_fact.rule_id = AlertRuleId::from("cpu");
    bad_fact.dedupe_key = AlertDedupeKey::explicit("   ");
    assert_eq!(
        bad_fact.validate(),
        Err(AlertRoutingValidationError::InvalidExplicitDedupeKey)
    );
    let mut router = AlertRouter::new();
    assert!(matches!(
        router.evaluate(&zero_dedupe, &trigger("cpu", AlertSeverity::Warning, 1)),
        Err(AlertRoutingValidationError::ZeroDedupeWindow)
    ));
}
