//! Explicit typed confirmation model bound to the exact action, target
//! identity, and snapshot revision, with a separate second step for
//! irreversible deletion.

use serde::{Deserialize, Serialize};

use crate::core::services::ServiceScope;
use crate::core::startup::{StartupScope, StartupSource};

use super::model::{
    DangerousAction, ScheduledTaskTarget, ServiceRecoveryPolicy, ServiceTarget, StartupItemTarget,
};
use super::validation::DangerousActionError;

/// Typed confirmation token derived deterministically from the exact action
/// (including target identity) and the snapshot revision it was shown for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DangerousConfirmationToken(String);

impl DangerousConfirmationToken {
    /// Token for the first explicit confirmation step.
    #[must_use]
    pub fn for_action(action: &DangerousAction, snapshot_revision: u64) -> Self {
        Self(format!(
            "danger-confirm:{}",
            canonical_action(action, snapshot_revision)
        ))
    }

    /// Token for the mandatory second confirmation of irreversible deletion.
    #[must_use]
    pub fn for_second_step(action: &DangerousAction, snapshot_revision: u64) -> Self {
        Self(format!(
            "danger-delete-confirm:{}",
            canonical_action(action, snapshot_revision)
        ))
    }

    /// Token for an explicitly confirmed rollback of this exact action.
    #[must_use]
    pub fn for_rollback(action: &DangerousAction, snapshot_revision: u64) -> Self {
        Self(format!(
            "danger-rollback-confirm:{}",
            canonical_action(action, snapshot_revision)
        ))
    }

    /// Raw token text for transport/audit binding checks.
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

fn push_u64(output: &mut String, label: &str, value: u64) {
    push_field(output, label);
    output.push_str(&value.to_string());
    output.push('|');
}

fn service_scope_token(scope: ServiceScope) -> &'static str {
    match scope {
        ServiceScope::System => "system",
        ServiceScope::User => "user",
    }
}

fn startup_scope_token(scope: StartupScope) -> &'static str {
    match scope {
        StartupScope::User => "user",
        StartupScope::System => "system",
        StartupScope::Session => "session",
        StartupScope::Unknown => "unknown",
    }
}

fn startup_source_token(source: StartupSource) -> &'static str {
    match source {
        StartupSource::DesktopEntry => "desktop_entry",
        StartupSource::UserService => "user_service",
        StartupSource::SystemService => "system_service",
        StartupSource::RunLevel => "run_level",
        StartupSource::RegistryEntry => "registry_entry",
        StartupSource::ScheduledTask => "scheduled_task",
        StartupSource::LoginItem => "login_item",
        StartupSource::StartupFolder => "startup_folder",
        StartupSource::Other => "other",
    }
}

fn push_service_target(output: &mut String, target: &ServiceTarget) {
    push_field(output, target.provider.stable_token());
    push_field(output, service_scope_token(target.scope));
    push_field(output, target.id.as_str());
    push_field(output, &target.name);
}

fn push_startup_target(output: &mut String, target: &StartupItemTarget) {
    push_field(output, target.id.as_str());
    push_field(output, target.path.as_str());
    push_field(output, &target.user);
    push_field(output, startup_source_token(target.source));
    push_field(output, startup_scope_token(target.scope));
}

fn push_scheduled_target(output: &mut String, target: &ScheduledTaskTarget) {
    push_field(output, &target.task_id);
    push_field(output, &target.path);
    push_field(output, target.scope.stable_token());
}

fn push_recovery_policy(output: &mut String, policy: &ServiceRecoveryPolicy) {
    push_field(output, policy.restart_policy.stable_token());
    push_field(output, &policy.action_ladder.len().to_string());
    for action in &policy.action_ladder {
        push_field(output, action.stable_token());
    }
    push_u64(
        output,
        "reset_window",
        u64::from(policy.reset_failure_window_secs),
    );
}

fn canonical_action(action: &DangerousAction, snapshot_revision: u64) -> String {
    let mut token = String::new();
    push_field(&mut token, action.kind().stable_token());
    push_u64(&mut token, "revision", snapshot_revision);
    match action {
        DangerousAction::ServiceRestart { target } => push_service_target(&mut token, target),
        DangerousAction::ServiceSetStartupType {
            target,
            startup_type,
        } => {
            push_service_target(&mut token, target);
            push_field(&mut token, startup_type.stable_token());
        }
        DangerousAction::ServiceSetRecoveryPolicy { target, policy } => {
            push_service_target(&mut token, target);
            push_recovery_policy(&mut token, policy);
        }
        DangerousAction::ServiceDelete { target } => push_service_target(&mut token, target),
        DangerousAction::StartupItemDelete { target } => {
            push_startup_target(&mut token, target);
        }
        DangerousAction::StartupItemMarkInvalidated { target, marker } => {
            push_startup_target(&mut token, target);
            push_field(&mut token, marker.stable_token());
        }
        DangerousAction::ScheduledTaskDisable { target }
        | DangerousAction::ScheduledTaskDelete { target } => {
            push_scheduled_target(&mut token, target);
        }
    }
    token
}

/// Explicit confirmation state bound to one action, target, and snapshot
/// revision. Default is not confirmed and fails closed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousConfirmation {
    /// First explicit confirmation step.
    #[serde(default)]
    pub confirmed: bool,
    /// Second explicit confirmation step, required for irreversible delete.
    #[serde(default)]
    pub second_confirmed: bool,
    /// Typed token bound to exact action+target+snapshot revision.
    #[serde(default)]
    pub token: DangerousConfirmationToken,
    /// Second-step token bound to the same exact action+target+revision.
    #[serde(default)]
    pub second_token: Option<DangerousConfirmationToken>,
    /// Snapshot revision the operator confirmed against.
    #[serde(default)]
    pub snapshot_revision: u64,
    /// Explicit acknowledgement of a warning that no reliable backup exists.
    /// Consulted only when an irreversible deletion cannot capture a complete
    /// prior descriptor; never substitutes for typed confirmation.
    #[serde(default)]
    pub acknowledged_no_backup: bool,
}

impl DangerousConfirmation {
    /// Build the first explicit confirmation step for an action/revision.
    #[must_use]
    pub fn confirmed_first_step(action: &DangerousAction, snapshot_revision: u64) -> Self {
        Self {
            confirmed: true,
            second_confirmed: false,
            token: DangerousConfirmationToken::for_action(action, snapshot_revision),
            second_token: None,
            snapshot_revision,
            acknowledged_no_backup: false,
        }
    }

    /// Add the mandatory second explicit confirmation step.
    #[must_use]
    pub fn with_second_step(mut self, action: &DangerousAction, snapshot_revision: u64) -> Self {
        self.second_confirmed = true;
        self.second_token = Some(DangerousConfirmationToken::for_second_step(
            action,
            snapshot_revision,
        ));
        self
    }

    /// Acknowledge an explicit no-reliable-backup warning for a deletion.
    #[must_use]
    pub const fn with_no_backup_acknowledgement(mut self) -> Self {
        self.acknowledged_no_backup = true;
        self
    }
}

/// Validate the confirmation gate and return the bound confirmation.
pub(crate) fn validate_confirmation(
    action: &DangerousAction,
    snapshot_revision: u64,
    confirmation: Option<&DangerousConfirmation>,
) -> Result<DangerousConfirmation, DangerousActionError> {
    let Some(confirmation) = confirmation else {
        return Err(DangerousActionError::ConfirmationRequired);
    };
    if !confirmation.confirmed {
        return Err(DangerousActionError::ConfirmationRequired);
    }
    if confirmation.snapshot_revision != snapshot_revision {
        return Err(DangerousActionError::SnapshotRevisionMismatch {
            snapshot: snapshot_revision,
            confirmed: confirmation.snapshot_revision,
        });
    }
    if confirmation.token != DangerousConfirmationToken::for_action(action, snapshot_revision) {
        return Err(DangerousActionError::ConfirmationTokenMismatch);
    }
    if action.kind().is_irreversible() {
        if !confirmation.second_confirmed {
            return Err(DangerousActionError::SecondConfirmationRequired);
        }
        let expected_second =
            DangerousConfirmationToken::for_second_step(action, snapshot_revision);
        match &confirmation.second_token {
            Some(token) if *token == expected_second => {}
            Some(_) => return Err(DangerousActionError::SecondConfirmationTokenMismatch),
            None => return Err(DangerousActionError::SecondConfirmationRequired),
        }
    }
    Ok(confirmation.clone())
}
