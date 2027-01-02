//! Reversible Task Manager entry replacement, restore, and temporary launch
//! plans with observed post-state verification (ADR-069).
//!
//! No registry write happens here. A replacement plan records the prior value
//! and original handler as a rollback record, exposes a temporary original
//! launch path, and requires an adapter-observed post-state receipt before
//! claiming `Replaced` or `Restored`.

use serde::{Deserialize, Serialize};

use crate::core::dangerous_actions::{DangerousActionAudit, PermissionState, PrivilegeRequirement};

use super::audit::{
    SystemEntryAuditEntry, SystemEntryAuditOutcome, SystemEntryAuditSpec, SystemEntryAuditTarget,
};
use super::error::{SystemEntryError, SystemEntryFailure};
use super::model::{
    SystemEntryAction, SystemEntryActionKind, SystemEntryCapability, SystemEntryConsent,
    SystemEntryExecutionState, SystemEntryIdentityField, SystemEntryIdentityIssue,
    SystemEntryPlatform, SystemEntryPreferences,
};
use super::registry::{
    RegistryValueState, TaskManagerEntryLocation, TaskManagerEntryObservation,
    TaskManagerEntryReceipt,
};
use super::steps::{SystemEntryOperation, SystemEntryStep, indexed_steps};
use super::validation::{
    deterministic_backup_reference, hive_privilege_requirement, validate_audit,
    validate_capability_opt_in, validate_confirmation, validate_executable_path,
    validate_original_handler_text, validate_permission_gate, validate_platform_support,
    validate_registry_value_state, validate_task_manager_entry_location,
};

/// Recorded pre-change state required for a verified restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskManagerRollbackRecord {
    pub target: TaskManagerEntryLocation,
    pub prior_value: RegistryValueState,
    pub original_handler: String,
    pub replacement_handler: String,
    pub backup_reference: String,
}

/// Temporary "open original Task Manager" path available even while
/// replacement is enabled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemporaryOriginalTaskManagerLaunch {
    pub location: TaskManagerEntryLocation,
    pub original_handler: String,
    pub available_while_replaced: bool,
}

/// Caller request for one Task Manager entry replacement plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskManagerReplacementRequest {
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub preferences: SystemEntryPreferences,
    #[serde(default)]
    pub consent: Option<SystemEntryConsent>,
    #[serde(default)]
    pub permission: PermissionState,
    pub location: TaskManagerEntryLocation,
    pub replacement_handler: String,
    pub prior_value: RegistryValueState,
    pub original_handler: String,
    #[serde(default)]
    pub confirmation: Option<super::confirmation::SystemEntryConfirmation>,
    pub audit: DangerousActionAudit,
}

/// Validated Task Manager replacement plan. Never executes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskManagerReplacementPlan {
    pub action: SystemEntryAction,
    pub kind: SystemEntryActionKind,
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub location: TaskManagerEntryLocation,
    pub replacement_handler: String,
    pub prior_value: RegistryValueState,
    pub original_handler: String,
    pub rollback_record: TaskManagerRollbackRecord,
    pub temporary_original_launch: TemporaryOriginalTaskManagerLaunch,
    pub expected_post_state: RegistryValueState,
    pub privilege_requirement: PrivilegeRequirement,
    pub permission_gate: super::error::SystemEntryPermissionGate,
    pub confirmation: super::confirmation::SystemEntryConfirmation,
    pub audit: DangerousActionAudit,
    pub steps: Vec<SystemEntryStep>,
    pub rollback_available: bool,
    pub execution: SystemEntryExecutionState,
}

impl TaskManagerReplacementPlan {
    /// Build the planned audit entry at request time.
    #[must_use]
    pub fn planned_audit_entry(&self) -> SystemEntryAuditEntry {
        self.audit_entry(self.audit.requested_at_ms, SystemEntryAuditOutcome::Planned)
    }

    /// Build an audit entry for this exact plan and outcome.
    #[must_use]
    pub fn audit_entry(
        &self,
        at_ms: u64,
        outcome: SystemEntryAuditOutcome,
    ) -> SystemEntryAuditEntry {
        SystemEntryAuditEntry::planned(
            &self.audit,
            SystemEntryAuditSpec {
                platform: self.platform,
                action_kind: self.kind,
                target: SystemEntryAuditTarget::TaskManagerEntry {
                    location: self.location.clone(),
                },
                snapshot_revision: self.snapshot_revision,
                backup_reference: Some(self.rollback_record.backup_reference.clone()),
                privilege_requirement: self.privilege_requirement,
                rollback_available: self.rollback_available,
            },
        )
        .with_outcome(at_ms, outcome)
    }
}

/// Caller request for restoring the original Task Manager entry from a
/// recorded rollback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskManagerRestoreRequest {
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub preferences: SystemEntryPreferences,
    #[serde(default)]
    pub consent: Option<SystemEntryConsent>,
    #[serde(default)]
    pub permission: PermissionState,
    pub rollback_record: TaskManagerRollbackRecord,
    #[serde(default)]
    pub confirmation: Option<super::confirmation::SystemEntryConfirmation>,
    pub audit: DangerousActionAudit,
}

/// Validated restore plan. Never executes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskManagerRestorePlan {
    pub action: SystemEntryAction,
    pub kind: SystemEntryActionKind,
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub rollback_record: TaskManagerRollbackRecord,
    pub expected_post_state: RegistryValueState,
    pub privilege_requirement: PrivilegeRequirement,
    pub permission_gate: super::error::SystemEntryPermissionGate,
    pub confirmation: super::confirmation::SystemEntryConfirmation,
    pub audit: DangerousActionAudit,
    pub steps: Vec<SystemEntryStep>,
    pub rollback_available: bool,
    pub execution: SystemEntryExecutionState,
}

impl TaskManagerRestorePlan {
    /// Build the planned audit entry at request time.
    #[must_use]
    pub fn planned_audit_entry(&self) -> SystemEntryAuditEntry {
        self.audit_entry(self.audit.requested_at_ms, SystemEntryAuditOutcome::Planned)
    }

    /// Build an audit entry for this exact plan and outcome.
    #[must_use]
    pub fn audit_entry(
        &self,
        at_ms: u64,
        outcome: SystemEntryAuditOutcome,
    ) -> SystemEntryAuditEntry {
        SystemEntryAuditEntry::planned(
            &self.audit,
            SystemEntryAuditSpec {
                platform: self.platform,
                action_kind: self.kind,
                target: SystemEntryAuditTarget::TaskManagerEntry {
                    location: self.rollback_record.target.clone(),
                },
                snapshot_revision: self.snapshot_revision,
                backup_reference: Some(self.rollback_record.backup_reference.clone()),
                privilege_requirement: self.privilege_requirement,
                rollback_available: self.rollback_available,
            },
        )
        .with_outcome(at_ms, outcome)
    }
}

/// Caller request for temporarily launching the original Task Manager handler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenOriginalTaskManagerRequest {
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub preferences: SystemEntryPreferences,
    #[serde(default)]
    pub consent: Option<SystemEntryConsent>,
    #[serde(default)]
    pub permission: PermissionState,
    pub location: TaskManagerEntryLocation,
    pub original_handler: String,
    #[serde(default)]
    pub confirmation: Option<super::confirmation::SystemEntryConfirmation>,
    pub audit: DangerousActionAudit,
}

/// Validated temporary original Task Manager launch plan. Never executes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenOriginalTaskManagerPlan {
    pub action: SystemEntryAction,
    pub kind: SystemEntryActionKind,
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub location: TaskManagerEntryLocation,
    pub original_handler: String,
    pub privilege_requirement: PrivilegeRequirement,
    pub permission_gate: super::error::SystemEntryPermissionGate,
    pub confirmation: super::confirmation::SystemEntryConfirmation,
    pub audit: DangerousActionAudit,
    pub steps: Vec<SystemEntryStep>,
    pub rollback_available: bool,
    pub execution: SystemEntryExecutionState,
}

impl OpenOriginalTaskManagerPlan {
    /// Build the planned audit entry at request time.
    #[must_use]
    pub fn planned_audit_entry(&self) -> SystemEntryAuditEntry {
        self.audit_entry(self.audit.requested_at_ms, SystemEntryAuditOutcome::Planned)
    }

    /// Build an audit entry for this exact plan and outcome.
    #[must_use]
    pub fn audit_entry(
        &self,
        at_ms: u64,
        outcome: SystemEntryAuditOutcome,
    ) -> SystemEntryAuditEntry {
        SystemEntryAuditEntry::planned(
            &self.audit,
            SystemEntryAuditSpec {
                platform: self.platform,
                action_kind: self.kind,
                target: SystemEntryAuditTarget::TaskManagerEntry {
                    location: self.location.clone(),
                },
                snapshot_revision: self.snapshot_revision,
                backup_reference: None,
                privilege_requirement: self.privilege_requirement,
                rollback_available: self.rollback_available,
            },
        )
        .with_outcome(at_ms, outcome)
    }
}

fn validate_backup_reference(reference: &str) -> Result<(), SystemEntryError> {
    let issue = if reference.is_empty() {
        SystemEntryIdentityIssue::Empty
    } else if reference.trim() != reference {
        SystemEntryIdentityIssue::WhitespacePadding
    } else if reference.chars().any(char::is_control) {
        SystemEntryIdentityIssue::ControlCharacter
    } else if reference.chars().count() > 256 {
        SystemEntryIdentityIssue::TooLong
    } else {
        return Ok(());
    };
    Err(SystemEntryError::InvalidIdentity {
        field: SystemEntryIdentityField::BackupReference,
        issue,
    })
}

/// Validate and plan a reversible Task Manager entry replacement.
pub fn plan_task_manager_replacement(
    request: &TaskManagerReplacementRequest,
) -> Result<TaskManagerReplacementPlan, SystemEntryError> {
    let kind = SystemEntryActionKind::ReplaceTaskManager;
    validate_platform_support(request.platform, kind)?;
    validate_capability_opt_in(
        &request.preferences,
        request.consent.as_ref(),
        SystemEntryCapability::TaskManagerReplacement,
    )?;
    let privilege_requirement = hive_privilege_requirement(request.location.hive);
    let permission_gate = validate_permission_gate(
        request.platform,
        kind,
        privilege_requirement,
        request.permission,
    )?;
    validate_task_manager_entry_location(&request.location)?;
    validate_executable_path(&request.replacement_handler, request.platform)?;
    validate_original_handler_text(&request.original_handler)?;
    validate_registry_value_state(&request.prior_value)?;
    validate_audit(&request.audit)?;
    let action = SystemEntryAction::ReplaceTaskManager {
        location: request.location.clone(),
        replacement_handler: request.replacement_handler.clone(),
    };
    let confirmation = validate_confirmation(
        &action,
        request.snapshot_revision,
        request.confirmation.as_ref(),
    )?;
    let expected_post_state = RegistryValueState::Present {
        data: request.replacement_handler.clone(),
    };
    let backup_reference = deterministic_backup_reference(&action, request.snapshot_revision);
    let rollback_record = TaskManagerRollbackRecord {
        target: request.location.clone(),
        prior_value: request.prior_value.clone(),
        original_handler: request.original_handler.clone(),
        replacement_handler: request.replacement_handler.clone(),
        backup_reference,
    };
    let temporary_original_launch = TemporaryOriginalTaskManagerLaunch {
        location: request.location.clone(),
        original_handler: request.original_handler.clone(),
        available_while_replaced: true,
    };
    let steps = indexed_steps(vec![
        SystemEntryOperation::VerifyRegistryValue {
            location: request.location.clone(),
            expected: request.prior_value.clone(),
        },
        SystemEntryOperation::BackupRegistryValue {
            location: request.location.clone(),
            prior_value: request.prior_value.clone(),
        },
        SystemEntryOperation::WriteRegistryValue {
            location: request.location.clone(),
            value: expected_post_state.clone(),
        },
        SystemEntryOperation::VerifyRegistryValue {
            location: request.location.clone(),
            expected: expected_post_state.clone(),
        },
    ]);
    Ok(TaskManagerReplacementPlan {
        action,
        kind,
        platform: request.platform,
        snapshot_revision: request.snapshot_revision,
        location: request.location.clone(),
        replacement_handler: request.replacement_handler.clone(),
        prior_value: request.prior_value.clone(),
        original_handler: request.original_handler.clone(),
        rollback_record,
        temporary_original_launch,
        expected_post_state,
        privilege_requirement,
        permission_gate,
        confirmation,
        audit: request.audit.clone(),
        steps,
        rollback_available: true,
        execution: SystemEntryExecutionState::PlannedNotExecuted,
    })
}

/// Validate and plan restoring the original Task Manager entry from a recorded
/// rollback.
pub fn plan_task_manager_restore(
    request: &TaskManagerRestoreRequest,
) -> Result<TaskManagerRestorePlan, SystemEntryError> {
    let kind = SystemEntryActionKind::RestoreTaskManager;
    validate_platform_support(request.platform, kind)?;
    validate_capability_opt_in(
        &request.preferences,
        request.consent.as_ref(),
        SystemEntryCapability::TaskManagerReplacement,
    )?;
    let record = &request.rollback_record;
    let privilege_requirement = hive_privilege_requirement(record.target.hive);
    let permission_gate = validate_permission_gate(
        request.platform,
        kind,
        privilege_requirement,
        request.permission,
    )?;
    validate_task_manager_entry_location(&record.target)?;
    validate_executable_path(&record.replacement_handler, request.platform)?;
    validate_original_handler_text(&record.original_handler)?;
    validate_registry_value_state(&record.prior_value)?;
    validate_registry_value_state(&RegistryValueState::Present {
        data: record.replacement_handler.clone(),
    })?;
    validate_backup_reference(&record.backup_reference)?;
    validate_audit(&request.audit)?;
    let action = SystemEntryAction::RestoreTaskManager {
        location: record.target.clone(),
        prior_value: record.prior_value.clone(),
    };
    let confirmation = validate_confirmation(
        &action,
        request.snapshot_revision,
        request.confirmation.as_ref(),
    )?;
    let expected_post_state = record.prior_value.clone();
    let replaced_state = RegistryValueState::Present {
        data: record.replacement_handler.clone(),
    };
    let steps = indexed_steps(vec![
        SystemEntryOperation::VerifyRegistryValue {
            location: record.target.clone(),
            expected: replaced_state,
        },
        SystemEntryOperation::RestoreRegistryValue {
            location: record.target.clone(),
            value: expected_post_state.clone(),
        },
        SystemEntryOperation::VerifyRegistryValue {
            location: record.target.clone(),
            expected: expected_post_state.clone(),
        },
    ]);
    Ok(TaskManagerRestorePlan {
        action,
        kind,
        platform: request.platform,
        snapshot_revision: request.snapshot_revision,
        rollback_record: record.clone(),
        expected_post_state,
        privilege_requirement,
        permission_gate,
        confirmation,
        audit: request.audit.clone(),
        steps,
        rollback_available: false,
        execution: SystemEntryExecutionState::PlannedNotExecuted,
    })
}

/// Validate and plan a temporary launch of the original Task Manager handler.
pub fn plan_open_original_task_manager(
    request: &OpenOriginalTaskManagerRequest,
) -> Result<OpenOriginalTaskManagerPlan, SystemEntryError> {
    let kind = SystemEntryActionKind::OpenOriginalTaskManager;
    validate_platform_support(request.platform, kind)?;
    validate_capability_opt_in(
        &request.preferences,
        request.consent.as_ref(),
        SystemEntryCapability::TaskManagerReplacement,
    )?;
    let privilege_requirement = PrivilegeRequirement::Unprivileged;
    let permission_gate = validate_permission_gate(
        request.platform,
        kind,
        privilege_requirement,
        request.permission,
    )?;
    validate_task_manager_entry_location(&request.location)?;
    validate_original_handler_text(&request.original_handler)?;
    validate_audit(&request.audit)?;
    let action = SystemEntryAction::OpenOriginalTaskManager {
        location: request.location.clone(),
        original_handler: request.original_handler.clone(),
    };
    let confirmation = validate_confirmation(
        &action,
        request.snapshot_revision,
        request.confirmation.as_ref(),
    )?;
    let steps = indexed_steps(vec![SystemEntryOperation::LaunchOriginalTaskManager {
        location: request.location.clone(),
        handler: request.original_handler.clone(),
    }]);
    Ok(OpenOriginalTaskManagerPlan {
        action,
        kind,
        platform: request.platform,
        snapshot_revision: request.snapshot_revision,
        location: request.location.clone(),
        original_handler: request.original_handler.clone(),
        privilege_requirement,
        permission_gate,
        confirmation,
        audit: request.audit.clone(),
        steps,
        rollback_available: false,
        execution: SystemEntryExecutionState::PlannedNotExecuted,
    })
}

/// Verified replacement outcome. `Replaced` requires a matching observed
/// post-state; missing receipts and mismatches stay typed failures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum TaskManagerReplacementOutcome {
    Replaced {
        observed: TaskManagerEntryObservation,
    },
    Failed {
        failure: SystemEntryFailure,
    },
}

/// Replacement outcome with its audit entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskManagerReplacementRecord {
    pub outcome: TaskManagerReplacementOutcome,
    pub audit: SystemEntryAuditEntry,
}

/// Verified restore outcome. `Restored` requires the observed value to match
/// the recorded prior value exactly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum TaskManagerRestoreOutcome {
    Restored {
        observed: TaskManagerEntryObservation,
    },
    Failed {
        failure: SystemEntryFailure,
    },
}

/// Restore outcome with its audit entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskManagerRestoreRecord {
    pub outcome: TaskManagerRestoreOutcome,
    pub audit: SystemEntryAuditEntry,
}

fn verify_observed(
    expected_location: &TaskManagerEntryLocation,
    expected_value: &RegistryValueState,
    receipt: &TaskManagerEntryReceipt,
) -> Result<TaskManagerEntryObservation, SystemEntryFailure> {
    if let Some(failure) = &receipt.failure {
        return Err(failure.clone());
    }
    let Some(observed) = &receipt.observed else {
        return Err(SystemEntryFailure::MissingReceipt);
    };
    if &observed.location != expected_location {
        return Err(SystemEntryFailure::TargetMismatch {
            expected: expected_location.clone(),
            actual: observed.location.clone(),
        });
    }
    if &observed.value != expected_value {
        return Err(SystemEntryFailure::PostStateMismatch {
            expected: expected_value.clone(),
            actual: observed.value.clone(),
        });
    }
    Ok(observed.clone())
}

/// Evaluate an adapter replacement receipt against the plan's expected
/// post-state. Never claims `Replaced` without an exact observed match.
#[must_use]
pub fn evaluate_task_manager_replacement(
    plan: &TaskManagerReplacementPlan,
    receipt: &TaskManagerEntryReceipt,
    at_ms: u64,
) -> TaskManagerReplacementRecord {
    let outcome = match verify_observed(&plan.location, &plan.expected_post_state, receipt) {
        Ok(observed) => TaskManagerReplacementOutcome::Replaced { observed },
        Err(failure) => TaskManagerReplacementOutcome::Failed { failure },
    };
    let audit_outcome = match &outcome {
        TaskManagerReplacementOutcome::Replaced { .. } => SystemEntryAuditOutcome::Succeeded,
        TaskManagerReplacementOutcome::Failed { failure } => SystemEntryAuditOutcome::Failed {
            failure: failure.clone(),
        },
    };
    TaskManagerReplacementRecord {
        outcome,
        audit: plan.audit_entry(at_ms, audit_outcome),
    }
}

/// Evaluate an adapter restore receipt against the recorded prior value.
/// Never claims `Restored` without an exact observed match.
#[must_use]
pub fn evaluate_task_manager_restore(
    plan: &TaskManagerRestorePlan,
    receipt: &TaskManagerEntryReceipt,
    at_ms: u64,
) -> TaskManagerRestoreRecord {
    let outcome = match verify_observed(
        &plan.rollback_record.target,
        &plan.rollback_record.prior_value,
        receipt,
    ) {
        Ok(observed) => TaskManagerRestoreOutcome::Restored { observed },
        Err(failure) => TaskManagerRestoreOutcome::Failed { failure },
    };
    let audit_outcome = match &outcome {
        TaskManagerRestoreOutcome::Restored { .. } => SystemEntryAuditOutcome::RollbackRestored,
        TaskManagerRestoreOutcome::Failed { failure } => SystemEntryAuditOutcome::RollbackFailed {
            failure: failure.clone(),
        },
    };
    TaskManagerRestoreRecord {
        outcome,
        audit: plan.audit_entry(at_ms, audit_outcome),
    }
}
