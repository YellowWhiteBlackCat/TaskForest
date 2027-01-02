//! Container/sandbox runtime resource inventory and alert integration model
//! (OPS-0916).
//!
//! This module owns the platform-neutral model for read-only container and
//! desktop-sandbox resource facts, their typed per-field availability, runtime
//! source outcomes, deterministic bounded list snapshots, threshold alert
//! bindings/evaluation, history references and structured-export table
//! builders.
//!
//! Honesty contract:
//!
//! - An observed empty list, an unreachable runtime daemon, a permission
//!   refusal, an absent runtime, an unsupported source and a malformed payload
//!   are distinct typed outcomes. None folds into another.
//! - Every resource fact carries its own typed availability; missing data is
//!   never zero, and percent metrics require every contributing observation.
//! - Container identity is the composite of host scope, runtime family and the
//!   runtime-issued container/app id. Display names and PID namespaces are not
//!   identity keys and never merge rows.
//! - Alert evaluation is pure and stateless: unobserved metrics produce no
//!   alert fact, so missing data never triggers a false low/zero alert.
//! - The module has no container-control surface: nothing here starts, stops,
//!   restarts, removes, execs into or otherwise mutates a container.
//!
//! The Linux read-only fixture parsing seam lives in
//! `taskmanager-platform-linux` and produces the core types from bounded
//! fixture strings without contacting a real runtime daemon.

mod alert;
mod export;
mod model;
mod snapshot;

pub use alert::{
    ContainerAlertCondition, ContainerAlertFact, ContainerAlertMetric, ContainerAlertObservation,
    ContainerAlertRule, ContainerAlertTarget, MAX_CONTAINER_ALERT_FACTS, evaluate_container_alerts,
};
pub use export::{
    CONTAINER_ALERT_FACTS_SCHEMA, CONTAINER_ALERT_FACTS_SCHEMA_ID,
    CONTAINER_ALERT_FACTS_SCHEMA_VERSION, CONTAINER_INVENTORY_SCHEMA,
    CONTAINER_INVENTORY_SCHEMA_ID, CONTAINER_INVENTORY_SCHEMA_VERSION, ContainerHistoryMetric,
    ContainerHistoryRecordRef, MAX_CONTAINER_HISTORY_REFS, container_alert_facts_table,
    container_history_refs, container_inventory_table,
};
pub use model::{
    ContainerField, ContainerFieldAvailability, ContainerHostScope, ContainerInventoryEntry,
    ContainerInventoryIdentity, ContainerOwningApp, ContainerResourceFacts, ContainerRestartPolicy,
    ContainerRunState, MAX_CONTAINER_APP_CHARS, MAX_CONTAINER_ID_CHARS,
    MAX_CONTAINER_INVENTORY_ROWS, MAX_CONTAINER_NAME_CHARS, MAX_CONTAINER_SOURCES,
    container_runtime_code,
};
pub use snapshot::{
    ContainerInventoryOutcome, ContainerInventorySnapshot, ContainerSourceOutcome,
    ContainerSourceSnapshot,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_container_inventory_tests.rs"]
mod tests;
