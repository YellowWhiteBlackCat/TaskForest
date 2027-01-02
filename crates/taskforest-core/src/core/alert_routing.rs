//! Alert routing, silence windows, deduplication and escalation policy
//! (OPS-0903).
//!
//! This module is the pure, platform-neutral routing model for alert facts.
//! It owns typed route targets, per-route minimum severity filters that are
//! disabled by default (including external webhook sending), absolute and
//! weekly/timezone-offset silence windows with paused/disabled states,
//! bounded deduplication with first/last occurrence tracking, bounded delayed
//! escalation, recovery behavior and a bounded audit ledger.
//!
//! Evaluation is deterministic over caller-supplied millisecond timestamps and
//! previous router state: no wall clock, filesystem, network or OS I/O is
//! performed here. Silence and dedupe suppression never drop historical alert
//! facts; every fact is retained in the bounded history with a typed
//! disposition. Delivery is expressed as redacted structured requests plus an
//! [`AlertDeliveryAdapter`] port so the application layer can inject concrete
//! adapters while core keeps typed receipts (`Delivered`, `Failed`, `Skipped`)
//! and bounded retry/audit semantics.

mod delivery;
mod engine;
mod model;
mod outcome;
mod policy;

pub use delivery::{
    AlertDeliveryAdapter, AlertDeliveryAttempt, AlertDeliveryFailureReason, AlertDeliveryOrigin,
    AlertDeliveryOutcome, AlertDeliveryPayload, AlertDeliveryReport, AlertDeliveryRequest,
    AlertDeliverySkipReason, AlertPayloadRedaction, dispatch_alert_delivery,
};
pub use engine::AlertRouter;
pub use model::{
    AlertDedupeKey, AlertFactKind, AlertRoutingFact, AlertRoutingValidationError,
    MAX_DEDUPE_ENTRIES, MAX_DELIVERY_ATTEMPTS, MAX_ESCALATION_STEPS, MAX_OPEN_INCIDENTS,
    MAX_PAYLOAD_LABEL_CHARS, MAX_ROUTING_AUDIT_ENTRIES, MAX_ROUTING_HISTORY_ENTRIES,
    MAX_ROUTING_ID_CHARS, MAX_ROUTING_ROUTES, MAX_SILENCE_WINDOWS, MAX_TIMEZONE_OFFSET_MINUTES,
    MINUTES_PER_DAY, SilenceSchedule, SilenceWindow, SilenceWindowState, Weekday,
};
pub use outcome::{
    AlertHistoryDisposition, AlertRouteOutcome, AlertRouteOutcomeKind, AlertRouteRecipient,
    AlertRoutingDecision, AlertRoutingHistoryEntry, DedupeEntry, DedupeResolution,
    EscalationDecision, RouteSkipReason, RoutingAuditEntry, RoutingAuditEvent, RoutingSuppression,
    SilenceWindowMatch,
};
pub use policy::{
    AlertRoute, AlertRouteTarget, AlertRoutingPolicy, DedupePolicy, DeliveryRetryPolicy,
    EscalationPolicy, EscalationStep, RecoveryPolicy,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_alert_routing_tests.rs"]
mod tests;
