//! Pre-action backup, restore advice, and rollback plan vocabulary.
//!
//! All restore representations are typed operations; no shell command or
//! arbitrary program string is represented.

use serde::{Deserialize, Serialize};

use super::model::{
    DangerousTarget, PriorState, ScheduledTaskDescriptor, ServiceDescriptor, ServiceRecoveryPolicy,
    ServiceStartupType, ServiceTarget, StartupItemDescriptor,
};
use super::validation::BackupUnavailableReason;

/// Captured prior state before mutation, or an honest typed unavailability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "backup_state", rename_all = "snake_case")]
pub enum BackupState {
    Captured {
        reference: String,
        prior_state: PriorState,
    },
    NotRequiredTransient,
    Unavailable {
        reason: BackupUnavailableReason,
    },
}

/// Typed pre-action restore advice; never a shell command string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "restore_advice", rename_all = "snake_case")]
pub enum RestoreAdvice {
    RestoreServiceStartupType {
        target: ServiceTarget,
        startup_type: ServiceStartupType,
    },
    RestoreServiceRecoveryPolicy {
        target: ServiceTarget,
        policy: ServiceRecoveryPolicy,
    },
    RecreateServiceFromBackup {
        descriptor: ServiceDescriptor,
    },
    RestoreStartupItemFromBackup {
        descriptor: StartupItemDescriptor,
    },
    RestoreScheduledTaskFromBackup {
        descriptor: ScheduledTaskDescriptor,
    },
    NoneTransient {
        target: ServiceTarget,
    },
    Unavailable {
        reason: BackupUnavailableReason,
    },
}

/// One typed rollback operation; no shell/command-string variant exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rollback_step", rename_all = "snake_case")]
pub enum RollbackStep {
    VerifyTarget {
        target: DangerousTarget,
    },
    RestoreServiceStartupType {
        target: ServiceTarget,
        startup_type: ServiceStartupType,
    },
    RestoreServiceRecoveryPolicy {
        target: ServiceTarget,
        policy: ServiceRecoveryPolicy,
    },
    RecreateServiceFromBackup {
        descriptor: ServiceDescriptor,
    },
    RestoreStartupItemFromBackup {
        descriptor: StartupItemDescriptor,
    },
    RestoreScheduledTaskFromBackup {
        descriptor: ScheduledTaskDescriptor,
    },
    VerifyRestoredState {
        expected: PriorState,
    },
}

/// Rollback plan that requires its own confirmation and observed restore
/// verification before `Restored` may be reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackPlan {
    pub target: DangerousTarget,
    pub expected_prior_state: PriorState,
    pub steps: Vec<RollbackStep>,
    pub restore_advice: RestoreAdvice,
    pub requires_confirmation: bool,
}

/// Availability of a verified rollback for a planned action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rollback_availability", rename_all = "snake_case")]
pub enum RollbackAvailability {
    Available { plan: Box<RollbackPlan> },
    Unavailable { reason: BackupUnavailableReason },
    NotApplicable,
}
