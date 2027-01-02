//! Fail-closed common validation, opt-in/consent gates, and permission
//! mapping for system-entry plans.

use crate::core::dangerous_actions::{
    ActionPlatformSupport, DangerousActionAudit, PermissionState, PrivilegeRequirement,
};

use super::confirmation::{SystemEntryConfirmation, validate_system_entry_confirmation};
use super::error::{
    ConsentIssue, ExecutableIssue, PathIssue, SystemEntryError, SystemEntryPermissionGate,
};
use super::model::{
    MAX_SYSTEM_ENTRY_CONSENT_ACTOR_CHARS, MAX_SYSTEM_ENTRY_HANDLER_CHARS, SystemEntryAction,
    SystemEntryCapability, SystemEntryConsent, SystemEntryIdentityField, SystemEntryIdentityIssue,
    SystemEntryPlatform, SystemEntryPreferences, system_entry_platform_support,
};
use super::registry::{
    MAX_TASK_MANAGER_KEY_CHARS, MAX_TASK_MANAGER_VALUE_DATA_CHARS,
    MAX_TASK_MANAGER_VALUE_NAME_CHARS, RegistryHive, RegistryValueState, TaskManagerEntryLocation,
};
use super::run_task::is_absolute_path_for_platform;

/// Evaluate the typed permission gate for one system-entry action.
///
/// Platform support is checked first, then explicit denial, then elevation
/// requirement. Missing elevation yields `PrivilegeRequired`; it never
/// silently elevates.
#[must_use]
pub fn evaluate_system_entry_permission(
    platform: SystemEntryPlatform,
    kind: super::model::SystemEntryActionKind,
    requirement: PrivilegeRequirement,
    permission: PermissionState,
) -> SystemEntryPermissionGate {
    if system_entry_platform_support(platform, kind) != ActionPlatformSupport::Supported {
        return SystemEntryPermissionGate::Unsupported { platform, kind };
    }
    if permission == PermissionState::Denied {
        return SystemEntryPermissionGate::PermissionDenied { platform, kind };
    }
    if requirement == PrivilegeRequirement::Elevated && permission != PermissionState::Granted {
        return SystemEntryPermissionGate::PrivilegeRequired { platform, kind };
    }
    SystemEntryPermissionGate::Allowed { requirement }
}

pub(crate) fn validate_platform_support(
    platform: SystemEntryPlatform,
    kind: super::model::SystemEntryActionKind,
) -> Result<(), SystemEntryError> {
    if system_entry_platform_support(platform, kind) != ActionPlatformSupport::Supported {
        return Err(SystemEntryError::PlatformUnsupported { platform, kind });
    }
    Ok(())
}

fn validate_consent_actor(actor: &str) -> Result<(), SystemEntryError> {
    let issue = if actor.is_empty() {
        ConsentIssue::EmptyGrantedBy
    } else if actor.trim() != actor {
        ConsentIssue::WhitespacePadding
    } else if actor.chars().any(char::is_control) {
        ConsentIssue::ControlCharacter
    } else if actor.chars().count() > MAX_SYSTEM_ENTRY_CONSENT_ACTOR_CHARS {
        ConsentIssue::TooLong
    } else {
        return Ok(());
    };
    Err(SystemEntryError::InvalidConsent { issue })
}

/// Require an opt-in capability to be enabled and backed by explicit,
/// acknowledged consent for the same capability.
pub(crate) fn validate_capability_opt_in(
    preferences: &SystemEntryPreferences,
    consent: Option<&SystemEntryConsent>,
    capability: SystemEntryCapability,
) -> Result<(), SystemEntryError> {
    if !preferences.is_enabled(capability) {
        return Err(SystemEntryError::CapabilityDisabled { capability });
    }
    let Some(consent) = consent else {
        return Err(SystemEntryError::ConsentRequired { capability });
    };
    if !consent.granted {
        return Err(SystemEntryError::ConsentRequired { capability });
    }
    if consent.capability != capability {
        return Err(SystemEntryError::ConsentCapabilityMismatch {
            expected: capability,
            actual: consent.capability,
        });
    }
    if !consent.risk_acknowledged {
        return Err(SystemEntryError::ConsentRiskNotAcknowledged { capability });
    }
    validate_consent_actor(&consent.granted_by)?;
    Ok(())
}

pub(crate) fn validate_permission_gate(
    platform: SystemEntryPlatform,
    kind: super::model::SystemEntryActionKind,
    requirement: PrivilegeRequirement,
    permission: PermissionState,
) -> Result<SystemEntryPermissionGate, SystemEntryError> {
    match evaluate_system_entry_permission(platform, kind, requirement, permission) {
        gate @ SystemEntryPermissionGate::Allowed { .. } => Ok(gate),
        SystemEntryPermissionGate::PrivilegeRequired { platform, kind } => {
            Err(SystemEntryError::PrivilegeRequired { platform, kind })
        }
        SystemEntryPermissionGate::PermissionDenied { platform, kind } => {
            Err(SystemEntryError::PermissionDenied { platform, kind })
        }
        SystemEntryPermissionGate::Unsupported { platform, kind } => {
            Err(SystemEntryError::PlatformUnsupported { platform, kind })
        }
    }
}

pub(crate) fn validate_audit(audit: &DangerousActionAudit) -> Result<(), SystemEntryError> {
    audit.validate().map_err(|_| SystemEntryError::InvalidAudit)
}

pub(crate) fn validate_confirmation(
    action: &SystemEntryAction,
    snapshot_revision: u64,
    confirmation: Option<&SystemEntryConfirmation>,
) -> Result<SystemEntryConfirmation, SystemEntryError> {
    validate_system_entry_confirmation(action, snapshot_revision, confirmation)
}

fn check_identity_text(
    value: &str,
    max_chars: usize,
    field: SystemEntryIdentityField,
    forbid_shell_meta: bool,
) -> Result<(), SystemEntryError> {
    let issue = if value.is_empty() {
        SystemEntryIdentityIssue::Empty
    } else if value.trim() != value {
        SystemEntryIdentityIssue::WhitespacePadding
    } else if value.chars().any(char::is_control) {
        SystemEntryIdentityIssue::ControlCharacter
    } else if value.contains('*') || value.contains('?') {
        SystemEntryIdentityIssue::Wildcard
    } else if forbid_shell_meta
        && value
            .chars()
            .any(|ch| matches!(ch, '|' | '&' | ';' | '<' | '>'))
    {
        SystemEntryIdentityIssue::ShellMetacharacter
    } else if value.chars().count() > max_chars {
        SystemEntryIdentityIssue::TooLong
    } else {
        return Ok(());
    };
    Err(SystemEntryError::InvalidIdentity { field, issue })
}

/// Validate the exact registry key/value location of the Task Manager entry.
pub fn validate_task_manager_entry_location(
    location: &TaskManagerEntryLocation,
) -> Result<(), SystemEntryError> {
    check_identity_text(
        &location.key_path,
        MAX_TASK_MANAGER_KEY_CHARS,
        SystemEntryIdentityField::KeyPath,
        true,
    )?;
    check_identity_text(
        &location.value_name,
        MAX_TASK_MANAGER_VALUE_NAME_CHARS,
        SystemEntryIdentityField::ValueName,
        true,
    )
}

pub(crate) fn validate_registry_value_data(data: &str) -> Result<(), SystemEntryError> {
    let issue = if data.chars().any(char::is_control) {
        SystemEntryIdentityIssue::ControlCharacter
    } else if data.chars().count() > MAX_TASK_MANAGER_VALUE_DATA_CHARS {
        SystemEntryIdentityIssue::TooLong
    } else {
        return Ok(());
    };
    Err(SystemEntryError::InvalidIdentity {
        field: SystemEntryIdentityField::RegistryValue,
        issue,
    })
}

pub(crate) fn validate_registry_value_state(
    value: &RegistryValueState,
) -> Result<(), SystemEntryError> {
    if let RegistryValueState::Present { data } = value {
        validate_registry_value_data(data)?;
    }
    Ok(())
}

/// Validate a Task Manager handler command text. The original handler may be
/// an environment-expanded system path; shell metacharacters are still
/// rejected.
pub(crate) fn validate_original_handler_text(handler: &str) -> Result<(), SystemEntryError> {
    check_identity_text(
        handler,
        MAX_SYSTEM_ENTRY_HANDLER_CHARS,
        SystemEntryIdentityField::OriginalHandler,
        true,
    )
}

/// Validate an exact executable path under the executable resolution policy:
/// absolute, bounded, control-free, without shell metacharacters or
/// interpreter/script launch.
pub(crate) fn validate_executable_path(
    executable: &str,
    platform: SystemEntryPlatform,
) -> Result<(), SystemEntryError> {
    let issue = if executable.is_empty() {
        ExecutableIssue::Empty
    } else if executable.trim() != executable {
        ExecutableIssue::WhitespacePadding
    } else if executable.chars().any(char::is_control) {
        ExecutableIssue::ControlCharacter
    } else if executable.contains('*') || executable.contains('?') {
        ExecutableIssue::Wildcard
    } else if executable
        .chars()
        .any(|ch| matches!(ch, '|' | '&' | ';' | '<' | '>'))
    {
        ExecutableIssue::ShellMetacharacter
    } else if executable.chars().count() > super::run_task::MAX_RUN_TASK_EXECUTABLE_CHARS {
        ExecutableIssue::TooLong
    } else if is_forbidden_shell_interpreter(executable) {
        ExecutableIssue::ForbiddenShellInterpreter
    } else if has_forbidden_script_extension(executable) {
        ExecutableIssue::ForbiddenScriptExtension
    } else if !is_absolute_path_for_platform(executable, platform) {
        ExecutableIssue::NotAbsolute
    } else {
        return Ok(());
    };
    Err(SystemEntryError::InvalidExecutable { issue })
}

fn executable_basename(executable: &str) -> &str {
    executable.rsplit(['/', '\\']).next().unwrap_or(executable)
}

fn is_forbidden_shell_interpreter(executable: &str) -> bool {
    let name = executable_basename(executable).to_ascii_lowercase();
    matches!(
        name.as_str(),
        "cmd"
            | "cmd.exe"
            | "powershell"
            | "powershell.exe"
            | "powershell_ise.exe"
            | "pwsh"
            | "pwsh.exe"
            | "sh"
            | "sh.exe"
            | "bash"
            | "bash.exe"
            | "dash"
            | "zsh"
            | "fish"
            | "cscript"
            | "cscript.exe"
            | "wscript"
            | "wscript.exe"
            | "wsl"
            | "wsl.exe"
            | "mshta"
            | "mshta.exe"
            | "wt"
            | "wt.exe"
    )
}

fn has_forbidden_script_extension(executable: &str) -> bool {
    let name = executable_basename(executable).to_ascii_lowercase();
    [
        ".bat", ".cmd", ".ps1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh", ".sh",
    ]
    .iter()
    .any(|extension| name.ends_with(extension))
}

/// Validate an explicit working directory path.
pub(crate) fn validate_working_directory(
    working_directory: &str,
    platform: SystemEntryPlatform,
) -> Result<(), SystemEntryError> {
    let issue = if working_directory.is_empty() {
        PathIssue::Empty
    } else if working_directory.trim() != working_directory {
        PathIssue::WhitespacePadding
    } else if working_directory.chars().any(char::is_control) {
        PathIssue::ControlCharacter
    } else if working_directory.contains('*') || working_directory.contains('?') {
        PathIssue::Wildcard
    } else if working_directory
        .chars()
        .any(|ch| matches!(ch, '|' | '&' | ';' | '<' | '>'))
    {
        PathIssue::ShellMetacharacter
    } else if working_directory.chars().count() > super::run_task::MAX_RUN_TASK_WORKING_DIR_CHARS {
        PathIssue::TooLong
    } else if !is_absolute_path_for_platform(working_directory, platform) {
        PathIssue::NotAbsolute
    } else {
        return Ok(());
    };
    Err(SystemEntryError::InvalidWorkingDirectory { issue })
}

/// Privilege requirement for a registry hive: HKCU is unprivileged, HKLM
/// requires explicit elevation.
#[must_use]
pub(crate) const fn hive_privilege_requirement(hive: RegistryHive) -> PrivilegeRequirement {
    match hive {
        RegistryHive::CurrentUser => PrivilegeRequirement::Unprivileged,
        RegistryHive::LocalMachine => PrivilegeRequirement::Elevated,
    }
}

/// Deterministic backup reference derived from the exact action+revision
/// confirmation token.
#[must_use]
pub(crate) fn deterministic_backup_reference(
    action: &SystemEntryAction,
    snapshot_revision: u64,
) -> String {
    let token =
        super::confirmation::SystemEntryConfirmationToken::for_action(action, snapshot_revision);
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in token.as_str().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("entry-bk-{hash:016x}")
}
