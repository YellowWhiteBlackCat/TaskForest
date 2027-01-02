//! Extended startup inventory, invalidation evidence, and reversible action
//! plans (PLAT-0905).
//!
//! This module owns the platform-neutral vocabulary for extended startup
//! sources that sit beside the baseline [`crate::core::startup`] inventory:
//! systemd timers, cron jobs, XDG autostart entries, launchd agents/daemons,
//! and non-system Windows scheduled tasks.
//!
//! Boundaries:
//!
//! - The model is pure: it reads no filesystem, path, command, or clock.
//! - A missing target (path or executable) is typed as an invalidation
//!   marker, never folded into the disabled state.
//! - Availability uses the honest five-state vocabulary (`Available`,
//!   `MissingObservation`, `PermissionDenied`, `Unsupported`,
//!   `ExternalBlocked`), with a platform support matrix helper for
//!   Linux/Windows/macOS.
//! - Enable/disable plans are reversible, require explicit confirmation bound
//!   to the exact identity and snapshot revision, and never execute. Delete
//!   additionally requires a second confirmation step plus a backup/rollback
//!   reference and is planned only; no OS write path exists here.
//! - No command, argv, script, or shell-string API exists on the action model.

mod action;
mod inventory;
mod model;

pub use action::{
    StartupExtensionAction, StartupExtensionActionPlan, StartupExtensionActionRequest,
    StartupExtensionBackupReference, StartupExtensionConfirmation,
    StartupExtensionConfirmationToken, StartupExtensionExecutionState,
    StartupExtensionIdentityField, StartupExtensionIdentityIssue, StartupExtensionPlanError,
    StartupExtensionRollback, plan_startup_extension_action,
    startup_extension_privilege_requirement,
};
pub use inventory::{
    StartupExtensionInventory, StartupExtensionSourceOutcome, StartupExtensionSourceSnapshot,
    sort_startup_extension_rows,
};
pub use model::{
    MAX_STARTUP_EXTENSION_BACKUP_REF_CHARS, MAX_STARTUP_EXTENSION_ID_CHARS,
    MAX_STARTUP_EXTENSION_LOCATOR_CHARS, MAX_STARTUP_EXTENSION_ROWS,
    MAX_STARTUP_EXTENSION_SCHEDULE_CHARS, MAX_STARTUP_EXTENSION_TEXT_CHARS, StartupEnabledState,
    StartupExtensionActionKind, StartupExtensionAvailability, StartupExtensionIdentity,
    StartupExtensionKind, StartupExtensionOwner, StartupExtensionPlatform, StartupExtensionRow,
    StartupInvalidation, StartupInvalidationReason, StartupSchedule,
    bounded_startup_extension_text, startup_extension_action_platform_support,
    startup_extension_platform_availability, startup_extension_platform_support,
    startup_scope_token,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_startup_extensions_tests.rs"]
mod tests;
