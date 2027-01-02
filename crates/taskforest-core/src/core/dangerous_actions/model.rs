//! Typed dangerous service/startup action identities, payloads, snapshots,
//! and pure outcome vocabulary (OPS-0915 / ADR-070).
//!
//! Every target uses provider-issued exact identity fields. Display names are
//! presentation only and never authorize an action. The model exposes no
//! command, argv, script, or shell string: actions are closed typed variants.

use serde::{Deserialize, Serialize};

use crate::core::services::ServiceScope;
use crate::core::startup::{
    StartupControlPolicy, StartupEntryId, StartupEntryLocator, StartupScope, StartupSource,
};
use crate::core::target::ServiceId;

/// Maximum bounded length for one exact identity text field.
pub const MAX_DANGEROUS_IDENTITY_CHARS: usize = 256;
/// Maximum bounded length for a startup locator (file path or native key).
pub const MAX_DANGEROUS_LOCATOR_CHARS: usize = 4096;
/// Maximum number of typed recovery actions in one ladder.
pub const MAX_RECOVERY_LADDER_STEPS: usize = 8;
/// Maximum accepted failure-counter reset window (seven days).
pub const MAX_RECOVERY_RESET_WINDOW_SECS: u32 = 604_800;

/// Operating-system axis for the dangerous-action support matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DangerousPlatform {
    Linux,
    Windows,
    MacOs,
}

impl DangerousPlatform {
    /// Stable machine token used by typed confirmation bindings.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::MacOs => "mac_os",
        }
    }
}

/// Native service manager provider identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceProvider {
    Systemd,
    WindowsScm,
    Launchd,
}

impl ServiceProvider {
    /// The one platform on which this provider is native.
    #[must_use]
    pub const fn platform(self) -> DangerousPlatform {
        match self {
            Self::Systemd => DangerousPlatform::Linux,
            Self::WindowsScm => DangerousPlatform::Windows,
            Self::Launchd => DangerousPlatform::MacOs,
        }
    }

    /// Stable machine token used by typed confirmation bindings.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::Systemd => "systemd",
            Self::WindowsScm => "windows_scm",
            Self::Launchd => "launchd",
        }
    }
}

/// Exact native service start type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceStartupType {
    Boot,
    System,
    Auto,
    Manual,
    Disabled,
}

impl ServiceStartupType {
    /// Stable machine token used by confirmation bindings and audit digests.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::Boot => "boot",
            Self::System => "system",
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::Disabled => "disabled",
        }
    }
}

/// Restart policy half of a service recovery configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceRestartPolicy {
    No,
    OnFailure,
    Always,
}

impl ServiceRestartPolicy {
    /// Stable machine token used by confirmation bindings.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::OnFailure => "on_failure",
            Self::Always => "always",
        }
    }
}

/// One typed rung of a service recovery action ladder.
///
/// No arbitrary program/command rung exists: only these closed operations may
/// be represented, so no command string can cross the action boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceRecoveryAction {
    NoAction,
    RestartService,
    RebootSystem,
}

impl ServiceRecoveryAction {
    /// Stable machine token used by confirmation bindings.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::NoAction => "no_action",
            Self::RestartService => "restart_service",
            Self::RebootSystem => "reboot_system",
        }
    }
}

/// Typed recovery policy: restart behavior plus an ordered action ladder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceRecoveryPolicy {
    pub restart_policy: ServiceRestartPolicy,
    pub action_ladder: Vec<ServiceRecoveryAction>,
    pub reset_failure_window_secs: u32,
}

impl ServiceRecoveryPolicy {
    /// Build a bounded typed recovery policy.
    #[must_use]
    pub fn new(
        restart_policy: ServiceRestartPolicy,
        action_ladder: Vec<ServiceRecoveryAction>,
        reset_failure_window_secs: u32,
    ) -> Self {
        Self {
            restart_policy,
            action_ladder,
            reset_failure_window_secs,
        }
    }
}

/// Exact service identity: provider, scope, opaque provider id, native name.
///
/// The native `name` is the exact service/unit name, never a display-name or
/// fuzzy search key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceTarget {
    pub provider: ServiceProvider,
    pub scope: ServiceScope,
    pub id: ServiceId,
    pub name: String,
}

/// Exact startup item identity: opaque id, native locator/path, owner user,
/// source mechanism, and known scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupItemTarget {
    pub id: StartupEntryId,
    pub path: StartupEntryLocator,
    pub user: String,
    pub source: StartupSource,
    pub scope: StartupScope,
}

/// Task Scheduler / PLAT-0905 task scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduledTaskScope {
    System,
    User,
}

impl ScheduledTaskScope {
    /// Stable machine token used by confirmation bindings.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
        }
    }
}

/// Typed integration reference to a `PLAT-0905` scheduled task.
///
/// The exact full task path plus provider task id identify the target; a
/// display name or task leaf name alone never authorizes an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledTaskTarget {
    pub task_id: String,
    pub path: String,
    pub scope: ScheduledTaskScope,
}

/// Marker distinguishing a retained-but-disabled/ghost startup record from
/// deletion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupInvalidationMarker {
    /// The record is still present, disabled, and marked invalid because its
    /// target path/executable no longer exists.
    DisabledButPresent,
    /// The record is a ghost/orphan entry retained in inventory but marked
    /// invalid; the backing native object is already absent.
    Ghost,
}

impl StartupInvalidationMarker {
    /// Stable machine token used by confirmation bindings.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::DisabledButPresent => "disabled_but_present",
            Self::Ghost => "ghost",
        }
    }
}

/// Full captured service descriptor used as delete backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceDescriptor {
    pub target: ServiceTarget,
    pub startup_type: ServiceStartupType,
    pub recovery_policy: ServiceRecoveryPolicy,
}

/// Full captured startup item descriptor used as backup for delete/marking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupItemDescriptor {
    pub target: StartupItemTarget,
    pub enabled: bool,
    pub invalidation: Option<StartupInvalidationMarker>,
    pub control_policy: StartupControlPolicy,
}

/// Full captured scheduled task descriptor used as backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledTaskDescriptor {
    pub target: ScheduledTaskTarget,
    pub enabled: bool,
}

/// Closed dangerous action vocabulary. There is deliberately no command-line,
/// script, interpreter, or arbitrary program variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum DangerousAction {
    ServiceRestart {
        target: ServiceTarget,
    },
    ServiceSetStartupType {
        target: ServiceTarget,
        startup_type: ServiceStartupType,
    },
    ServiceSetRecoveryPolicy {
        target: ServiceTarget,
        policy: ServiceRecoveryPolicy,
    },
    ServiceDelete {
        target: ServiceTarget,
    },
    StartupItemDelete {
        target: StartupItemTarget,
    },
    StartupItemMarkInvalidated {
        target: StartupItemTarget,
        marker: StartupInvalidationMarker,
    },
    ScheduledTaskDisable {
        target: ScheduledTaskTarget,
    },
    ScheduledTaskDelete {
        target: ScheduledTaskTarget,
    },
}

/// Coarse action kind used by the platform support matrix and audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DangerousActionKind {
    ServiceRestart,
    ServiceSetStartupType,
    ServiceSetRecoveryPolicy,
    ServiceDelete,
    StartupItemDelete,
    StartupItemMarkInvalidated,
    ScheduledTaskDisable,
    ScheduledTaskDelete,
}

impl DangerousActionKind {
    /// Stable machine token used by confirmation bindings.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::ServiceRestart => "service_restart",
            Self::ServiceSetStartupType => "service_set_startup_type",
            Self::ServiceSetRecoveryPolicy => "service_set_recovery_policy",
            Self::ServiceDelete => "service_delete",
            Self::StartupItemDelete => "startup_item_delete",
            Self::StartupItemMarkInvalidated => "startup_item_mark_invalidated",
            Self::ScheduledTaskDisable => "scheduled_task_disable",
            Self::ScheduledTaskDelete => "scheduled_task_delete",
        }
    }

    /// Irreversible deletion requires the second typed confirmation step.
    #[must_use]
    pub const fn is_irreversible(self) -> bool {
        matches!(
            self,
            Self::ServiceDelete | Self::StartupItemDelete | Self::ScheduledTaskDelete
        )
    }
}

impl DangerousAction {
    /// Coarse action kind.
    #[must_use]
    pub const fn kind(&self) -> DangerousActionKind {
        match self {
            Self::ServiceRestart { .. } => DangerousActionKind::ServiceRestart,
            Self::ServiceSetStartupType { .. } => DangerousActionKind::ServiceSetStartupType,
            Self::ServiceSetRecoveryPolicy { .. } => DangerousActionKind::ServiceSetRecoveryPolicy,
            Self::ServiceDelete { .. } => DangerousActionKind::ServiceDelete,
            Self::StartupItemDelete { .. } => DangerousActionKind::StartupItemDelete,
            Self::StartupItemMarkInvalidated { .. } => {
                DangerousActionKind::StartupItemMarkInvalidated
            }
            Self::ScheduledTaskDisable { .. } => DangerousActionKind::ScheduledTaskDisable,
            Self::ScheduledTaskDelete { .. } => DangerousActionKind::ScheduledTaskDelete,
        }
    }

    /// Owned exact target identity for audit and plan projections.
    #[must_use]
    pub fn target(&self) -> DangerousTarget {
        match self {
            Self::ServiceRestart { target }
            | Self::ServiceSetStartupType { target, .. }
            | Self::ServiceSetRecoveryPolicy { target, .. }
            | Self::ServiceDelete { target } => DangerousTarget::Service(target.clone()),
            Self::StartupItemDelete { target }
            | Self::StartupItemMarkInvalidated { target, .. } => {
                DangerousTarget::StartupItem(target.clone())
            }
            Self::ScheduledTaskDisable { target } | Self::ScheduledTaskDelete { target } => {
                DangerousTarget::ScheduledTask(target.clone())
            }
        }
    }
}

/// Exact target family address used by audit entries and rollback plans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "target_kind", rename_all = "snake_case")]
pub enum DangerousTarget {
    Service(ServiceTarget),
    StartupItem(StartupItemTarget),
    ScheduledTask(ScheduledTaskTarget),
}

/// Prior state captured before a mutation and required for verified rollback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state_kind", rename_all = "snake_case")]
pub enum PriorState {
    ServiceStartupType {
        target: ServiceTarget,
        startup_type: ServiceStartupType,
    },
    ServiceRecoveryPolicy {
        target: ServiceTarget,
        policy: ServiceRecoveryPolicy,
    },
    ServiceDescriptor {
        descriptor: ServiceDescriptor,
    },
    StartupItemDescriptor {
        descriptor: StartupItemDescriptor,
    },
    ScheduledTaskDescriptor {
        descriptor: ScheduledTaskDescriptor,
    },
}

/// Observed or expected post-change state used to verify an execution or
/// rollback receipt. Claiming success requires observing this exact state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state_kind", rename_all = "snake_case")]
pub enum ObservedState {
    ServiceRunning {
        target: ServiceTarget,
    },
    ServiceStartupType {
        target: ServiceTarget,
        startup_type: ServiceStartupType,
    },
    ServiceRecoveryPolicy {
        target: ServiceTarget,
        policy: ServiceRecoveryPolicy,
    },
    ServiceAbsent {
        target: ServiceTarget,
    },
    StartupItemPresent {
        target: StartupItemTarget,
        enabled: bool,
        invalidation: Option<StartupInvalidationMarker>,
    },
    StartupItemAbsent {
        target: StartupItemTarget,
    },
    ScheduledTaskPresent {
        target: ScheduledTaskTarget,
        enabled: bool,
    },
    ScheduledTaskAbsent {
        target: ScheduledTaskTarget,
    },
}

/// Typed per-step failure reason. Errors are always surfaced, never folded
/// into success or hidden behind an automatic retry/reinstall.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step_failure", rename_all = "snake_case")]
pub enum DangerousStepFailure {
    PermissionDenied,
    Unsupported,
    NotFound,
    IdentityChanged,
    StateChanged,
    PostStateMismatch,
    PostStateUnobserved,
    MissingReceipt,
    ProviderFault,
    TimedOut,
    Rejected,
}

/// Typed rollback failure. Restored is never reported without a matching
/// observed prior-state receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rollback_failure", rename_all = "snake_case")]
pub enum RollbackFailure {
    RollbackUnavailable,
    ConfirmationRequired,
    ConfirmationTokenMismatch,
    StepFailed {
        failure: DangerousStepFailure,
    },
    RestoredStateNotObserved,
    RestoredStateMismatch {
        expected: PriorState,
        actual: PriorState,
    },
}
