//! Pure delivery request/payload shape, mandatory redaction marker and the
//! bounded retry contract for application-injected delivery adapters.
//!
//! Core never performs network or desktop I/O. It produces redacted,
//! structured requests and consumes typed adapter outcomes.

use serde::{Deserialize, Serialize};

use crate::core::alerts::{AlertInstanceId, AlertMetric, AlertRuleId, AlertSeverity};
use crate::core::on_demand_diagnostics::redact_diagnostic_text;

use super::model::{AlertFactKind, MAX_DELIVERY_ATTEMPTS, MAX_PAYLOAD_LABEL_CHARS};
use super::outcome::{RoutingAuditEntry, RoutingAuditEvent};
use super::policy::{AlertRouteTarget, DeliveryRetryPolicy};

/// Mandatory payload redaction marker (DIAG-0809 boundary). Only the
/// redacted policy exists: payloads carry bounded structured alert fields,
/// never raw environment, command lines, credentials, URLs or adapter bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertPayloadRedaction {
    #[default]
    Redacted,
}

impl AlertPayloadRedaction {
    #[must_use]
    pub const fn redacts(self) -> bool {
        matches!(self, Self::Redacted)
    }
}

/// Why a delivery request exists: initial routing, delayed escalation, or
/// recovery resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AlertDeliveryOrigin {
    Initial,
    Escalation { step_index: u32 },
    Recovery,
}

/// Structured, redacted alert payload handed to an adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertDeliveryPayload {
    pub history_id: u64,
    pub fact_kind: AlertFactKind,
    pub origin: AlertDeliveryOrigin,
    #[serde(with = "super::model::severity_wire")]
    pub severity: AlertSeverity,
    pub rule_id: AlertRuleId,
    pub instance_id: AlertInstanceId,
    pub metric: AlertMetric,
    pub target_label: String,
    pub observed_at_ms: u64,
    pub redaction: AlertPayloadRedaction,
}

/// One typed delivery request for an injected adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertDeliveryRequest {
    pub id: String,
    pub route_id: String,
    pub target: AlertRouteTarget,
    pub payload: AlertDeliveryPayload,
}

/// Typed failure reason; raw adapter error strings are never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertDeliveryFailureReason {
    AdapterUnavailable,
    TransportError,
    AdapterRejected,
    RateLimited,
    TimedOut,
    AuthenticationFailed,
    InvalidPayload,
}

/// Typed skip reason. A skipped delivery is terminal and never retried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertDeliverySkipReason {
    ExternalSendingDisabled,
    RouteDisabled,
    UnsupportedTarget,
    AdapterOptOut,
    NoAdapterConfigured,
}

/// Typed delivery receipt outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AlertDeliveryOutcome {
    Delivered,
    Failed { reason: AlertDeliveryFailureReason },
    Skipped { reason: AlertDeliverySkipReason },
}

/// Port injected by the application layer; core defines only the contract.
pub trait AlertDeliveryAdapter {
    fn deliver(&mut self, request: &AlertDeliveryRequest) -> AlertDeliveryOutcome;
}

/// One bounded attempt recorded in a delivery report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertDeliveryAttempt {
    pub attempt: u8,
    pub outcome: AlertDeliveryOutcome,
}

/// Final result plus every bounded retry attempt and its audit entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertDeliveryReport {
    pub request_id: String,
    pub route_id: String,
    pub target: AlertRouteTarget,
    pub attempts: Vec<AlertDeliveryAttempt>,
    pub final_outcome: AlertDeliveryOutcome,
    pub retries_exhausted: bool,
    pub audit: Vec<RoutingAuditEntry>,
}

/// Deliver one request through an injected adapter with a bounded immediate
/// retry budget. Only typed `Failed` outcomes retry; `Delivered` and
/// `Skipped` stop immediately. All timestamps come from `now_ms`.
pub fn dispatch_alert_delivery(
    adapter: &mut dyn AlertDeliveryAdapter,
    request: &AlertDeliveryRequest,
    retry: &DeliveryRetryPolicy,
    now_ms: u64,
) -> AlertDeliveryReport {
    let max_attempts = retry.max_attempts.clamp(1, MAX_DELIVERY_ATTEMPTS);
    let mut final_outcome = adapter.deliver(request);
    let mut attempts = vec![AlertDeliveryAttempt {
        attempt: 1,
        outcome: final_outcome.clone(),
    }];
    let mut attempt_number = 1u8;
    while matches!(final_outcome, AlertDeliveryOutcome::Failed { .. })
        && attempt_number < max_attempts
    {
        attempt_number = attempt_number.saturating_add(1);
        final_outcome = adapter.deliver(request);
        attempts.push(AlertDeliveryAttempt {
            attempt: attempt_number,
            outcome: final_outcome.clone(),
        });
    }
    let retries_exhausted = matches!(final_outcome, AlertDeliveryOutcome::Failed { .. })
        && attempts.len() == usize::from(max_attempts);
    let mut audit = Vec::with_capacity(attempts.len().saturating_add(1));
    for attempt in &attempts {
        audit.push(RoutingAuditEntry {
            at_ms: now_ms,
            event: RoutingAuditEvent::DeliveryAttempt {
                request_id: request.id.clone(),
                route_id: request.route_id.clone(),
                attempt: attempt.attempt,
                outcome: attempt.outcome.clone(),
            },
        });
    }
    if retries_exhausted {
        audit.push(RoutingAuditEntry {
            at_ms: now_ms,
            event: RoutingAuditEvent::DeliveryRetriesExhausted {
                request_id: request.id.clone(),
                route_id: request.route_id.clone(),
                attempts: attempt_number,
            },
        });
    }
    AlertDeliveryReport {
        request_id: request.id.clone(),
        route_id: request.route_id.clone(),
        target: request.target.clone(),
        attempts,
        final_outcome,
        retries_exhausted,
        audit,
    }
}

/// Build a bounded, redacted payload label through the shared DIAG-0809 core
/// redaction authority. Sensitive `KEY=VALUE` tokens are masked, control
/// characters become spaces, whitespace collapses and the result is capped
/// with an ellipsis.
#[must_use]
pub(super) fn sanitize_target_label(raw: &str) -> String {
    redact_diagnostic_text(raw, MAX_PAYLOAD_LABEL_CHARS)
}
