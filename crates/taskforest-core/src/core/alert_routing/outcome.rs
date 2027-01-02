//! Public outcome, audit and decision vocabulary for the pure alert router:
//! typed skip/suppression reasons, dedupe snapshots, bounded audit events,
//! per-fact decisions and delayed escalation decisions.

use serde::{Deserialize, Serialize};

use crate::core::alerts::{AlertInstanceId, AlertSeverity};

use super::delivery::{AlertDeliveryOutcome, AlertDeliveryRequest};
use super::model::{AlertDedupeKey, AlertRoutingFact};
use super::policy::AlertRouteTarget;

/// Why a route did not produce a delivery request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum RouteSkipReason {
    RouteDisabled,
    BelowMinimumSeverity {
        #[serde(with = "super::model::severity_wire")]
        minimum: AlertSeverity,
    },
    SuppressedBySilence,
    SuppressedByDedupe,
    RecoveryDisabled,
    RecoveryOptOut,
    UnknownRoute,
}

/// Global suppression decision applied before per-route eligibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum RoutingSuppression {
    SilenceWindow { window_id: String },
    Deduplication { key: AlertDedupeKey },
    RecoveryDisabled,
}

/// Matched active silence window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SilenceWindowMatch {
    pub window_id: String,
}

/// Bounded first/last occurrence tracker for one dedupe key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DedupeEntry {
    pub key: AlertDedupeKey,
    pub first_seen_ms: u64,
    pub last_seen_ms: u64,
    pub last_emitted_ms: u64,
    pub occurrence_count: u32,
    pub suppressed_count: u32,
}

/// Typed dedupe outcome for one fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "resolution", rename_all = "snake_case")]
pub enum DedupeResolution {
    NotConfigured,
    FirstOccurred {
        entry: DedupeEntry,
    },
    WindowElapsed {
        entry: DedupeEntry,
    },
    Suppressed {
        entry: DedupeEntry,
        suppress_until_ms: u64,
    },
    RecoveryCleared {
        key: AlertDedupeKey,
        occurrence_count: u32,
        last_seen_ms: u64,
    },
    RecoveryNoEntry {
        key: AlertDedupeKey,
    },
}

/// Typed audit event for every routing decision family.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum RoutingAuditEvent {
    RouteQueued {
        route_id: String,
        target: AlertRouteTarget,
    },
    RouteSkipped {
        route_id: String,
        reason: RouteSkipReason,
    },
    SilenceSuppressed {
        window_id: String,
    },
    DedupeEmitted {
        key: AlertDedupeKey,
        occurrence_count: u32,
    },
    DedupeSuppressed {
        key: AlertDedupeKey,
        suppressed_count: u32,
    },
    DedupeRecoveryCleared {
        key: AlertDedupeKey,
    },
    EscalationTriggered {
        instance_id: AlertInstanceId,
        step_index: u32,
    },
    EscalationRouteQueued {
        instance_id: AlertInstanceId,
        step_index: u32,
        route_id: String,
        target: AlertRouteTarget,
    },
    EscalationRouteSkipped {
        instance_id: AlertInstanceId,
        step_index: u32,
        route_id: String,
        reason: RouteSkipReason,
    },
    RecoveryQueued {
        route_id: String,
        target: AlertRouteTarget,
    },
    RecoverySuppressed {
        reason: RoutingSuppression,
    },
    DeliveryAttempt {
        request_id: String,
        route_id: String,
        attempt: u8,
        outcome: AlertDeliveryOutcome,
    },
    DeliveryRetriesExhausted {
        request_id: String,
        route_id: String,
        attempts: u8,
    },
}

/// Timestamped audit entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutingAuditEntry {
    pub at_ms: u64,
    pub event: RoutingAuditEvent,
}

/// One typed recipient queued for delivery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertRouteRecipient {
    pub route_id: String,
    pub target: AlertRouteTarget,
}

/// Per-route decision outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum AlertRouteOutcomeKind {
    Queued { request_id: String },
    Skipped { reason: RouteSkipReason },
}

/// One route's evaluated outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertRouteOutcome {
    pub route_id: String,
    pub target: AlertRouteTarget,
    pub outcome: AlertRouteOutcomeKind,
}

/// Summary recorded with the retained fact; suppression never drops the fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "disposition", rename_all = "snake_case")]
pub enum AlertHistoryDisposition {
    Routed { recipient_count: usize },
    Suppressed { reason: RoutingSuppression },
}

/// Bounded historical alert fact plus its routing disposition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertRoutingHistoryEntry {
    pub id: u64,
    pub fact: AlertRoutingFact,
    pub disposition: AlertHistoryDisposition,
}

/// Complete pure output for one evaluated alert fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertRoutingDecision {
    pub history_entry: AlertRoutingHistoryEntry,
    pub silence: Option<SilenceWindowMatch>,
    pub dedupe: DedupeResolution,
    pub suppression: Option<RoutingSuppression>,
    pub route_outcomes: Vec<AlertRouteOutcome>,
    pub recipients: Vec<AlertRouteRecipient>,
    pub delivery_requests: Vec<AlertDeliveryRequest>,
    pub audit: Vec<RoutingAuditEntry>,
}

/// One delayed escalation rung triggered by [`super::AlertRouter::evaluate_escalations`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscalationDecision {
    pub instance_id: AlertInstanceId,
    pub step_index: u32,
    pub delay_ms: u64,
    pub triggered_at_ms: u64,
    pub suppression: Option<RoutingSuppression>,
    pub route_outcomes: Vec<AlertRouteOutcome>,
    pub recipients: Vec<AlertRouteRecipient>,
    pub delivery_requests: Vec<AlertDeliveryRequest>,
    pub audit: Vec<RoutingAuditEntry>,
}
