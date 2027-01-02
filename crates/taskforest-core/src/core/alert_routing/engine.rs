//! Pure alert-routing engine: deterministic route, silence, dedupe,
//! escalation, recovery and bounded audit evaluation over caller-supplied
//! timestamps and state.

use crate::core::alerts::{AlertInstanceId, AlertSeverity};

use super::delivery::{
    AlertDeliveryOrigin, AlertDeliveryPayload, AlertDeliveryRequest, AlertPayloadRedaction,
    sanitize_target_label,
};
use super::model::{
    AlertFactKind, AlertRoutingFact, AlertRoutingValidationError, MAX_DEDUPE_ENTRIES,
    MAX_OPEN_INCIDENTS, MAX_ROUTING_AUDIT_ENTRIES, MAX_ROUTING_HISTORY_ENTRIES,
};
use super::outcome::{
    AlertHistoryDisposition, AlertRouteOutcome, AlertRouteOutcomeKind, AlertRouteRecipient,
    AlertRoutingDecision, AlertRoutingHistoryEntry, DedupeEntry, DedupeResolution,
    EscalationDecision, RouteSkipReason, RoutingAuditEntry, RoutingAuditEvent, RoutingSuppression,
    SilenceWindowMatch,
};
use super::policy::{AlertRoute, AlertRoutingPolicy};

#[derive(Debug, Clone)]
struct IncidentState {
    instance_id: AlertInstanceId,
    fact: AlertRoutingFact,
    history_id: u64,
    started_at_ms: u64,
    triggered_steps: u8,
}

/// Stateful, deterministic router. All methods are pure over supplied time
/// and state; no clock, OS, network or adapter I/O occurs here.
#[derive(Debug, Clone, Default)]
pub struct AlertRouter {
    next_history_id: u64,
    next_request_id: u64,
    history: Vec<AlertRoutingHistoryEntry>,
    audit: Vec<RoutingAuditEntry>,
    dedupe: Vec<DedupeEntry>,
    incidents: Vec<IncidentState>,
}

impl AlertRouter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn history(&self) -> &[AlertRoutingHistoryEntry] {
        &self.history
    }

    #[must_use]
    pub fn audit(&self) -> &[RoutingAuditEntry] {
        &self.audit
    }

    #[must_use]
    pub fn dedupe_entries(&self) -> &[DedupeEntry] {
        &self.dedupe
    }

    #[must_use]
    pub fn has_open_incident(&self, instance_id: &AlertInstanceId) -> bool {
        self.incidents
            .iter()
            .any(|incident| &incident.instance_id == instance_id)
    }

    pub fn clear(&mut self) {
        self.history.clear();
        self.audit.clear();
        self.dedupe.clear();
        self.incidents.clear();
    }

    /// Evaluate one alert fact against the validated routing policy.
    pub fn evaluate(
        &mut self,
        policy: &AlertRoutingPolicy,
        fact: &AlertRoutingFact,
    ) -> Result<AlertRoutingDecision, AlertRoutingValidationError> {
        policy.validate()?;
        fact.validate()?;
        let fact = redacted_fact(fact);
        let now_ms = fact.observed_at_ms;
        let history_id = self.next_history_id();
        let silence = active_silence(policy, now_ms);
        let is_recovery = matches!(fact.kind, AlertFactKind::Recovered);
        let dedupe = if is_recovery {
            self.remove_incident(&fact.instance_id);
            self.resolve_recovery_dedupe(policy, &fact)
        } else {
            self.track_incident(&fact, history_id);
            self.resolve_dedupe(policy, &fact)
        };
        let recovery_blocked = is_recovery && !policy.recovery.notify;
        let suppression = if recovery_blocked {
            Some(RoutingSuppression::RecoveryDisabled)
        } else if let Some(window) = &silence {
            Some(RoutingSuppression::SilenceWindow {
                window_id: window.window_id.clone(),
            })
        } else if let DedupeResolution::Suppressed { entry, .. } = &dedupe {
            Some(RoutingSuppression::Deduplication {
                key: entry.key.clone(),
            })
        } else {
            None
        };

        let mut audit = Vec::new();
        if recovery_blocked {
            audit.push(RoutingAuditEntry {
                at_ms: now_ms,
                event: RoutingAuditEvent::RecoverySuppressed {
                    reason: RoutingSuppression::RecoveryDisabled,
                },
            });
        } else if let Some(window) = &silence {
            audit.push(RoutingAuditEntry {
                at_ms: now_ms,
                event: RoutingAuditEvent::SilenceSuppressed {
                    window_id: window.window_id.clone(),
                },
            });
        }
        match &dedupe {
            DedupeResolution::FirstOccurred { entry }
            | DedupeResolution::WindowElapsed { entry } => {
                if !is_recovery {
                    audit.push(RoutingAuditEntry {
                        at_ms: now_ms,
                        event: RoutingAuditEvent::DedupeEmitted {
                            key: entry.key.clone(),
                            occurrence_count: entry.occurrence_count,
                        },
                    });
                }
            }
            DedupeResolution::Suppressed { entry, .. } => {
                audit.push(RoutingAuditEntry {
                    at_ms: now_ms,
                    event: RoutingAuditEvent::DedupeSuppressed {
                        key: entry.key.clone(),
                        suppressed_count: entry.suppressed_count,
                    },
                });
            }
            DedupeResolution::RecoveryCleared { key, .. } => {
                audit.push(RoutingAuditEntry {
                    at_ms: now_ms,
                    event: RoutingAuditEvent::DedupeRecoveryCleared { key: key.clone() },
                });
            }
            DedupeResolution::NotConfigured | DedupeResolution::RecoveryNoEntry { .. } => {}
        }

        let global_skip = suppression_skip_reason(&suppression);
        let mut route_outcomes = Vec::new();
        let mut recipients = Vec::new();
        let mut delivery_requests = Vec::new();
        for route in &policy.routes {
            if let Some(reason) = &global_skip {
                route_outcomes.push(skipped_route_outcome(route, reason.clone()));
                continue;
            }
            match route_eligibility(route, fact.severity, is_recovery) {
                Err(reason) => {
                    audit.push(RoutingAuditEntry {
                        at_ms: now_ms,
                        event: RoutingAuditEvent::RouteSkipped {
                            route_id: route.id.clone(),
                            reason: reason.clone(),
                        },
                    });
                    route_outcomes.push(skipped_route_outcome(route, reason));
                }
                Ok(()) => {
                    let origin = if is_recovery {
                        AlertDeliveryOrigin::Recovery
                    } else {
                        AlertDeliveryOrigin::Initial
                    };
                    let request = self.make_request(route, history_id, &fact, origin);
                    let request_id = request.id.clone();
                    let event = if is_recovery {
                        RoutingAuditEvent::RecoveryQueued {
                            route_id: route.id.clone(),
                            target: route.target.clone(),
                        }
                    } else {
                        RoutingAuditEvent::RouteQueued {
                            route_id: route.id.clone(),
                            target: route.target.clone(),
                        }
                    };
                    audit.push(RoutingAuditEntry {
                        at_ms: now_ms,
                        event,
                    });
                    recipients.push(AlertRouteRecipient {
                        route_id: route.id.clone(),
                        target: route.target.clone(),
                    });
                    delivery_requests.push(request);
                    route_outcomes.push(AlertRouteOutcome {
                        route_id: route.id.clone(),
                        target: route.target.clone(),
                        outcome: AlertRouteOutcomeKind::Queued { request_id },
                    });
                }
            }
        }

        let disposition = match &suppression {
            Some(reason) => AlertHistoryDisposition::Suppressed {
                reason: reason.clone(),
            },
            None => AlertHistoryDisposition::Routed {
                recipient_count: recipients.len(),
            },
        };
        let history_entry = AlertRoutingHistoryEntry {
            id: history_id,
            fact: fact.clone(),
            disposition,
        };
        self.push_history(history_entry.clone());
        for entry in &audit {
            self.push_audit(entry.clone());
        }
        Ok(AlertRoutingDecision {
            history_entry,
            silence,
            dedupe,
            suppression,
            route_outcomes,
            recipients,
            delivery_requests,
            audit,
        })
    }

    /// Deterministically trigger every delayed escalation step due at
    /// `now_ms`, sorted by incident identity and bounded by `max_escalations`.
    pub fn evaluate_escalations(
        &mut self,
        policy: &AlertRoutingPolicy,
        now_ms: u64,
    ) -> Result<Vec<EscalationDecision>, AlertRoutingValidationError> {
        policy.validate()?;
        let Some(escalation) = &policy.escalation else {
            return Ok(Vec::new());
        };
        let mut instance_ids: Vec<AlertInstanceId> = self
            .incidents
            .iter()
            .map(|incident| incident.instance_id.clone())
            .collect();
        instance_ids.sort();
        let silence = active_silence(policy, now_ms);
        let mut decisions = Vec::new();
        for instance_id in instance_ids {
            let Some(incident_index) = self
                .incidents
                .iter()
                .position(|incident| incident.instance_id == instance_id)
            else {
                continue;
            };
            let Some(incident_snapshot) = self.incidents.get(incident_index).cloned() else {
                continue;
            };
            let mut triggered_steps = incident_snapshot.triggered_steps;
            let limit = u32::from(escalation.max_escalations);
            while u32::from(triggered_steps) < limit {
                let Some(step) = escalation.steps.get(usize::from(triggered_steps)) else {
                    break;
                };
                let due_at_ms = incident_snapshot
                    .started_at_ms
                    .saturating_add(step.delay_ms);
                if now_ms < due_at_ms {
                    break;
                }
                let step_index = u32::from(triggered_steps);
                triggered_steps = triggered_steps.saturating_add(1);
                if let Some(incident) = self.incidents.get_mut(incident_index) {
                    incident.triggered_steps = triggered_steps;
                }
                let mut audit = vec![RoutingAuditEntry {
                    at_ms: now_ms,
                    event: RoutingAuditEvent::EscalationTriggered {
                        instance_id: instance_id.clone(),
                        step_index,
                    },
                }];
                let suppression = silence.as_ref().map(|window| {
                    audit.push(RoutingAuditEntry {
                        at_ms: now_ms,
                        event: RoutingAuditEvent::SilenceSuppressed {
                            window_id: window.window_id.clone(),
                        },
                    });
                    RoutingSuppression::SilenceWindow {
                        window_id: window.window_id.clone(),
                    }
                });
                let global_skip = suppression_skip_reason(&suppression);
                let mut route_outcomes = Vec::new();
                let mut recipients = Vec::new();
                let mut delivery_requests = Vec::new();
                for route_id in &step.route_ids {
                    let Some(route) = policy.routes.iter().find(|route| route.id == *route_id)
                    else {
                        audit.push(RoutingAuditEntry {
                            at_ms: now_ms,
                            event: RoutingAuditEvent::EscalationRouteSkipped {
                                instance_id: instance_id.clone(),
                                step_index,
                                route_id: route_id.clone(),
                                reason: RouteSkipReason::UnknownRoute,
                            },
                        });
                        continue;
                    };
                    if let Some(reason) = &global_skip {
                        route_outcomes.push(skipped_route_outcome(route, reason.clone()));
                        continue;
                    }
                    match route_eligibility(route, incident_snapshot.fact.severity, false) {
                        Err(reason) => {
                            audit.push(RoutingAuditEntry {
                                at_ms: now_ms,
                                event: RoutingAuditEvent::EscalationRouteSkipped {
                                    instance_id: instance_id.clone(),
                                    step_index,
                                    route_id: route.id.clone(),
                                    reason: reason.clone(),
                                },
                            });
                            route_outcomes.push(skipped_route_outcome(route, reason));
                        }
                        Ok(()) => {
                            let request = self.make_request(
                                route,
                                incident_snapshot.history_id,
                                &incident_snapshot.fact,
                                AlertDeliveryOrigin::Escalation { step_index },
                            );
                            let request_id = request.id.clone();
                            audit.push(RoutingAuditEntry {
                                at_ms: now_ms,
                                event: RoutingAuditEvent::EscalationRouteQueued {
                                    instance_id: instance_id.clone(),
                                    step_index,
                                    route_id: route.id.clone(),
                                    target: route.target.clone(),
                                },
                            });
                            recipients.push(AlertRouteRecipient {
                                route_id: route.id.clone(),
                                target: route.target.clone(),
                            });
                            delivery_requests.push(request);
                            route_outcomes.push(AlertRouteOutcome {
                                route_id: route.id.clone(),
                                target: route.target.clone(),
                                outcome: AlertRouteOutcomeKind::Queued { request_id },
                            });
                        }
                    }
                }
                let decision = EscalationDecision {
                    instance_id: instance_id.clone(),
                    step_index,
                    delay_ms: step.delay_ms,
                    triggered_at_ms: now_ms,
                    suppression,
                    route_outcomes,
                    recipients,
                    delivery_requests,
                    audit,
                };
                for entry in &decision.audit {
                    self.push_audit(entry.clone());
                }
                decisions.push(decision);
            }
        }
        Ok(decisions)
    }

    fn next_history_id(&mut self) -> u64 {
        let next = self.next_history_id.saturating_add(1);
        self.next_history_id = next;
        next
    }

    fn track_incident(&mut self, fact: &AlertRoutingFact, history_id: u64) {
        if let Some(incident) = self
            .incidents
            .iter_mut()
            .find(|incident| incident.instance_id == fact.instance_id)
        {
            incident.fact = fact.clone();
            return;
        }
        if self.incidents.len() >= MAX_OPEN_INCIDENTS {
            self.incidents.remove(0);
        }
        self.incidents.push(IncidentState {
            instance_id: fact.instance_id.clone(),
            fact: fact.clone(),
            history_id,
            started_at_ms: fact.observed_at_ms,
            triggered_steps: 0,
        });
    }

    fn remove_incident(&mut self, instance_id: &AlertInstanceId) {
        self.incidents
            .retain(|incident| &incident.instance_id != instance_id);
    }

    fn resolve_dedupe(
        &mut self,
        policy: &AlertRoutingPolicy,
        fact: &AlertRoutingFact,
    ) -> DedupeResolution {
        let Some(dedupe_policy) = &policy.dedupe else {
            return DedupeResolution::NotConfigured;
        };
        let now_ms = fact.observed_at_ms;
        if let Some(index) = self
            .dedupe
            .iter()
            .position(|entry| entry.key == fact.dedupe_key)
        {
            let Some(entry) = self.dedupe.get_mut(index) else {
                return DedupeResolution::NotConfigured;
            };
            entry.occurrence_count = entry.occurrence_count.saturating_add(1);
            entry.last_seen_ms = entry.last_seen_ms.max(now_ms);
            entry.first_seen_ms = entry.first_seen_ms.min(now_ms);
            if now_ms.saturating_sub(entry.last_emitted_ms) < dedupe_policy.suppression_window_ms {
                entry.suppressed_count = entry.suppressed_count.saturating_add(1);
                let snapshot = entry.clone();
                let suppress_until_ms = snapshot
                    .last_emitted_ms
                    .saturating_add(dedupe_policy.suppression_window_ms);
                return DedupeResolution::Suppressed {
                    entry: snapshot,
                    suppress_until_ms,
                };
            }
            entry.last_emitted_ms = now_ms;
            let snapshot = entry.clone();
            return DedupeResolution::WindowElapsed { entry: snapshot };
        }
        let entry = DedupeEntry {
            key: fact.dedupe_key.clone(),
            first_seen_ms: now_ms,
            last_seen_ms: now_ms,
            last_emitted_ms: now_ms,
            occurrence_count: 1,
            suppressed_count: 0,
        };
        if self.dedupe.len() >= MAX_DEDUPE_ENTRIES {
            self.dedupe.remove(0);
        }
        self.dedupe.push(entry.clone());
        DedupeResolution::FirstOccurred { entry }
    }

    fn resolve_recovery_dedupe(
        &mut self,
        policy: &AlertRoutingPolicy,
        fact: &AlertRoutingFact,
    ) -> DedupeResolution {
        if policy.dedupe.is_none() {
            return DedupeResolution::NotConfigured;
        }
        if let Some(index) = self
            .dedupe
            .iter()
            .position(|entry| entry.key == fact.dedupe_key)
        {
            let entry = self.dedupe.remove(index);
            DedupeResolution::RecoveryCleared {
                key: entry.key,
                occurrence_count: entry.occurrence_count,
                last_seen_ms: entry.last_seen_ms,
            }
        } else {
            DedupeResolution::RecoveryNoEntry {
                key: fact.dedupe_key.clone(),
            }
        }
    }

    fn make_request(
        &mut self,
        route: &AlertRoute,
        history_id: u64,
        fact: &AlertRoutingFact,
        origin: AlertDeliveryOrigin,
    ) -> AlertDeliveryRequest {
        let next = self.next_request_id.saturating_add(1);
        self.next_request_id = next;
        let id = format!("delivery-{next}");
        AlertDeliveryRequest {
            id,
            route_id: route.id.clone(),
            target: route.target.clone(),
            payload: AlertDeliveryPayload {
                history_id,
                fact_kind: fact.kind,
                origin,
                severity: fact.severity,
                rule_id: fact.rule_id.clone(),
                instance_id: fact.instance_id.clone(),
                metric: fact.metric,
                target_label: sanitize_target_label(&fact.target_label),
                observed_at_ms: fact.observed_at_ms,
                redaction: AlertPayloadRedaction::Redacted,
            },
        }
    }

    fn push_history(&mut self, entry: AlertRoutingHistoryEntry) {
        if self.history.len() >= MAX_ROUTING_HISTORY_ENTRIES {
            self.history.remove(0);
        }
        self.history.push(entry);
    }

    fn push_audit(&mut self, entry: RoutingAuditEntry) {
        if self.audit.len() >= MAX_ROUTING_AUDIT_ENTRIES {
            self.audit.remove(0);
        }
        self.audit.push(entry);
    }
}

fn redacted_fact(fact: &AlertRoutingFact) -> AlertRoutingFact {
    AlertRoutingFact {
        target_label: sanitize_target_label(&fact.target_label),
        ..fact.clone()
    }
}

fn active_silence(policy: &AlertRoutingPolicy, at_ms: u64) -> Option<SilenceWindowMatch> {
    policy
        .silence_windows
        .iter()
        .find(|window| window.active_at(at_ms))
        .map(|window| SilenceWindowMatch {
            window_id: window.id.clone(),
        })
}

fn suppression_skip_reason(suppression: &Option<RoutingSuppression>) -> Option<RouteSkipReason> {
    suppression.as_ref().map(|reason| match reason {
        RoutingSuppression::SilenceWindow { .. } => RouteSkipReason::SuppressedBySilence,
        RoutingSuppression::Deduplication { .. } => RouteSkipReason::SuppressedByDedupe,
        RoutingSuppression::RecoveryDisabled => RouteSkipReason::RecoveryDisabled,
    })
}

fn route_eligibility(
    route: &AlertRoute,
    severity: AlertSeverity,
    is_recovery: bool,
) -> Result<(), RouteSkipReason> {
    if !route.enabled {
        return Err(RouteSkipReason::RouteDisabled);
    }
    if severity < route.min_severity {
        return Err(RouteSkipReason::BelowMinimumSeverity {
            minimum: route.min_severity,
        });
    }
    if is_recovery && !route.notify_recovery {
        return Err(RouteSkipReason::RecoveryOptOut);
    }
    Ok(())
}

fn skipped_route_outcome(route: &AlertRoute, reason: RouteSkipReason) -> AlertRouteOutcome {
    AlertRouteOutcome {
        route_id: route.id.clone(),
        target: route.target.clone(),
        outcome: AlertRouteOutcomeKind::Skipped { reason },
    }
}
