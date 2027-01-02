//! Crash, restart and upgrade resilience contract (OPS-0905).
//!
//! This slice owns the pure, deterministic typed model for long-running
//! resilience: single-instance ownership locks, restart classification and
//! recovery, config schema migration / downgrade refusal / upgrade rollback,
//! and frontend reconnect staleness. Every state machine is a function or
//! method over explicit caller-supplied timestamps and observations, never over
//! a clock, filesystem, process or operating-system probe. Unavailable data is
//! carried as typed gap/stale markers and never fabricated as success.

mod config;
mod lock;
mod reconnect;
mod recovery;
mod types;

pub use config::{
    ConfigDocument, ConfigValue, DowngradePolicy, MigratedConfigError, MigrationOp,
    MigrationResult, MigrationStep, MigrationStepFailureReason, ObservedState, RollbackMismatch,
    RollbackVerification, SnapshotReference, SupportedDowngrade, UpgradeRollbackPlan,
    apply_downgrade, migrate_config, verify_rollback,
};
pub use lock::{
    LockAcquireOutcome, LockConflictReason, LockController, LockDescriptor, LockReleaseOutcome,
    LockStaleReason, LockStealOutcome, OwnerObservation,
};
pub use reconnect::{
    ConnectionState, Freshness, ReconnectGap, ReconnectGapReason, ReconnectObservation,
    ReconnectOutcome, ReconnectProjection, ReconnectState,
};
pub use recovery::{
    AlertsCheckpoint, ConfigCheckpoint, CorruptReason, HistoryCheckpoint, PersistedRunState,
    PersistedSection, PriorOwnerLiveness, RECOVERY_SCHEMA_VERSION, RecoveredState, RecoveryResult,
    RestartObservation, SectionRecovery, recover_prior_run,
};
pub use types::{
    InstanceId, LockGeneration, MAX_INSTANCE_ID_CHARS, MAX_RECOVERY_AUDIT_ENTRIES,
    MAX_SNAPSHOT_ID_CHARS, RecoveryAuditEntry, RecoveryAuditKind, RecoveryAuditLog, RecoveryGap,
    RecoveryGapReason, RecoveryOutcome, RecoveryReceipt, RecoverySection, ResilienceError,
    SnapshotId, StaleMarker, StaleReason,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_resilience_tests.rs"]
mod tests;
