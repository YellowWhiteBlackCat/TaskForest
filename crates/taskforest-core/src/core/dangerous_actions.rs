//! Dangerous service/startup actions with explicit typed confirmation,
//! permission/platform gates, bounded audit, and observed-state rollback
//! plans (OPS-0915 / ADR-070).
//!
//! This is a pure platform-neutral model: it reads no OS state, performs no
//! writes, spawns no process, and invokes no shell. Actions are a closed
//! typed enum with exact provider-issued target identity (never fuzzy
//! display-name matching); there is no command/argv/script-string API.
//! Confirmation tokens bind the exact action, target identity, and snapshot
//! revision; irreversible deletions require a second typed confirmation.
//! Planning fails closed on unsupported platforms, missing/denied privilege,
//! stale revisions or identities, group/ambiguous rows, and missing required
//! backups. Execution and rollback outcomes are evaluated from adapter
//! receipts only; success/restored is never fabricated, partial failure is
//! typed, errors stay visible, and no auto-reinstall or silent retry exists.

mod audit;
mod backup;
mod confirmation;
mod execution;
mod gate;
mod model;
mod plan;
mod rollback;
mod snapshot;
mod validation;

pub use audit::{
    AuditField, ConfirmationLevel, DangerousActionAudit, DangerousActionAuditEntry,
    DangerousActionAuditLog, DangerousAuditOutcome, MAX_DANGEROUS_ACTION_AUDIT_ENTRIES,
    MAX_DANGEROUS_ACTION_AUDIT_TEXT_CHARS,
};
pub use backup::{BackupState, RestoreAdvice, RollbackAvailability, RollbackPlan, RollbackStep};
pub use confirmation::{DangerousConfirmation, DangerousConfirmationToken};
pub use execution::{
    DangerousExecutionOutcome, DangerousExecutionRecord, DangerousStepOutcome,
    DangerousStepReceipt, DangerousStepResult, evaluate_execution,
};
pub use gate::{
    ActionPlatformSupport, PermissionGateOutcome, PermissionState, PrivilegeRequirement,
    dangerous_action_platform_support, dangerous_action_privilege_requirement,
    evaluate_permission_gate,
};
pub use model::{
    DangerousAction, DangerousActionKind, DangerousPlatform, DangerousStepFailure, DangerousTarget,
    MAX_DANGEROUS_IDENTITY_CHARS, MAX_DANGEROUS_LOCATOR_CHARS, MAX_RECOVERY_LADDER_STEPS,
    MAX_RECOVERY_RESET_WINDOW_SECS, ObservedState, PriorState, RollbackFailure,
    ScheduledTaskDescriptor, ScheduledTaskScope, ScheduledTaskTarget, ServiceDescriptor,
    ServiceProvider, ServiceRecoveryAction, ServiceRecoveryPolicy, ServiceRestartPolicy,
    ServiceStartupType, ServiceTarget, StartupInvalidationMarker, StartupItemDescriptor,
    StartupItemTarget,
};
pub use plan::{
    DangerousActionPlan, DangerousActionRequest, DangerousActionStep, DangerousOperation,
};
pub use rollback::{
    DangerousRollbackRecord, RollbackConfirmation, RollbackOutcome, RollbackReceipt,
    evaluate_rollback,
};
pub use snapshot::{
    DangerousActionSnapshot, ScheduledTaskInventoryRow, ServiceInventoryRow,
    StartupItemInventoryRow,
};
pub use validation::{
    BackupUnavailableReason, DangerousActionError, IdentityField, IdentityIssue,
    RecoveryPolicyIssue, validate_recovery_policy,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_dangerous_actions_tests.rs"]
mod tests;
