//! Confirmation-gated restart plan for the verified Windows Explorer process
//! (ADR-069).
//!
//! The target is an exact `ProcessLiveKey` (PID plus provider start token) and
//! must identify the system `explorer.exe` image. A caller-supplied current
//! observation is revalidated at plan time; missing or mismatched identity
//! fails closed as a typed stale/identity refusal. Only the controlled
//! Explorer restart is represented — no arbitrary process kill exists.

use serde::{Deserialize, Serialize};

use crate::core::dangerous_actions::{DangerousActionAudit, PermissionState, PrivilegeRequirement};
use crate::core::process::ProcessLiveKey;

use super::audit::{
    SystemEntryAuditEntry, SystemEntryAuditOutcome, SystemEntryAuditSpec, SystemEntryAuditTarget,
};
use super::error::{SystemEntryError, SystemEntryFailure};
use super::model::{
    SystemEntryAction, SystemEntryActionKind, SystemEntryCapability, SystemEntryConsent,
    SystemEntryExecutionState, SystemEntryIdentityField, SystemEntryIdentityIssue,
    SystemEntryPlatform, SystemEntryPreferences,
};
use super::steps::{SystemEntryOperation, SystemEntryStep, indexed_steps};
use super::validation::{
    validate_audit, validate_capability_opt_in, validate_confirmation, validate_permission_gate,
    validate_platform_support,
};

/// Maximum bounded image path/name characters for the Explorer target.
pub const MAX_EXPLORER_IMAGE_CHARS: usize = 4096;

/// Exact system Explorer process target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerRestartTarget {
    pub process: ProcessLiveKey,
    pub image_name: String,
}

impl ExplorerRestartTarget {
    /// Build an exact Explorer target.
    #[must_use]
    pub fn new(process: ProcessLiveKey, image_name: impl Into<String>) -> Self {
        Self {
            process,
            image_name: image_name.into(),
        }
    }
}

/// Caller request for one confirmation-gated Explorer restart plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerRestartRequest {
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub preferences: SystemEntryPreferences,
    #[serde(default)]
    pub consent: Option<SystemEntryConsent>,
    #[serde(default)]
    pub permission: PermissionState,
    pub target: ExplorerRestartTarget,
    /// Current observed identity at revalidation time. Missing or different
    /// identity fails closed.
    #[serde(default)]
    pub observed_identity: Option<ProcessLiveKey>,
    #[serde(default)]
    pub confirmation: Option<super::confirmation::SystemEntryConfirmation>,
    pub audit: DangerousActionAudit,
}

/// Validated Explorer restart plan. Never executes and never exposes an
/// arbitrary process kill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerRestartPlan {
    pub action: SystemEntryAction,
    pub kind: SystemEntryActionKind,
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub target: ExplorerRestartTarget,
    pub privilege_requirement: PrivilegeRequirement,
    pub permission_gate: super::error::SystemEntryPermissionGate,
    pub confirmation: super::confirmation::SystemEntryConfirmation,
    pub audit: DangerousActionAudit,
    pub steps: Vec<SystemEntryStep>,
    pub rollback_available: bool,
    pub execution: SystemEntryExecutionState,
}

impl ExplorerRestartPlan {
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
                target: SystemEntryAuditTarget::ExplorerProcess {
                    pid: self.target.process.pid(),
                    start_token: self.target.process.start_token(),
                    image_name: self.target.image_name.clone(),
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

fn validate_explorer_image_name(image_name: &str) -> Result<(), SystemEntryError> {
    let issue = if image_name.is_empty() {
        SystemEntryIdentityIssue::Empty
    } else if image_name.trim() != image_name {
        SystemEntryIdentityIssue::WhitespacePadding
    } else if image_name.chars().any(char::is_control) {
        SystemEntryIdentityIssue::ControlCharacter
    } else if image_name.contains('*') || image_name.contains('?') {
        SystemEntryIdentityIssue::Wildcard
    } else if image_name
        .chars()
        .any(|ch| matches!(ch, '|' | '&' | ';' | '<' | '>'))
    {
        SystemEntryIdentityIssue::ShellMetacharacter
    } else if image_name.chars().count() > MAX_EXPLORER_IMAGE_CHARS {
        SystemEntryIdentityIssue::TooLong
    } else {
        return Ok(());
    };
    Err(SystemEntryError::InvalidIdentity {
        field: SystemEntryIdentityField::ExplorerImage,
        issue,
    })
}

fn is_explorer_image(image_name: &str) -> bool {
    let basename = image_name.rsplit(['/', '\\']).next().unwrap_or(image_name);
    basename.eq_ignore_ascii_case("explorer.exe")
}

/// Validate and plan one confirmation-gated Explorer restart without
/// executing anything.
pub fn plan_explorer_restart(
    request: &ExplorerRestartRequest,
) -> Result<ExplorerRestartPlan, SystemEntryError> {
    let kind = SystemEntryActionKind::RestartExplorer;
    validate_platform_support(request.platform, kind)?;
    validate_capability_opt_in(
        &request.preferences,
        request.consent.as_ref(),
        SystemEntryCapability::RestartExplorer,
    )?;
    let privilege_requirement = PrivilegeRequirement::Unprivileged;
    let permission_gate = validate_permission_gate(
        request.platform,
        kind,
        privilege_requirement,
        request.permission,
    )?;
    validate_explorer_image_name(&request.target.image_name)?;
    if !is_explorer_image(&request.target.image_name) {
        return Err(SystemEntryError::NotSystemExplorer {
            image_name: request.target.image_name.clone(),
        });
    }
    match request.observed_identity {
        Some(actual) if actual == request.target.process => {}
        Some(actual) => {
            return Err(SystemEntryError::StaleProcessIdentity {
                expected: request.target.process,
                actual,
            });
        }
        None => {
            return Err(SystemEntryError::IdentityNotObserved {
                expected: request.target.process,
            });
        }
    }
    validate_audit(&request.audit)?;
    let action = SystemEntryAction::RestartExplorer {
        target: request.target.clone(),
    };
    let confirmation = validate_confirmation(
        &action,
        request.snapshot_revision,
        request.confirmation.as_ref(),
    )?;
    let steps = indexed_steps(vec![
        SystemEntryOperation::VerifyProcessIdentity {
            process: request.target.process,
        },
        SystemEntryOperation::RestartExplorer {
            target: request.target.clone(),
        },
    ]);
    Ok(ExplorerRestartPlan {
        action,
        kind,
        platform: request.platform,
        snapshot_revision: request.snapshot_revision,
        target: request.target.clone(),
        privilege_requirement,
        permission_gate,
        confirmation,
        audit: request.audit.clone(),
        steps,
        rollback_available: false,
        execution: SystemEntryExecutionState::PlannedNotExecuted,
    })
}

/// Adapter receipt for an Explorer restart attempt.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerRestartReceipt {
    #[serde(default)]
    pub revalidated_identity: Option<ProcessLiveKey>,
    #[serde(default)]
    pub restarted_process: Option<ProcessLiveKey>,
    #[serde(default)]
    pub failure: Option<SystemEntryFailure>,
}

/// Typed Explorer restart outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "explorer_restart_outcome", rename_all = "snake_case")]
pub enum ExplorerRestartOutcome {
    Restarted {
        previous: ProcessLiveKey,
        current: ProcessLiveKey,
    },
    Failed {
        failure: SystemEntryFailure,
    },
}

/// Explorer restart outcome with its audit entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerRestartRecord {
    pub outcome: ExplorerRestartOutcome,
    pub audit: SystemEntryAuditEntry,
}

/// Evaluate an Explorer restart receipt. Revalidation mismatch, a missing new
/// process identity, or a reported failure never claims success.
#[must_use]
pub fn evaluate_explorer_restart(
    plan: &ExplorerRestartPlan,
    receipt: &ExplorerRestartReceipt,
    at_ms: u64,
) -> ExplorerRestartRecord {
    let failure = if let Some(failure) = &receipt.failure {
        Some(failure.clone())
    } else if receipt.revalidated_identity != Some(plan.target.process) {
        Some(SystemEntryFailure::StaleIdentity {
            expected: plan.target.process,
            actual: receipt.revalidated_identity,
        })
    } else {
        match receipt.restarted_process {
            Some(current) if current != plan.target.process => None,
            Some(_) => Some(SystemEntryFailure::IdentityChanged),
            None => Some(SystemEntryFailure::MissingReceipt),
        }
    };
    let outcome = match (&failure, receipt.restarted_process) {
        (None, Some(current)) => ExplorerRestartOutcome::Restarted {
            previous: plan.target.process,
            current,
        },
        (Some(failure), _) => ExplorerRestartOutcome::Failed {
            failure: failure.clone(),
        },
        (None, None) => ExplorerRestartOutcome::Failed {
            failure: SystemEntryFailure::MissingReceipt,
        },
    };
    let audit_outcome = match &outcome {
        ExplorerRestartOutcome::Restarted { .. } => SystemEntryAuditOutcome::Succeeded,
        ExplorerRestartOutcome::Failed { failure } => SystemEntryAuditOutcome::Failed {
            failure: failure.clone(),
        },
    };
    ExplorerRestartRecord {
        outcome,
        audit: plan.audit_entry(at_ms, audit_outcome),
    }
}
