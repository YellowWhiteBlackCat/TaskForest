//! Shared platform, capability, consent, and closed action vocabulary.

use serde::{Deserialize, Serialize};

use crate::core::dangerous_actions::ActionPlatformSupport;

use super::explorer::ExplorerRestartTarget;
use super::hotkey::HotkeyChord;
use super::registry::{RegistryValueState, TaskManagerEntryLocation};
use super::run_task::RunTaskIdentity;

/// Maximum bounded length of a Task Manager replacement/original handler.
pub const MAX_SYSTEM_ENTRY_HANDLER_CHARS: usize = 4096;
/// Maximum bounded length of one consent actor text field.
pub const MAX_SYSTEM_ENTRY_CONSENT_ACTOR_CHARS: usize = 256;

/// Operating-system axis for the Windows system-entry support matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemEntryPlatform {
    Linux,
    Windows,
    MacOs,
}

impl SystemEntryPlatform {
    /// Stable machine token used by confirmation bindings and audit.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::MacOs => "mac_os",
        }
    }
}

/// Independently opt-in system-entry capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemEntryCapability {
    TaskManagerReplacement,
    GlobalShowHideHotkey,
    RunNewTask,
    RestartExplorer,
}

impl SystemEntryCapability {
    /// Stable machine token used by confirmation bindings and audit.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::TaskManagerReplacement => "task_manager_replacement",
            Self::GlobalShowHideHotkey => "global_show_hide_hotkey",
            Self::RunNewTask => "run_new_task",
            Self::RestartExplorer => "restart_explorer",
        }
    }

    /// Primary action kind governed by this capability.
    #[must_use]
    pub const fn primary_action_kind(self) -> SystemEntryActionKind {
        match self {
            Self::TaskManagerReplacement => SystemEntryActionKind::ReplaceTaskManager,
            Self::GlobalShowHideHotkey => SystemEntryActionKind::RegisterShowHideHotkey,
            Self::RunNewTask => SystemEntryActionKind::RunNewTask,
            Self::RestartExplorer => SystemEntryActionKind::RestartExplorer,
        }
    }
}

/// Closed system-entry action vocabulary. No command-string or shell variant
/// exists; "run new task" carries an exact executable plus argv.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemEntryActionKind {
    ReplaceTaskManager,
    RestoreTaskManager,
    OpenOriginalTaskManager,
    RegisterShowHideHotkey,
    UnregisterShowHideHotkey,
    RunNewTask,
    RestartExplorer,
}

impl SystemEntryActionKind {
    /// Stable machine token used by confirmation bindings and audit.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::ReplaceTaskManager => "replace_task_manager",
            Self::RestoreTaskManager => "restore_task_manager",
            Self::OpenOriginalTaskManager => "open_original_task_manager",
            Self::RegisterShowHideHotkey => "register_show_hide_hotkey",
            Self::UnregisterShowHideHotkey => "unregister_show_hide_hotkey",
            Self::RunNewTask => "run_new_task",
            Self::RestartExplorer => "restart_explorer",
        }
    }

    /// Capability that governs this action kind.
    #[must_use]
    pub const fn capability(self) -> SystemEntryCapability {
        match self {
            Self::ReplaceTaskManager | Self::RestoreTaskManager | Self::OpenOriginalTaskManager => {
                SystemEntryCapability::TaskManagerReplacement
            }
            Self::RegisterShowHideHotkey | Self::UnregisterShowHideHotkey => {
                SystemEntryCapability::GlobalShowHideHotkey
            }
            Self::RunNewTask => SystemEntryCapability::RunNewTask,
            Self::RestartExplorer => SystemEntryCapability::RestartExplorer,
        }
    }

    /// Whether this action requires an explicit typed confirmation.
    #[must_use]
    pub const fn requires_confirmation(self) -> bool {
        true
    }
}

/// Platform support matrix for Windows system-entry actions.
///
/// Only Windows is native; Linux and macOS return typed `Unsupported`.
#[must_use]
pub const fn system_entry_platform_support(
    platform: SystemEntryPlatform,
    kind: SystemEntryActionKind,
) -> ActionPlatformSupport {
    match (platform, kind) {
        (SystemEntryPlatform::Windows, _) => ActionPlatformSupport::Supported,
        (SystemEntryPlatform::Linux | SystemEntryPlatform::MacOs, _) => {
            ActionPlatformSupport::Unsupported
        }
    }
}

/// Platform support matrix for one system-entry capability.
#[must_use]
pub const fn system_entry_capability_support(
    platform: SystemEntryPlatform,
    capability: SystemEntryCapability,
) -> ActionPlatformSupport {
    system_entry_platform_support(platform, capability.primary_action_kind())
}

/// Default-off opt-in switches for the four independent capabilities.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemEntryPreferences {
    #[serde(default)]
    pub task_manager_replacement: bool,
    #[serde(default)]
    pub global_show_hide_hotkey: bool,
    #[serde(default)]
    pub run_new_task: bool,
    #[serde(default)]
    pub restart_explorer: bool,
}

impl SystemEntryPreferences {
    /// Whether one capability is opted in.
    #[must_use]
    pub const fn is_enabled(&self, capability: SystemEntryCapability) -> bool {
        match capability {
            SystemEntryCapability::TaskManagerReplacement => self.task_manager_replacement,
            SystemEntryCapability::GlobalShowHideHotkey => self.global_show_hide_hotkey,
            SystemEntryCapability::RunNewTask => self.run_new_task,
            SystemEntryCapability::RestartExplorer => self.restart_explorer,
        }
    }

    /// Set one capability switch; default is off.
    pub fn set_enabled(&mut self, capability: SystemEntryCapability, enabled: bool) {
        match capability {
            SystemEntryCapability::TaskManagerReplacement => {
                self.task_manager_replacement = enabled;
            }
            SystemEntryCapability::GlobalShowHideHotkey => {
                self.global_show_hide_hotkey = enabled;
            }
            SystemEntryCapability::RunNewTask => self.run_new_task = enabled,
            SystemEntryCapability::RestartExplorer => self.restart_explorer = enabled,
        }
    }

    /// Builder form of [`Self::set_enabled`].
    #[must_use]
    pub fn with_enabled(mut self, capability: SystemEntryCapability, enabled: bool) -> Self {
        self.set_enabled(capability, enabled);
        self
    }
}

/// Explicit per-capability consent record. Default construction is not
/// granted; `granted` and `risk_acknowledged` must both be true.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemEntryConsent {
    pub capability: SystemEntryCapability,
    pub granted: bool,
    pub granted_by: String,
    pub granted_at_ms: u64,
    pub risk_acknowledged: bool,
}

impl SystemEntryConsent {
    /// Build an explicit granted consent with risk acknowledgement.
    #[must_use]
    pub fn granted(
        capability: SystemEntryCapability,
        granted_by: impl Into<String>,
        granted_at_ms: u64,
    ) -> Self {
        Self {
            capability,
            granted: true,
            granted_by: granted_by.into(),
            granted_at_ms,
            risk_acknowledged: true,
        }
    }
}

/// Exact identity field rejected by fail-closed validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemEntryIdentityField {
    KeyPath,
    ValueName,
    Handler,
    OriginalHandler,
    RegistryValue,
    BackupReference,
    ExplorerImage,
    HotkeyOwner,
}

/// Reason an identity field was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemEntryIdentityIssue {
    Empty,
    WhitespacePadding,
    ControlCharacter,
    Wildcard,
    ShellMetacharacter,
    TooLong,
}

/// Closed typed action used to bind confirmation tokens and audit records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum SystemEntryAction {
    ReplaceTaskManager {
        location: TaskManagerEntryLocation,
        replacement_handler: String,
    },
    RestoreTaskManager {
        location: TaskManagerEntryLocation,
        prior_value: RegistryValueState,
    },
    OpenOriginalTaskManager {
        location: TaskManagerEntryLocation,
        original_handler: String,
    },
    RegisterShowHideHotkey {
        chord: HotkeyChord,
    },
    UnregisterShowHideHotkey {
        chord: HotkeyChord,
    },
    RunNewTask {
        executable: String,
        args: Vec<String>,
        working_directory: String,
        identity: RunTaskIdentity,
    },
    RestartExplorer {
        target: ExplorerRestartTarget,
    },
}

impl SystemEntryAction {
    /// Coarse action kind.
    #[must_use]
    pub const fn kind(&self) -> SystemEntryActionKind {
        match self {
            Self::ReplaceTaskManager { .. } => SystemEntryActionKind::ReplaceTaskManager,
            Self::RestoreTaskManager { .. } => SystemEntryActionKind::RestoreTaskManager,
            Self::OpenOriginalTaskManager { .. } => SystemEntryActionKind::OpenOriginalTaskManager,
            Self::RegisterShowHideHotkey { .. } => SystemEntryActionKind::RegisterShowHideHotkey,
            Self::UnregisterShowHideHotkey { .. } => {
                SystemEntryActionKind::UnregisterShowHideHotkey
            }
            Self::RunNewTask { .. } => SystemEntryActionKind::RunNewTask,
            Self::RestartExplorer { .. } => SystemEntryActionKind::RestartExplorer,
        }
    }

    /// Capability governing this action.
    #[must_use]
    pub const fn capability(&self) -> SystemEntryCapability {
        self.kind().capability()
    }
}

/// Plan execution state. Core plans never execute, so the only value is
/// `PlannedNotExecuted`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemEntryExecutionState {
    #[default]
    PlannedNotExecuted,
}

impl SystemEntryExecutionState {
    /// Whether a plan claims execution. Always `false`.
    #[must_use]
    pub const fn is_executed(self) -> bool {
        false
    }
}
