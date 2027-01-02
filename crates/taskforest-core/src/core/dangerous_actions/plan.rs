//! Pure execution planning and typed steps for dangerous actions.
//!
//! Planning performs no OS write and exposes no command string. Backup and
//! rollback vocabulary lives in `backup`; observed-receipt execution
//! evaluation lives in `execution`.

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;

use super::audit::{
    ConfirmationLevel, DangerousActionAudit, DangerousActionAuditEntry, DangerousAuditOutcome,
};
use super::backup::{BackupState, RestoreAdvice, RollbackAvailability, RollbackPlan, RollbackStep};
use super::confirmation::{
    DangerousConfirmation, DangerousConfirmationToken, validate_confirmation,
};
use super::gate::{
    PermissionGateOutcome, PermissionState, PrivilegeRequirement, evaluate_permission_gate,
};
use super::model::{
    DangerousAction, DangerousActionKind, DangerousPlatform, DangerousTarget, ObservedState,
    PriorState, ScheduledTaskTarget, ServiceDescriptor, ServiceRecoveryPolicy, ServiceStartupType,
    ServiceTarget, StartupInvalidationMarker, StartupItemTarget,
};
use super::snapshot::DangerousActionSnapshot;
use super::validation::{BackupUnavailableReason, DangerousActionError, validate_action};

/// Caller request containing one closed typed action, permission state,
/// optional typed confirmation, and bounded audit metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousActionRequest {
    pub action: DangerousAction,
    #[serde(default)]
    pub permission: PermissionState,
    #[serde(default)]
    pub confirmation: Option<DangerousConfirmation>,
    pub audit: DangerousActionAudit,
}

/// Closed typed execution step. There is no command/interpreter variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum DangerousOperation {
    VerifyTargetIdentity {
        target: DangerousTarget,
        snapshot_revision: u64,
    },
    ServiceRestart {
        target: ServiceTarget,
    },
    ServiceSetStartupType {
        target: ServiceTarget,
        startup_type: ServiceStartupType,
    },
    ServiceSetRecoveryPolicy {
        target: ServiceTarget,
        policy: ServiceRecoveryPolicy,
    },
    ServiceDelete {
        target: ServiceTarget,
    },
    StartupItemDelete {
        target: StartupItemTarget,
    },
    StartupItemMarkInvalidated {
        target: StartupItemTarget,
        marker: StartupInvalidationMarker,
    },
    ScheduledTaskDisable {
        target: ScheduledTaskTarget,
    },
    ScheduledTaskDelete {
        target: ScheduledTaskTarget,
    },
    VerifyPostState,
}

impl DangerousOperation {
    pub(crate) fn is_apply_mutation(&self) -> bool {
        !matches!(
            self,
            Self::VerifyTargetIdentity { .. } | Self::VerifyPostState
        )
    }
}

/// One ordered plan step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousActionStep {
    pub index: u32,
    pub operation: DangerousOperation,
}

/// Validated pure plan; no setter or command-string API exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousActionPlan {
    pub action: DangerousAction,
    pub kind: DangerousActionKind,
    pub target: DangerousTarget,
    pub platform: DangerousPlatform,
    pub permission: PermissionGateOutcome,
    pub privilege_requirement: PrivilegeRequirement,
    pub confirmation: DangerousConfirmation,
    pub snapshot_revision: u64,
    pub confirmation_level: ConfirmationLevel,
    pub backup: BackupState,
    pub restore_advice: RestoreAdvice,
    pub rollback: RollbackAvailability,
    pub steps: Vec<DangerousActionStep>,
    pub expected_post_state: ObservedState,
    pub audit: DangerousActionAudit,
}

impl DangerousActionPlan {
    /// Build the planned audit entry at the request time.
    #[must_use]
    pub fn planned_audit_entry(&self) -> DangerousActionAuditEntry {
        self.audit_entry(self.audit.requested_at_ms, DangerousAuditOutcome::Planned)
    }

    /// Build an audit entry for this exact plan and outcome.
    #[must_use]
    pub fn audit_entry(
        &self,
        at_ms: u64,
        outcome: DangerousAuditOutcome,
    ) -> DangerousActionAuditEntry {
        let backup_reference = match &self.backup {
            BackupState::Captured { reference, .. } => Some(reference.clone()),
            BackupState::NotRequiredTransient | BackupState::Unavailable { .. } => None,
        };
        DangerousActionAuditEntry {
            at_ms,
            request_id: self.audit.request_id.clone(),
            requested_by: self.audit.requested_by.clone(),
            action_kind: self.kind,
            target: self.target.clone(),
            snapshot_revision: self.snapshot_revision,
            backup_reference,
            confirmation_level: self.confirmation_level,
            permission: self.permission.clone(),
            outcome,
            rollback_available: matches!(&self.rollback, RollbackAvailability::Available { .. }),
        }
    }

    /// The confirmed rollback plan, when a reliable backup was captured.
    #[must_use]
    pub fn rollback_plan(&self) -> Option<&RollbackPlan> {
        match &self.rollback {
            RollbackAvailability::Available { plan } => Some(plan),
            RollbackAvailability::Unavailable { .. } | RollbackAvailability::NotApplicable => None,
        }
    }
}

struct PlanCore {
    backup: BackupState,
    restore_advice: RestoreAdvice,
    rollback: RollbackAvailability,
    expected_post_state: ObservedState,
}

fn backup_reference(action: &DangerousAction, revision: u64) -> String {
    let token = DangerousConfirmationToken::for_action(action, revision);
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in token.as_str().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("bk-{hash:016x}")
}

fn unavailable_core(
    reason: BackupUnavailableReason,
    expected_post_state: ObservedState,
) -> PlanCore {
    PlanCore {
        backup: BackupState::Unavailable { reason },
        restore_advice: RestoreAdvice::Unavailable { reason },
        rollback: RollbackAvailability::Unavailable { reason },
        expected_post_state,
    }
}

fn captured_core(
    action: &DangerousAction,
    revision: u64,
    target: DangerousTarget,
    prior_state: PriorState,
    restore_advice: RestoreAdvice,
    restore_step: RollbackStep,
    expected_post_state: ObservedState,
) -> PlanCore {
    let reference = backup_reference(action, revision);
    let steps = vec![
        RollbackStep::VerifyTarget {
            target: target.clone(),
        },
        restore_step,
        RollbackStep::VerifyRestoredState {
            expected: prior_state.clone(),
        },
    ];
    PlanCore {
        backup: BackupState::Captured {
            reference,
            prior_state: prior_state.clone(),
        },
        restore_advice: restore_advice.clone(),
        rollback: RollbackAvailability::Available {
            plan: Box::new(RollbackPlan {
                target,
                expected_prior_state: prior_state,
                steps,
                restore_advice,
                requires_confirmation: true,
            }),
        },
        expected_post_state,
    }
}

fn deletion_or_acknowledged_unavailable(
    reason: BackupUnavailableReason,
    acknowledgment: bool,
    expected_post_state: ObservedState,
) -> Result<PlanCore, DangerousActionError> {
    if acknowledgment {
        Ok(unavailable_core(reason, expected_post_state))
    } else {
        Err(DangerousActionError::BackupRequired { reason })
    }
}

fn plan_service_restart(
    snapshot: &DangerousActionSnapshot,
    target: &ServiceTarget,
) -> Result<PlanCore, DangerousActionError> {
    snapshot.service_row(target)?;
    Ok(PlanCore {
        backup: BackupState::NotRequiredTransient,
        restore_advice: RestoreAdvice::NoneTransient {
            target: target.clone(),
        },
        rollback: RollbackAvailability::NotApplicable,
        expected_post_state: ObservedState::ServiceRunning {
            target: target.clone(),
        },
    })
}

fn plan_service_startup_type(
    snapshot: &DangerousActionSnapshot,
    action: &DangerousAction,
    target: &ServiceTarget,
    startup_type: ServiceStartupType,
) -> Result<PlanCore, DangerousActionError> {
    let row = snapshot.service_row(target)?;
    let prior = row
        .startup_type
        .ok_or(DangerousActionError::BackupRequired {
            reason: BackupUnavailableReason::MissingPriorStartupType,
        })?;
    Ok(captured_core(
        action,
        snapshot.revision,
        DangerousTarget::Service(target.clone()),
        PriorState::ServiceStartupType {
            target: target.clone(),
            startup_type: prior,
        },
        RestoreAdvice::RestoreServiceStartupType {
            target: target.clone(),
            startup_type: prior,
        },
        RollbackStep::RestoreServiceStartupType {
            target: target.clone(),
            startup_type: prior,
        },
        ObservedState::ServiceStartupType {
            target: target.clone(),
            startup_type,
        },
    ))
}

fn plan_service_recovery_policy(
    snapshot: &DangerousActionSnapshot,
    action: &DangerousAction,
    target: &ServiceTarget,
    policy: &ServiceRecoveryPolicy,
) -> Result<PlanCore, DangerousActionError> {
    let row = snapshot.service_row(target)?;
    let prior = row
        .recovery_policy
        .clone()
        .ok_or(DangerousActionError::BackupRequired {
            reason: BackupUnavailableReason::MissingPriorRecoveryPolicy,
        })?;
    Ok(captured_core(
        action,
        snapshot.revision,
        DangerousTarget::Service(target.clone()),
        PriorState::ServiceRecoveryPolicy {
            target: target.clone(),
            policy: prior.clone(),
        },
        RestoreAdvice::RestoreServiceRecoveryPolicy {
            target: target.clone(),
            policy: prior.clone(),
        },
        RollbackStep::RestoreServiceRecoveryPolicy {
            target: target.clone(),
            policy: prior,
        },
        ObservedState::ServiceRecoveryPolicy {
            target: target.clone(),
            policy: policy.clone(),
        },
    ))
}

fn plan_service_delete(
    snapshot: &DangerousActionSnapshot,
    action: &DangerousAction,
    target: &ServiceTarget,
    acknowledged_no_backup: bool,
) -> Result<PlanCore, DangerousActionError> {
    let row = snapshot.service_row(target)?;
    let expected = ObservedState::ServiceAbsent {
        target: target.clone(),
    };
    let Some(startup_type) = row.startup_type else {
        return deletion_or_acknowledged_unavailable(
            BackupUnavailableReason::IncompleteServiceDescriptor,
            acknowledged_no_backup,
            expected,
        );
    };
    let Some(recovery_policy) = row.recovery_policy.clone() else {
        return deletion_or_acknowledged_unavailable(
            BackupUnavailableReason::IncompleteServiceDescriptor,
            acknowledged_no_backup,
            expected,
        );
    };
    let descriptor = ServiceDescriptor {
        target: target.clone(),
        startup_type,
        recovery_policy,
    };
    Ok(captured_core(
        action,
        snapshot.revision,
        DangerousTarget::Service(target.clone()),
        PriorState::ServiceDescriptor {
            descriptor: descriptor.clone(),
        },
        RestoreAdvice::RecreateServiceFromBackup {
            descriptor: descriptor.clone(),
        },
        RollbackStep::RecreateServiceFromBackup { descriptor },
        expected,
    ))
}

fn descriptor_mismatch() -> DangerousActionError {
    DangerousActionError::SourceUnavailable {
        state: DiagnosticEvidenceState::MissingObservation,
    }
}

fn plan_startup_delete(
    snapshot: &DangerousActionSnapshot,
    action: &DangerousAction,
    target: &StartupItemTarget,
    acknowledged_no_backup: bool,
) -> Result<PlanCore, DangerousActionError> {
    let row = snapshot.startup_item_row(target)?;
    let expected = ObservedState::StartupItemAbsent {
        target: target.clone(),
    };
    let descriptor = match &row.descriptor {
        Some(descriptor) if &descriptor.target == target => descriptor.clone(),
        Some(_) => return Err(descriptor_mismatch()),
        None => {
            return deletion_or_acknowledged_unavailable(
                BackupUnavailableReason::MissingStartupDescriptor,
                acknowledged_no_backup,
                expected,
            );
        }
    };
    Ok(captured_core(
        action,
        snapshot.revision,
        DangerousTarget::StartupItem(target.clone()),
        PriorState::StartupItemDescriptor {
            descriptor: descriptor.clone(),
        },
        RestoreAdvice::RestoreStartupItemFromBackup {
            descriptor: descriptor.clone(),
        },
        RollbackStep::RestoreStartupItemFromBackup { descriptor },
        expected,
    ))
}

fn plan_startup_mark(
    snapshot: &DangerousActionSnapshot,
    action: &DangerousAction,
    target: &StartupItemTarget,
    marker: StartupInvalidationMarker,
) -> Result<PlanCore, DangerousActionError> {
    let row = snapshot.startup_item_row(target)?;
    let expected = ObservedState::StartupItemPresent {
        target: target.clone(),
        enabled: false,
        invalidation: Some(marker),
    };
    let descriptor = match &row.descriptor {
        Some(descriptor) if &descriptor.target == target => descriptor.clone(),
        Some(_) => return Err(descriptor_mismatch()),
        None => {
            return Err(DangerousActionError::BackupRequired {
                reason: BackupUnavailableReason::MissingStartupDescriptor,
            });
        }
    };
    Ok(captured_core(
        action,
        snapshot.revision,
        DangerousTarget::StartupItem(target.clone()),
        PriorState::StartupItemDescriptor {
            descriptor: descriptor.clone(),
        },
        RestoreAdvice::RestoreStartupItemFromBackup {
            descriptor: descriptor.clone(),
        },
        RollbackStep::RestoreStartupItemFromBackup { descriptor },
        expected,
    ))
}

fn plan_scheduled_task_disable(
    snapshot: &DangerousActionSnapshot,
    action: &DangerousAction,
    target: &ScheduledTaskTarget,
) -> Result<PlanCore, DangerousActionError> {
    let row = snapshot.scheduled_task_row(target)?;
    let expected = ObservedState::ScheduledTaskPresent {
        target: target.clone(),
        enabled: false,
    };
    let descriptor = match &row.descriptor {
        Some(descriptor) if &descriptor.target == target => descriptor.clone(),
        Some(_) => return Err(descriptor_mismatch()),
        None => {
            return Err(DangerousActionError::BackupRequired {
                reason: BackupUnavailableReason::MissingScheduledTaskDescriptor,
            });
        }
    };
    Ok(captured_core(
        action,
        snapshot.revision,
        DangerousTarget::ScheduledTask(target.clone()),
        PriorState::ScheduledTaskDescriptor {
            descriptor: descriptor.clone(),
        },
        RestoreAdvice::RestoreScheduledTaskFromBackup {
            descriptor: descriptor.clone(),
        },
        RollbackStep::RestoreScheduledTaskFromBackup { descriptor },
        expected,
    ))
}

fn plan_scheduled_task_delete(
    snapshot: &DangerousActionSnapshot,
    action: &DangerousAction,
    target: &ScheduledTaskTarget,
    acknowledged_no_backup: bool,
) -> Result<PlanCore, DangerousActionError> {
    let row = snapshot.scheduled_task_row(target)?;
    let expected = ObservedState::ScheduledTaskAbsent {
        target: target.clone(),
    };
    let descriptor = match &row.descriptor {
        Some(descriptor) if &descriptor.target == target => descriptor.clone(),
        Some(_) => return Err(descriptor_mismatch()),
        None => {
            return deletion_or_acknowledged_unavailable(
                BackupUnavailableReason::MissingScheduledTaskDescriptor,
                acknowledged_no_backup,
                expected,
            );
        }
    };
    Ok(captured_core(
        action,
        snapshot.revision,
        DangerousTarget::ScheduledTask(target.clone()),
        PriorState::ScheduledTaskDescriptor {
            descriptor: descriptor.clone(),
        },
        RestoreAdvice::RestoreScheduledTaskFromBackup {
            descriptor: descriptor.clone(),
        },
        RollbackStep::RestoreScheduledTaskFromBackup { descriptor },
        expected,
    ))
}

fn operation_for(action: &DangerousAction) -> DangerousOperation {
    match action {
        DangerousAction::ServiceRestart { target } => DangerousOperation::ServiceRestart {
            target: target.clone(),
        },
        DangerousAction::ServiceSetStartupType {
            target,
            startup_type,
        } => DangerousOperation::ServiceSetStartupType {
            target: target.clone(),
            startup_type: *startup_type,
        },
        DangerousAction::ServiceSetRecoveryPolicy { target, policy } => {
            DangerousOperation::ServiceSetRecoveryPolicy {
                target: target.clone(),
                policy: policy.clone(),
            }
        }
        DangerousAction::ServiceDelete { target } => DangerousOperation::ServiceDelete {
            target: target.clone(),
        },
        DangerousAction::StartupItemDelete { target } => DangerousOperation::StartupItemDelete {
            target: target.clone(),
        },
        DangerousAction::StartupItemMarkInvalidated { target, marker } => {
            DangerousOperation::StartupItemMarkInvalidated {
                target: target.clone(),
                marker: *marker,
            }
        }
        DangerousAction::ScheduledTaskDisable { target } => {
            DangerousOperation::ScheduledTaskDisable {
                target: target.clone(),
            }
        }
        DangerousAction::ScheduledTaskDelete { target } => {
            DangerousOperation::ScheduledTaskDelete {
                target: target.clone(),
            }
        }
    }
}

impl DangerousActionSnapshot {
    /// Validate and plan one dangerous action without executing anything.
    ///
    /// Checks identity/payload validation, platform matrix, typed permission
    /// gate, explicit typed confirmation bound to action+target+revision,
    /// second confirmation for irreversible delete, bounded audit metadata,
    /// exact-row lookup (never display name), observed evidence state, and
    /// required backup capture. All failures fail closed.
    pub fn plan_action(
        &self,
        request: &DangerousActionRequest,
    ) -> Result<DangerousActionPlan, DangerousActionError> {
        validate_action(&request.action, self.platform)?;
        let kind = request.action.kind();
        let permission =
            evaluate_permission_gate(self.platform, &request.action, request.permission);
        let privilege_requirement = match &permission {
            PermissionGateOutcome::Allowed { requirement } => *requirement,
            PermissionGateOutcome::PrivilegeRequired { platform, .. } => {
                return Err(DangerousActionError::PrivilegeRequired {
                    platform: *platform,
                    kind,
                });
            }
            PermissionGateOutcome::PermissionDenied { platform, .. } => {
                return Err(DangerousActionError::PermissionDenied {
                    platform: *platform,
                    kind,
                });
            }
            PermissionGateOutcome::Unsupported { platform, .. } => {
                return Err(DangerousActionError::PlatformUnsupported {
                    platform: *platform,
                    kind,
                });
            }
        };
        let confirmation = validate_confirmation(
            &request.action,
            self.revision,
            request.confirmation.as_ref(),
        )?;
        request.audit.validate()?;
        let acknowledged_no_backup = confirmation.acknowledged_no_backup;

        let core = match &request.action {
            DangerousAction::ServiceRestart { target } => plan_service_restart(self, target)?,
            DangerousAction::ServiceSetStartupType {
                target,
                startup_type,
            } => plan_service_startup_type(self, &request.action, target, *startup_type)?,
            DangerousAction::ServiceSetRecoveryPolicy { target, policy } => {
                plan_service_recovery_policy(self, &request.action, target, policy)?
            }
            DangerousAction::ServiceDelete { target } => {
                plan_service_delete(self, &request.action, target, acknowledged_no_backup)?
            }
            DangerousAction::StartupItemDelete { target } => {
                plan_startup_delete(self, &request.action, target, acknowledged_no_backup)?
            }
            DangerousAction::StartupItemMarkInvalidated { target, marker } => {
                plan_startup_mark(self, &request.action, target, *marker)?
            }
            DangerousAction::ScheduledTaskDisable { target } => {
                plan_scheduled_task_disable(self, &request.action, target)?
            }
            DangerousAction::ScheduledTaskDelete { target } => {
                plan_scheduled_task_delete(self, &request.action, target, acknowledged_no_backup)?
            }
        };

        let target = request.action.target();
        let steps = vec![
            DangerousActionStep {
                index: 0,
                operation: DangerousOperation::VerifyTargetIdentity {
                    target: target.clone(),
                    snapshot_revision: self.revision,
                },
            },
            DangerousActionStep {
                index: 1,
                operation: operation_for(&request.action),
            },
            DangerousActionStep {
                index: 2,
                operation: DangerousOperation::VerifyPostState,
            },
        ];
        let confirmation_level = if kind.is_irreversible() {
            ConfirmationLevel::Double
        } else {
            ConfirmationLevel::Single
        };
        Ok(DangerousActionPlan {
            action: request.action.clone(),
            kind,
            target,
            platform: self.platform,
            permission,
            privilege_requirement,
            confirmation,
            snapshot_revision: self.revision,
            confirmation_level,
            backup: core.backup,
            restore_advice: core.restore_advice,
            rollback: core.rollback,
            steps,
            expected_post_state: core.expected_post_state,
            audit: request.audit.clone(),
        })
    }
}
