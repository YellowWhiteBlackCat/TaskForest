//! Behavior tests for OPS-0903 alert routing, silence windows, dedupe,
//! escalation, recovery, delivery receipts, audit bounds and validation.

use super::*;
use crate::core::alerts::{
    AlertInstanceId, AlertMetric, AlertRuleId, AlertSeverity, AlertTargetIdentity,
};
use std::collections::VecDeque;

fn instance(rule: &str) -> AlertInstanceId {
    AlertInstanceId::new(AlertRuleId::from(rule), AlertTargetIdentity::System)
}

fn instance_key(rule: &str) -> AlertDedupeKey {
    AlertDedupeKey::Instance {
        instance_id: instance(rule),
    }
}

fn fact(
    kind: AlertFactKind,
    severity: AlertSeverity,
    rule: &str,
    label: &str,
    key: AlertDedupeKey,
    at_ms: u64,
) -> AlertRoutingFact {
    AlertRoutingFact {
        kind,
        instance_id: instance(rule),
        rule_id: AlertRuleId::from(rule),
        metric: AlertMetric::CpuUsagePercent,
        target_label: label.into(),
        severity,
        observed_at_ms: at_ms,
        dedupe_key: key,
    }
}

fn trigger(rule: &str, severity: AlertSeverity, at_ms: u64) -> AlertRoutingFact {
    fact(
        AlertFactKind::Triggered,
        severity,
        rule,
        "CPU",
        instance_key(rule),
        at_ms,
    )
}

fn recover(rule: &str, severity: AlertSeverity, at_ms: u64) -> AlertRoutingFact {
    fact(
        AlertFactKind::Recovered,
        severity,
        rule,
        "CPU",
        instance_key(rule),
        at_ms,
    )
}

fn trigger_keyed(rule: &str, key: AlertDedupeKey, at_ms: u64) -> AlertRoutingFact {
    fact(
        AlertFactKind::Triggered,
        AlertSeverity::Warning,
        rule,
        "CPU",
        key,
        at_ms,
    )
}

fn recover_keyed(rule: &str, key: AlertDedupeKey, at_ms: u64) -> AlertRoutingFact {
    fact(
        AlertFactKind::Recovered,
        AlertSeverity::Warning,
        rule,
        "CPU",
        key,
        at_ms,
    )
}

fn route(id: &str, target: AlertRouteTarget, min: AlertSeverity) -> AlertRoute {
    AlertRoute::new(id, target).enabled().with_min_severity(min)
}

fn audit_route(id: &str) -> AlertRoute {
    route(id, AlertRouteTarget::AuditOnly, AlertSeverity::Info)
}

fn policy(routes: Vec<AlertRoute>) -> AlertRoutingPolicy {
    AlertRoutingPolicy {
        routes,
        ..AlertRoutingPolicy::default()
    }
}

fn eval(
    router: &mut AlertRouter,
    policy: &AlertRoutingPolicy,
    fact: &AlertRoutingFact,
) -> AlertRoutingDecision {
    router.evaluate(policy, fact).expect("valid policy")
}

fn skip_reason(outcome: &AlertRouteOutcome) -> &RouteSkipReason {
    match &outcome.outcome {
        AlertRouteOutcomeKind::Skipped { reason } => reason,
        other => panic!("expected skipped route, got {other:?}"),
    }
}

fn has_event(entries: &[RoutingAuditEntry], event: impl Fn(&RoutingAuditEvent) -> bool) -> bool {
    entries.iter().any(|entry| event(&entry.event))
}

fn abs(start_ms: u64, end_ms: u64) -> SilenceSchedule {
    SilenceSchedule::Absolute { start_ms, end_ms }
}

fn weekly(
    weekdays: Vec<Weekday>,
    start_minute: u16,
    end_minute: u16,
    utc_offset_minutes: i16,
) -> SilenceSchedule {
    SilenceSchedule::Weekly {
        weekdays,
        start_minute,
        end_minute,
        utc_offset_minutes,
    }
}

fn step(delay_ms: u64, route_ids: &[&str]) -> EscalationStep {
    EscalationStep {
        delay_ms,
        route_ids: route_ids.iter().map(|id| (*id).to_owned()).collect(),
    }
}

fn base_route() -> AlertRoute {
    route("route", AlertRouteTarget::AuditOnly, AlertSeverity::Info)
}

fn with_window(schedule: SilenceSchedule) -> AlertRoutingPolicy {
    AlertRoutingPolicy {
        silence_windows: vec![SilenceWindow::new("w", schedule)],
        ..AlertRoutingPolicy::default()
    }
}

fn with_escalation(escalation: EscalationPolicy) -> AlertRoutingPolicy {
    AlertRoutingPolicy {
        routes: vec![base_route()],
        escalation: Some(escalation),
        ..AlertRoutingPolicy::default()
    }
}

macro_rules! assert_invalid {
    ($policy:expr, $pattern:pat) => {
        match $policy.validate() {
            $pattern => {}
            other => panic!("unexpected validation result: {other:?}"),
        }
    };
}

struct ScriptedAdapter {
    outcomes: VecDeque<AlertDeliveryOutcome>,
    calls: usize,
}

impl ScriptedAdapter {
    fn new(outcomes: Vec<AlertDeliveryOutcome>) -> Self {
        Self {
            outcomes: VecDeque::from(outcomes),
            calls: 0,
        }
    }
}

impl AlertDeliveryAdapter for ScriptedAdapter {
    fn deliver(&mut self, _request: &AlertDeliveryRequest) -> AlertDeliveryOutcome {
        self.calls += 1;
        self.outcomes
            .pop_front()
            .unwrap_or(AlertDeliveryOutcome::Delivered)
    }
}

fn fail(reason: AlertDeliveryFailureReason) -> AlertDeliveryOutcome {
    AlertDeliveryOutcome::Failed { reason }
}

#[path = "core_core_alert_routing_extra_tests.rs"]
mod core_core_alert_routing_extra_tests;
