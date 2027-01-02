//! Registry value vocabulary shared by the core entry plan and fixture seam.

use serde::{Deserialize, Serialize};

/// Maximum bounded characters of one registry key path.
pub const MAX_TASK_MANAGER_KEY_CHARS: usize = 1024;
/// Maximum bounded characters of one registry value name.
pub const MAX_TASK_MANAGER_VALUE_NAME_CHARS: usize = 256;
/// Maximum bounded characters of one registry value data string.
pub const MAX_TASK_MANAGER_VALUE_DATA_CHARS: usize = 4096;

/// Windows registry hive used by the Task Manager entry location.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistryHive {
    CurrentUser,
    LocalMachine,
}

impl RegistryHive {
    /// Stable machine token.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::CurrentUser => "hkcu",
            Self::LocalMachine => "hklm",
        }
    }

    /// Canonical Windows fixture prefix.
    #[must_use]
    pub const fn windows_prefix(self) -> &'static str {
        match self {
            Self::CurrentUser => "HKCU",
            Self::LocalMachine => "HKLM",
        }
    }
}

/// Observed or expected state of one registry value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "value_state", rename_all = "snake_case")]
pub enum RegistryValueState {
    Absent,
    Present { data: String },
}

impl RegistryValueState {
    /// Build a present value state.
    #[must_use]
    pub fn present(data: impl Into<String>) -> Self {
        Self::Present { data: data.into() }
    }

    /// Present data text, if any.
    #[must_use]
    pub fn present_data(&self) -> Option<&str> {
        match self {
            Self::Absent => None,
            Self::Present { data } => Some(data),
        }
    }

    /// Whether the value is explicitly absent.
    #[must_use]
    pub const fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }
}

/// Exact registry key/value identity of the Task Manager entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TaskManagerEntryLocation {
    pub hive: RegistryHive,
    pub key_path: String,
    pub value_name: String,
}

impl TaskManagerEntryLocation {
    /// Build an exact registry location.
    #[must_use]
    pub fn new(
        hive: RegistryHive,
        key_path: impl Into<String>,
        value_name: impl Into<String>,
    ) -> Self {
        Self {
            hive,
            key_path: key_path.into(),
            value_name: value_name.into(),
        }
    }

    /// Stable identity token used by audit summaries.
    #[must_use]
    pub fn stable_token(&self) -> String {
        format!(
            "{}:{}:{}",
            self.hive.stable_token(),
            self.key_path,
            self.value_name
        )
    }
}

/// Observed registry value at one exact location, supplied by an adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskManagerEntryObservation {
    pub location: TaskManagerEntryLocation,
    pub value: RegistryValueState,
}

/// Adapter receipt for a replacement/restore attempt. A receipt without an
/// observed post-state can never claim success.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskManagerEntryReceipt {
    #[serde(default)]
    pub observed: Option<TaskManagerEntryObservation>,
    #[serde(default)]
    pub failure: Option<super::error::SystemEntryFailure>,
}
