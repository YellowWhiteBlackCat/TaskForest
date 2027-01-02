//! Fail-closed validation for dangerous action identities, payloads, and
//! typed error vocabulary.

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::startup::StartupScope;

use super::audit::AuditField;
use super::model::{
    DangerousAction, DangerousActionKind, DangerousPlatform, MAX_DANGEROUS_IDENTITY_CHARS,
    MAX_DANGEROUS_LOCATOR_CHARS, MAX_RECOVERY_LADDER_STEPS, MAX_RECOVERY_RESET_WINDOW_SECS,
    ScheduledTaskTarget, ServiceProvider, ServiceRecoveryPolicy, ServiceTarget, StartupItemTarget,
};

/// Typed field of an exact target identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityField {
    ProviderId,
    Name,
    Locator,
    User,
    TaskId,
    Path,
    Scope,
}

/// Typed reason an identity field was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityIssue {
    Empty,
    WhitespacePadding,
    ControlCharacter,
    Wildcard,
    TooLong,
    Unknown,
}

/// Typed reason a recovery policy was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryPolicyIssue {
    TooManySteps { count: usize },
    InvalidResetWindow { secs: u32 },
}

/// Typed reason a required pre-action backup could not be captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupUnavailableReason {
    MissingPriorStartupType,
    MissingPriorRecoveryPolicy,
    IncompleteServiceDescriptor,
    MissingStartupDescriptor,
    MissingScheduledTaskDescriptor,
}

/// Typed fail-closed reason a dangerous action was rejected or not planned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum DangerousActionError {
    InvalidServiceIdentity {
        field: IdentityField,
        issue: IdentityIssue,
    },
    InvalidStartupItemIdentity {
        field: IdentityField,
        issue: IdentityIssue,
    },
    InvalidScheduledTaskIdentity {
        field: IdentityField,
        issue: IdentityIssue,
    },
    ProviderPlatformMismatch {
        provider: ServiceProvider,
        platform: DangerousPlatform,
    },
    InvalidRecoveryPolicy {
        issue: RecoveryPolicyIssue,
    },
    InvalidAuditField {
        field: AuditField,
    },
    TargetNotFound,
    AmbiguousTarget,
    AmbiguousDisplayName,
    GroupRowNotActionable,
    DisplayNameNotAuthority,
    SourceUnavailable {
        state: DiagnosticEvidenceState,
    },
    SnapshotRevisionMismatch {
        snapshot: u64,
        confirmed: u64,
    },
    ConfirmationRequired,
    SecondConfirmationRequired,
    ConfirmationTokenMismatch,
    SecondConfirmationTokenMismatch,
    BackupRequired {
        reason: BackupUnavailableReason,
    },
    PlatformUnsupported {
        platform: DangerousPlatform,
        kind: DangerousActionKind,
    },
    PrivilegeRequired {
        platform: DangerousPlatform,
        kind: DangerousActionKind,
    },
    PermissionDenied {
        platform: DangerousPlatform,
        kind: DangerousActionKind,
    },
}

fn check_identity_text(
    value: &str,
    max_chars: usize,
    field: IdentityField,
) -> Result<(), (IdentityField, IdentityIssue)> {
    if value.is_empty() {
        return Err((field, IdentityIssue::Empty));
    }
    if value.trim() != value {
        return Err((field, IdentityIssue::WhitespacePadding));
    }
    if value.chars().any(char::is_control) {
        return Err((field, IdentityIssue::ControlCharacter));
    }
    if value.contains('*') || value.contains('?') {
        return Err((field, IdentityIssue::Wildcard));
    }
    if value.chars().count() > max_chars {
        return Err((field, IdentityIssue::TooLong));
    }
    Ok(())
}

fn validate_service_target(target: &ServiceTarget) -> Result<(), DangerousActionError> {
    check_identity_text(
        target.id.as_str(),
        MAX_DANGEROUS_IDENTITY_CHARS,
        IdentityField::ProviderId,
    )
    .map_err(|(field, issue)| DangerousActionError::InvalidServiceIdentity { field, issue })?;
    check_identity_text(
        &target.name,
        MAX_DANGEROUS_IDENTITY_CHARS,
        IdentityField::Name,
    )
    .map_err(|(field, issue)| DangerousActionError::InvalidServiceIdentity { field, issue })
}

fn validate_startup_item_target(target: &StartupItemTarget) -> Result<(), DangerousActionError> {
    check_identity_text(
        target.id.as_str(),
        MAX_DANGEROUS_IDENTITY_CHARS,
        IdentityField::ProviderId,
    )
    .map_err(|(field, issue)| DangerousActionError::InvalidStartupItemIdentity { field, issue })?;
    check_identity_text(
        target.path.as_str(),
        MAX_DANGEROUS_LOCATOR_CHARS,
        IdentityField::Locator,
    )
    .map_err(|(field, issue)| DangerousActionError::InvalidStartupItemIdentity { field, issue })?;
    check_identity_text(
        &target.user,
        MAX_DANGEROUS_IDENTITY_CHARS,
        IdentityField::User,
    )
    .map_err(|(field, issue)| DangerousActionError::InvalidStartupItemIdentity { field, issue })?;
    if target.scope == StartupScope::Unknown {
        return Err(DangerousActionError::InvalidStartupItemIdentity {
            field: IdentityField::Scope,
            issue: IdentityIssue::Unknown,
        });
    }
    Ok(())
}

fn validate_scheduled_task_target(
    target: &ScheduledTaskTarget,
) -> Result<(), DangerousActionError> {
    check_identity_text(
        &target.task_id,
        MAX_DANGEROUS_IDENTITY_CHARS,
        IdentityField::TaskId,
    )
    .map_err(
        |(field, issue)| DangerousActionError::InvalidScheduledTaskIdentity { field, issue },
    )?;
    check_identity_text(
        &target.path,
        MAX_DANGEROUS_LOCATOR_CHARS,
        IdentityField::Path,
    )
    .map_err(|(field, issue)| DangerousActionError::InvalidScheduledTaskIdentity { field, issue })
}

/// Validate a typed recovery policy payload.
pub fn validate_recovery_policy(
    policy: &ServiceRecoveryPolicy,
) -> Result<(), DangerousActionError> {
    if policy.action_ladder.len() > MAX_RECOVERY_LADDER_STEPS {
        return Err(DangerousActionError::InvalidRecoveryPolicy {
            issue: RecoveryPolicyIssue::TooManySteps {
                count: policy.action_ladder.len(),
            },
        });
    }
    if policy.reset_failure_window_secs == 0
        || policy.reset_failure_window_secs > MAX_RECOVERY_RESET_WINDOW_SECS
    {
        return Err(DangerousActionError::InvalidRecoveryPolicy {
            issue: RecoveryPolicyIssue::InvalidResetWindow {
                secs: policy.reset_failure_window_secs,
            },
        });
    }
    Ok(())
}

/// Validate action identity, provider/platform consistency, and payload.
pub(crate) fn validate_action(
    action: &DangerousAction,
    platform: DangerousPlatform,
) -> Result<(), DangerousActionError> {
    match action {
        DangerousAction::ServiceRestart { target }
        | DangerousAction::ServiceSetStartupType { target, .. }
        | DangerousAction::ServiceSetRecoveryPolicy { target, .. }
        | DangerousAction::ServiceDelete { target } => {
            validate_service_target(target)?;
            if target.provider.platform() != platform {
                return Err(DangerousActionError::ProviderPlatformMismatch {
                    provider: target.provider,
                    platform,
                });
            }
            if let DangerousAction::ServiceSetRecoveryPolicy { policy, .. } = action {
                validate_recovery_policy(policy)?;
            }
            Ok(())
        }
        DangerousAction::StartupItemDelete { target }
        | DangerousAction::StartupItemMarkInvalidated { target, .. } => {
            validate_startup_item_target(target)
        }
        DangerousAction::ScheduledTaskDisable { target }
        | DangerousAction::ScheduledTaskDelete { target } => validate_scheduled_task_target(target),
    }
}
