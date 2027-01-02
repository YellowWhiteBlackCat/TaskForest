//! Pure enable/disable/delete plans for extended startup entries.
//!
//! Plans are closed typed data: there is no command, argv, script, or shell
//! API and nothing here performs an OS write. Confirmation tokens bind the
//! exact action, target identity, and snapshot revision, mirroring the
//! dangerous-action contract (ADR-070). Deletion additionally requires a
//! second confirmation step and an explicit backup/rollback reference, and
//! every plan is permanently reported as not executed.

use serde::{Deserialize, Serialize};

use crate::core::dangerous_actions::{
    ActionPlatformSupport, ConfirmationLevel, DangerousActionAudit, PermissionState,
    PrivilegeRequirement,
};
use crate::core::startup::StartupScope;

use super::model::{
    MAX_STARTUP_EXTENSION_BACKUP_REF_CHARS, MAX_STARTUP_EXTENSION_ID_CHARS,
    MAX_STARTUP_EXTENSION_LOCATOR_CHARS, StartupEnabledState, StartupExtensionActionKind,
    StartupExtensionIdentity, StartupExtensionKind, StartupExtensionPlatform,
    startup_extension_action_platform_support, startup_scope_token,
};

/// Exact identity field rejected by fail-closed validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupExtensionIdentityField {
    Source,
    Id,
    Scope,
    Locator,
}

/// Reason an identity field was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupExtensionIdentityIssue {
    Empty,
    WhitespacePadding,
    ControlCharacter,
    Wildcard,
    TooLong,
    Unknown,
}

/// Closed typed startup extension action: exact target identity plus action
/// kind. No command or shell string exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupExtensionAction {
    pub kind: StartupExtensionActionKind,
    pub identity: StartupExtensionIdentity,
}

/// Typed confirmation token derived deterministically from the exact action
/// (including target identity) and the snapshot revision it was shown for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StartupExtensionConfirmationToken(String);

impl StartupExtensionConfirmationToken {
    /// Token for the first explicit confirmation step.
    #[must_use]
    pub fn for_action(action: &StartupExtensionAction, snapshot_revision: u64) -> Self {
        Self(format!(
            "startup-ext-confirm:{}",
            canonical_action(action, snapshot_revision)
        ))
    }

    /// Token for the mandatory second confirmation of deletion.
    #[must_use]
    pub fn for_second_step(action: &StartupExtensionAction, snapshot_revision: u64) -> Self {
        Self(format!(
            "startup-ext-delete-confirm:{}",
            canonical_action(action, snapshot_revision)
        ))
    }

    /// Token for an explicitly confirmed rollback of this exact action.
    #[must_use]
    pub fn for_rollback(action: &StartupExtensionAction, snapshot_revision: u64) -> Self {
        Self(format!(
            "startup-ext-rollback-confirm:{}",
            canonical_action(action, snapshot_revision)
        ))
    }

    /// Raw token text for transport and audit binding checks.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn push_field(output: &mut String, value: &str) {
    output.push_str(&value.len().to_string());
    output.push(':');
    output.push_str(value);
    output.push('|');
}

fn canonical_action(action: &StartupExtensionAction, snapshot_revision: u64) -> String {
    let mut token = String::new();
    push_field(&mut token, action.kind.stable_token());
    push_field(&mut token, &snapshot_revision.to_string());
    push_field(&mut token, action.identity.kind.stable_token());
    push_field(&mut token, startup_scope_token(action.identity.scope));
    push_field(&mut token, action.identity.id.as_str());
    push_field(&mut token, action.identity.locator.as_str());
    token
}

/// Explicit confirmation state bound to one action, identity, and snapshot
/// revision. Default is not confirmed and fails closed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupExtensionConfirmation {
    #[serde(default)]
    pub confirmed: bool,
    #[serde(default)]
    pub second_confirmed: bool,
    #[serde(default)]
    pub token: StartupExtensionConfirmationToken,
    #[serde(default)]
    pub second_token: Option<StartupExtensionConfirmationToken>,
    #[serde(default)]
    pub snapshot_revision: u64,
}

impl StartupExtensionConfirmation {
    /// Build the first explicit confirmation step for an action/revision.
    #[must_use]
    pub fn confirmed_first_step(action: &StartupExtensionAction, snapshot_revision: u64) -> Self {
        Self {
            confirmed: true,
            second_confirmed: false,
            token: StartupExtensionConfirmationToken::for_action(action, snapshot_revision),
            second_token: None,
            snapshot_revision,
        }
    }

    /// Add the mandatory second explicit confirmation step for deletion.
    #[must_use]
    pub fn with_second_step(
        mut self,
        action: &StartupExtensionAction,
        snapshot_revision: u64,
    ) -> Self {
        self.second_confirmed = true;
        self.second_token = Some(StartupExtensionConfirmationToken::for_second_step(
            action,
            snapshot_revision,
        ));
        self
    }
}

/// Explicit prior-state backup/rollback reference required before deletion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupExtensionBackupReference {
    pub reference: String,
    pub prior_enabled: StartupEnabledState,
}

/// Typed rollback path for one planned action. No shell command exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rollback", rename_all = "snake_case")]
pub enum StartupExtensionRollback {
    InverseAction {
        inverse: StartupExtensionActionKind,
        requires_confirmation: bool,
    },
    RestoreFromBackup {
        reference: String,
        prior_enabled: StartupEnabledState,
        requires_confirmation: bool,
    },
}

/// Plan execution state. Planning never executes OS writes, so the only value
/// a plan can carry is `PlannedNotExecuted`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupExtensionExecutionState {
    #[default]
    PlannedNotExecuted,
}

impl StartupExtensionExecutionState {
    /// Whether the plan claims execution. Always `false`.
    #[must_use]
    pub const fn is_executed(self) -> bool {
        false
    }
}

/// Caller request for one startup extension action plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupExtensionActionRequest {
    pub action: StartupExtensionAction,
    pub platform: StartupExtensionPlatform,
    pub snapshot_revision: u64,
    #[serde(default)]
    pub permission: PermissionState,
    #[serde(default)]
    pub confirmation: Option<StartupExtensionConfirmation>,
    #[serde(default)]
    pub backup_reference: Option<StartupExtensionBackupReference>,
    pub audit: DangerousActionAudit,
}

/// Validated pure plan. Never executes and never claims execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupExtensionActionPlan {
    pub action: StartupExtensionAction,
    pub platform: StartupExtensionPlatform,
    pub snapshot_revision: u64,
    pub confirmation_level: ConfirmationLevel,
    pub confirmation: StartupExtensionConfirmation,
    pub audit: DangerousActionAudit,
    pub privilege_requirement: PrivilegeRequirement,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_reference: Option<StartupExtensionBackupReference>,
    pub rollback: StartupExtensionRollback,
    pub execution: StartupExtensionExecutionState,
}

impl StartupExtensionActionPlan {
    /// Whether this plan claims execution. Always `false`.
    #[must_use]
    pub const fn is_executed(&self) -> bool {
        self.execution.is_executed()
    }
}

/// Typed fail-closed reason an action plan was rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum StartupExtensionPlanError {
    InvalidIdentity {
        field: StartupExtensionIdentityField,
        issue: StartupExtensionIdentityIssue,
    },
    PlatformUnsupported {
        platform: StartupExtensionPlatform,
        kind: StartupExtensionKind,
        action: StartupExtensionActionKind,
    },
    PermissionDenied {
        platform: StartupExtensionPlatform,
        kind: StartupExtensionKind,
        action: StartupExtensionActionKind,
    },
    PrivilegeRequired {
        platform: StartupExtensionPlatform,
        kind: StartupExtensionKind,
        action: StartupExtensionActionKind,
    },
    ConfirmationRequired,
    SecondConfirmationRequired,
    SnapshotRevisionMismatch {
        snapshot: u64,
        confirmed: u64,
    },
    ConfirmationTokenMismatch,
    SecondConfirmationTokenMismatch,
    BackupReferenceRequired,
    InvalidBackupReference,
    InvalidAudit,
}

/// Scope-based elevation requirement for one exact identity.
#[must_use]
pub const fn startup_extension_privilege_requirement(
    identity: &StartupExtensionIdentity,
) -> PrivilegeRequirement {
    match identity.scope {
        StartupScope::System => PrivilegeRequirement::Elevated,
        StartupScope::User | StartupScope::Session => PrivilegeRequirement::Unprivileged,
        StartupScope::Unknown => PrivilegeRequirement::Elevated,
    }
}

fn check_identity_text(
    value: &str,
    max_chars: usize,
    field: StartupExtensionIdentityField,
) -> Result<(), StartupExtensionPlanError> {
    let issue = if value.is_empty() {
        StartupExtensionIdentityIssue::Empty
    } else if value.trim() != value {
        StartupExtensionIdentityIssue::WhitespacePadding
    } else if value.chars().any(char::is_control) {
        StartupExtensionIdentityIssue::ControlCharacter
    } else if value.contains('*') || value.contains('?') {
        StartupExtensionIdentityIssue::Wildcard
    } else if value.chars().count() > max_chars {
        StartupExtensionIdentityIssue::TooLong
    } else {
        return Ok(());
    };
    Err(StartupExtensionPlanError::InvalidIdentity { field, issue })
}

fn validate_identity(identity: &StartupExtensionIdentity) -> Result<(), StartupExtensionPlanError> {
    if identity.kind == StartupExtensionKind::Unknown {
        return Err(StartupExtensionPlanError::InvalidIdentity {
            field: StartupExtensionIdentityField::Source,
            issue: StartupExtensionIdentityIssue::Unknown,
        });
    }
    if identity.scope == StartupScope::Unknown {
        return Err(StartupExtensionPlanError::InvalidIdentity {
            field: StartupExtensionIdentityField::Scope,
            issue: StartupExtensionIdentityIssue::Unknown,
        });
    }
    check_identity_text(
        identity.id.as_str(),
        MAX_STARTUP_EXTENSION_ID_CHARS,
        StartupExtensionIdentityField::Id,
    )?;
    check_identity_text(
        identity.locator.as_str(),
        MAX_STARTUP_EXTENSION_LOCATOR_CHARS,
        StartupExtensionIdentityField::Locator,
    )?;
    Ok(())
}

fn validate_backup_reference(
    backup: &StartupExtensionBackupReference,
) -> Result<(), StartupExtensionPlanError> {
    let reference = &backup.reference;
    if reference.is_empty()
        || reference.trim() != reference
        || reference.chars().any(char::is_control)
        || reference.chars().count() > MAX_STARTUP_EXTENSION_BACKUP_REF_CHARS
    {
        return Err(StartupExtensionPlanError::InvalidBackupReference);
    }
    Ok(())
}

fn validate_confirmation(
    action: &StartupExtensionAction,
    snapshot_revision: u64,
    confirmation: Option<&StartupExtensionConfirmation>,
) -> Result<StartupExtensionConfirmation, StartupExtensionPlanError> {
    let Some(confirmation) = confirmation else {
        return Err(StartupExtensionPlanError::ConfirmationRequired);
    };
    if !confirmation.confirmed {
        return Err(StartupExtensionPlanError::ConfirmationRequired);
    }
    if confirmation.snapshot_revision != snapshot_revision {
        return Err(StartupExtensionPlanError::SnapshotRevisionMismatch {
            snapshot: snapshot_revision,
            confirmed: confirmation.snapshot_revision,
        });
    }
    if confirmation.token
        != StartupExtensionConfirmationToken::for_action(action, snapshot_revision)
    {
        return Err(StartupExtensionPlanError::ConfirmationTokenMismatch);
    }
    if action.kind.is_delete() {
        if !confirmation.second_confirmed {
            return Err(StartupExtensionPlanError::SecondConfirmationRequired);
        }
        let expected_second =
            StartupExtensionConfirmationToken::for_second_step(action, snapshot_revision);
        match &confirmation.second_token {
            Some(token) if *token == expected_second => {}
            Some(_) => return Err(StartupExtensionPlanError::SecondConfirmationTokenMismatch),
            None => return Err(StartupExtensionPlanError::SecondConfirmationRequired),
        }
    }
    Ok(confirmation.clone())
}

/// Validate and plan one typed startup extension action without executing
/// anything.
///
/// Fails closed on malformed identities, unsupported platform/kind/action
/// pairs, denied or missing privilege, invalid audit metadata, missing or
/// mismatched confirmation, and deletion without a second confirmation plus
/// backup/rollback reference.
pub fn plan_startup_extension_action(
    request: &StartupExtensionActionRequest,
) -> Result<StartupExtensionActionPlan, StartupExtensionPlanError> {
    validate_identity(&request.action.identity)?;
    let kind = request.action.identity.kind;
    let action_kind = request.action.kind;
    if startup_extension_action_platform_support(request.platform, kind, action_kind)
        != ActionPlatformSupport::Supported
    {
        return Err(StartupExtensionPlanError::PlatformUnsupported {
            platform: request.platform,
            kind,
            action: action_kind,
        });
    }
    let privilege_requirement = startup_extension_privilege_requirement(&request.action.identity);
    if request.permission == PermissionState::Denied {
        return Err(StartupExtensionPlanError::PermissionDenied {
            platform: request.platform,
            kind,
            action: action_kind,
        });
    }
    if privilege_requirement == PrivilegeRequirement::Elevated
        && request.permission != PermissionState::Granted
    {
        return Err(StartupExtensionPlanError::PrivilegeRequired {
            platform: request.platform,
            kind,
            action: action_kind,
        });
    }
    request
        .audit
        .validate()
        .map_err(|_| StartupExtensionPlanError::InvalidAudit)?;
    let confirmation = validate_confirmation(
        &request.action,
        request.snapshot_revision,
        request.confirmation.as_ref(),
    )?;

    let (confirmation_level, rollback, backup_reference) = match action_kind {
        StartupExtensionActionKind::Enable => (
            ConfirmationLevel::Single,
            StartupExtensionRollback::InverseAction {
                inverse: StartupExtensionActionKind::Disable,
                requires_confirmation: true,
            },
            None,
        ),
        StartupExtensionActionKind::Disable => (
            ConfirmationLevel::Single,
            StartupExtensionRollback::InverseAction {
                inverse: StartupExtensionActionKind::Enable,
                requires_confirmation: true,
            },
            None,
        ),
        StartupExtensionActionKind::Delete => {
            let Some(backup) = request.backup_reference.clone() else {
                return Err(StartupExtensionPlanError::BackupReferenceRequired);
            };
            validate_backup_reference(&backup)?;
            let rollback = StartupExtensionRollback::RestoreFromBackup {
                reference: backup.reference.clone(),
                prior_enabled: backup.prior_enabled,
                requires_confirmation: true,
            };
            (ConfirmationLevel::Double, rollback, Some(backup))
        }
    };

    Ok(StartupExtensionActionPlan {
        action: request.action.clone(),
        platform: request.platform,
        snapshot_revision: request.snapshot_revision,
        confirmation_level,
        confirmation,
        audit: request.audit.clone(),
        privilege_requirement,
        backup_reference,
        rollback,
        execution: StartupExtensionExecutionState::PlannedNotExecuted,
    })
}
