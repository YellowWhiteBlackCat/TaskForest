//! Typed confirmation token bound to the exact action, identity, and
//! snapshot revision (ADR-069).

use serde::{Deserialize, Serialize};

use super::model::SystemEntryAction;
use super::registry::RegistryValueState;

/// Typed confirmation token derived deterministically from the exact action
/// (including identity fields) and the snapshot revision it was shown for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SystemEntryConfirmationToken(String);

impl SystemEntryConfirmationToken {
    /// Token bound to one exact action and snapshot revision.
    #[must_use]
    pub fn for_action(action: &SystemEntryAction, snapshot_revision: u64) -> Self {
        Self(format!(
            "system-entry-confirm:{}",
            canonical_action(action, snapshot_revision)
        ))
    }

    /// Raw token text for transport and audit binding checks.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Explicit confirmation bound to one action, identity, and snapshot revision.
/// Default is not confirmed and fails closed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemEntryConfirmation {
    #[serde(default)]
    pub confirmed: bool,
    #[serde(default)]
    pub token: SystemEntryConfirmationToken,
    #[serde(default)]
    pub snapshot_revision: u64,
}

impl SystemEntryConfirmation {
    /// Build an explicitly confirmed token for one action/revision.
    #[must_use]
    pub fn confirmed_for(action: &SystemEntryAction, snapshot_revision: u64) -> Self {
        Self {
            confirmed: true,
            token: SystemEntryConfirmationToken::for_action(action, snapshot_revision),
            snapshot_revision,
        }
    }
}

fn push_field(output: &mut String, value: &str) {
    output.push_str(&value.len().to_string());
    output.push(':');
    output.push_str(value);
    output.push('|');
}

fn push_location(output: &mut String, location: &super::registry::TaskManagerEntryLocation) {
    push_field(output, location.hive.stable_token());
    push_field(output, &location.key_path);
    push_field(output, &location.value_name);
}

fn push_registry_value(output: &mut String, value: &RegistryValueState) {
    match value {
        RegistryValueState::Absent => push_field(output, "absent"),
        RegistryValueState::Present { data } => {
            push_field(output, "present");
            push_field(output, data);
        }
    }
}

fn push_chord(output: &mut String, chord: &super::hotkey::HotkeyChord) {
    push_field(output, &chord.stable_token());
}

fn canonical_action(action: &SystemEntryAction, snapshot_revision: u64) -> String {
    let mut token = String::new();
    push_field(&mut token, action.kind().stable_token());
    push_field(&mut token, &snapshot_revision.to_string());
    match action {
        SystemEntryAction::ReplaceTaskManager {
            location,
            replacement_handler,
        } => {
            push_location(&mut token, location);
            push_field(&mut token, replacement_handler);
        }
        SystemEntryAction::RestoreTaskManager {
            location,
            prior_value,
        } => {
            push_location(&mut token, location);
            push_registry_value(&mut token, prior_value);
        }
        SystemEntryAction::OpenOriginalTaskManager {
            location,
            original_handler,
        } => {
            push_location(&mut token, location);
            push_field(&mut token, original_handler);
        }
        SystemEntryAction::RegisterShowHideHotkey { chord }
        | SystemEntryAction::UnregisterShowHideHotkey { chord } => push_chord(&mut token, chord),
        SystemEntryAction::RunNewTask {
            executable,
            args,
            working_directory,
            identity,
        } => {
            push_field(&mut token, executable);
            push_field(&mut token, &args.len().to_string());
            for arg in args {
                push_field(&mut token, arg);
            }
            push_field(&mut token, working_directory);
            push_field(&mut token, identity.stable_token());
        }
        SystemEntryAction::RestartExplorer { target } => {
            push_field(&mut token, &target.process.pid().to_string());
            push_field(&mut token, &target.process.start_token().to_string());
            push_field(&mut token, &target.image_name);
        }
    }
    token
}

/// Validate explicit confirmation against the exact action and snapshot
/// revision. Missing, unconfirmed, stale-revision, or mismatched tokens fail
/// closed.
pub fn validate_system_entry_confirmation(
    action: &SystemEntryAction,
    snapshot_revision: u64,
    confirmation: Option<&SystemEntryConfirmation>,
) -> Result<SystemEntryConfirmation, super::error::SystemEntryError> {
    use super::error::SystemEntryError;
    let Some(confirmation) = confirmation else {
        return Err(SystemEntryError::ConfirmationRequired);
    };
    if !confirmation.confirmed {
        return Err(SystemEntryError::ConfirmationRequired);
    }
    if confirmation.snapshot_revision != snapshot_revision {
        return Err(SystemEntryError::SnapshotRevisionMismatch {
            snapshot: snapshot_revision,
            confirmed: confirmation.snapshot_revision,
        });
    }
    if confirmation.token != SystemEntryConfirmationToken::for_action(action, snapshot_revision) {
        return Err(SystemEntryError::ConfirmationTokenMismatch);
    }
    Ok(confirmation.clone())
}
