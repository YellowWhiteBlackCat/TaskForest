//! Closed typed plan steps. There is no shell or command-string variant.

use serde::{Deserialize, Serialize};

use crate::core::process::ProcessLiveKey;

use super::explorer::ExplorerRestartTarget;
use super::hotkey::HotkeyChord;
use super::registry::{RegistryValueState, TaskManagerEntryLocation};
use super::run_task::RunTaskIdentity;

/// Closed typed operation executed by a platform adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum SystemEntryOperation {
    VerifyRegistryValue {
        location: TaskManagerEntryLocation,
        expected: RegistryValueState,
    },
    BackupRegistryValue {
        location: TaskManagerEntryLocation,
        prior_value: RegistryValueState,
    },
    WriteRegistryValue {
        location: TaskManagerEntryLocation,
        value: RegistryValueState,
    },
    RestoreRegistryValue {
        location: TaskManagerEntryLocation,
        value: RegistryValueState,
    },
    LaunchOriginalTaskManager {
        location: TaskManagerEntryLocation,
        handler: String,
    },
    VerifyHotkeyAvailable {
        chord: HotkeyChord,
    },
    RegisterHotkey {
        chord: HotkeyChord,
    },
    UnregisterHotkey {
        chord: HotkeyChord,
    },
    VerifyHotkeyReleased {
        chord: HotkeyChord,
    },
    LaunchProcess {
        executable: String,
        args: Vec<String>,
        working_directory: String,
        identity: RunTaskIdentity,
    },
    VerifyProcessIdentity {
        process: ProcessLiveKey,
    },
    RestartExplorer {
        target: ExplorerRestartTarget,
    },
}

/// One ordered plan step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemEntryStep {
    pub index: u32,
    pub operation: SystemEntryOperation,
}

/// Build an indexed step list from ordered operations.
#[must_use]
pub fn indexed_steps(operations: Vec<SystemEntryOperation>) -> Vec<SystemEntryStep> {
    operations
        .into_iter()
        .enumerate()
        .map(|(index, operation)| SystemEntryStep {
            index: index as u32,
            operation,
        })
        .collect()
}
