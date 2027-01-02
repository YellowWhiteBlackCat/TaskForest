//! Windows system-entry integration contracts (PLAT-0906 / ADR-069).
//!
//! This module owns the pure, platform-neutral vocabulary for replacing the
//! Windows Task Manager entry, registering a global show/hide hotkey, running
//! a new task from a bounded argv vector, and restarting the verified system
//! Explorer process. Every capability is opt-in and disabled by default,
//! requires explicit per-capability consent, exact identity, typed
//! confirmation bound to action+identity+snapshot revision, and bounded audit.
//!
//! Boundaries:
//!
//! - Nothing here reads or writes the registry, spawns a process, registers a
//!   hotkey, or reads a clock. Plans carry `PlannedNotExecuted` and never claim
//!   execution; post-state receipts must be supplied by an adapter.
//! - Entry replacement and restore claim success only after an observed
//!   registry post-state matches the expected value exactly.
//! - "Run new task" is an exact absolute executable plus a bounded argument
//!   vector and explicit working directory. There is no command-string API,
//!   shell interpreter, pipeline, or redirection path.
//! - Explorer restart targets only the verified `explorer.exe` identity
//!   (PID plus provider start token) and refuses stale or unobserved identity.
//! - Windows is the only native platform for these actions; Linux and macOS
//!   are typed `Unsupported` in the support matrix.

mod audit;
mod confirmation;
mod error;
mod explorer;
mod hotkey;
mod model;
mod registry;
mod run_task;
mod steps;
mod task_manager;
mod validation;

pub use audit::{
    MAX_SYSTEM_ENTRY_AUDIT_ENTRIES, SystemEntryAuditEntry, SystemEntryAuditLog,
    SystemEntryAuditOutcome, SystemEntryAuditTarget, run_task_argument_digest,
};
pub use confirmation::{
    SystemEntryConfirmation, SystemEntryConfirmationToken, validate_system_entry_confirmation,
};
pub use error::{
    ArgumentIssue, ConsentIssue, ExecutableIssue, PathIssue, SystemEntryError, SystemEntryFailure,
    SystemEntryPermissionGate,
};
pub use explorer::{
    ExplorerRestartOutcome, ExplorerRestartPlan, ExplorerRestartReceipt, ExplorerRestartRecord,
    ExplorerRestartRequest, ExplorerRestartTarget, MAX_EXPLORER_IMAGE_CHARS,
    evaluate_explorer_restart, plan_explorer_restart,
};
pub use hotkey::{
    HotkeyChord, HotkeyChordError, HotkeyKey, HotkeyLifecycleAction, HotkeyRegistration,
    HotkeyRegistrationPlan, HotkeyRegistrationRequest, MAX_HOTKEY_OWNER_CHARS,
    MAX_HOTKEY_REGISTRATIONS, plan_hotkey_registration,
};
pub use model::{
    MAX_SYSTEM_ENTRY_CONSENT_ACTOR_CHARS, MAX_SYSTEM_ENTRY_HANDLER_CHARS, SystemEntryAction,
    SystemEntryActionKind, SystemEntryCapability, SystemEntryConsent, SystemEntryExecutionState,
    SystemEntryIdentityField, SystemEntryIdentityIssue, SystemEntryPlatform,
    SystemEntryPreferences, system_entry_capability_support, system_entry_platform_support,
};
pub use registry::{
    MAX_TASK_MANAGER_KEY_CHARS, MAX_TASK_MANAGER_VALUE_DATA_CHARS,
    MAX_TASK_MANAGER_VALUE_NAME_CHARS, RegistryHive, RegistryValueState, TaskManagerEntryLocation,
    TaskManagerEntryObservation, TaskManagerEntryReceipt,
};
pub use run_task::{
    ExecutableResolutionPolicy, MAX_RUN_TASK_ARGUMENT_CHARS, MAX_RUN_TASK_ARGUMENTS,
    MAX_RUN_TASK_EXECUTABLE_CHARS, MAX_RUN_TASK_TOTAL_ARG_CHARS, MAX_RUN_TASK_WORKING_DIR_CHARS,
    RunTaskFailure, RunTaskIdentity, RunTaskOutcome, RunTaskPlan, RunTaskReceipt, RunTaskRecord,
    RunTaskRequest, evaluate_run_task, plan_run_task,
};
pub use steps::{SystemEntryOperation, SystemEntryStep};
pub use task_manager::{
    OpenOriginalTaskManagerPlan, OpenOriginalTaskManagerRequest, TaskManagerReplacementOutcome,
    TaskManagerReplacementPlan, TaskManagerReplacementRecord, TaskManagerReplacementRequest,
    TaskManagerRestoreOutcome, TaskManagerRestorePlan, TaskManagerRestoreRecord,
    TaskManagerRestoreRequest, TaskManagerRollbackRecord, TemporaryOriginalTaskManagerLaunch,
    evaluate_task_manager_replacement, evaluate_task_manager_restore,
    plan_open_original_task_manager, plan_task_manager_replacement, plan_task_manager_restore,
};
pub use validation::{evaluate_system_entry_permission, validate_task_manager_entry_location};

#[cfg(test)]
#[path = "../../tests/headless/core_core_system_entry_tests.rs"]
mod tests;
