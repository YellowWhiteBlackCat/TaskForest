//! Explicit, observed-receipt rollback evaluation for dangerous actions.
//!
//! A rollback is never automatic and never claimed restored unless the
//! adapter returns a matching observed prior-state receipt.

use serde::{Deserialize, Serialize};

use super::audit::{DangerousActionAuditEntry, DangerousAuditOutcome};
use super::backup::RollbackAvailability;
use super::confirmation::DangerousConfirmationToken;
use super::model::{DangerousAction, DangerousStepFailure, PriorState, RollbackFailure};
use super::plan::DangerousActionPlan;

/// Caller-supplied explicit rollback confirmation bound to the original
/// action and snapshot revision.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackConfirmation {
    pub confirmed: bool,
    #[serde(default)]
    pub token: DangerousConfirmationToken,
}

impl RollbackConfirmation {
    /// Build an explicitly confirmed rollback token for one plan action.
    #[must_use]
    pub fn confirmed_for(action: &DangerousAction, snapshot_revision: u64) -> Self {
        Self {
            confirmed: true,
            token: DangerousConfirmationToken::for_rollback(action, snapshot_revision),
        }
    }
}

/// Adapter-observed rollback result. Without an observed state, restoration
/// cannot be claimed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackReceipt {
    #[serde(default)]
    pub observed_state: Option<PriorState>,
    #[serde(default)]
    pub failure: Option<DangerousStepFailure>,
}

/// Typed rollback outcome. `Restored` requires exact observed prior state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rollback_outcome", rename_all = "snake_case")]
pub enum RollbackOutcome {
    Restored { observed: PriorState },
    Failed { failure: RollbackFailure },
}

/// Rollback evaluation record with its own audit entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousRollbackRecord {
    pub outcome: RollbackOutcome,
    pub audit: DangerousActionAuditEntry,
}

fn failed(
    plan: &DangerousActionPlan,
    at_ms: u64,
    failure: RollbackFailure,
) -> DangerousRollbackRecord {
    DangerousRollbackRecord {
        audit: plan.audit_entry(
            at_ms,
            DangerousAuditOutcome::RollbackFailed {
                failure: failure.clone(),
            },
        ),
        outcome: RollbackOutcome::Failed { failure },
    }
}

/// Evaluate an explicitly confirmed rollback against an observed receipt.
///
/// Fails closed when no rollback plan exists, confirmation/token is missing
/// or mismatched, the adapter reported a failure, the restored state was not
/// observed, or the observed state differs from the captured prior state.
pub fn evaluate_rollback(
    plan: &DangerousActionPlan,
    confirmation: &RollbackConfirmation,
    receipt: &RollbackReceipt,
    at_ms: u64,
) -> DangerousRollbackRecord {
    let RollbackAvailability::Available {
        plan: rollback_plan,
    } = &plan.rollback
    else {
        return failed(plan, at_ms, RollbackFailure::RollbackUnavailable);
    };
    if !confirmation.confirmed {
        return failed(plan, at_ms, RollbackFailure::ConfirmationRequired);
    }
    let expected_token =
        DangerousConfirmationToken::for_rollback(&plan.action, plan.snapshot_revision);
    if confirmation.token != expected_token {
        return failed(plan, at_ms, RollbackFailure::ConfirmationTokenMismatch);
    }
    if let Some(failure) = &receipt.failure {
        return failed(
            plan,
            at_ms,
            RollbackFailure::StepFailed {
                failure: failure.clone(),
            },
        );
    }
    match &receipt.observed_state {
        Some(observed) if *observed == rollback_plan.expected_prior_state => {
            let audit = plan.audit_entry(at_ms, DangerousAuditOutcome::RollbackRestored);
            DangerousRollbackRecord {
                outcome: RollbackOutcome::Restored {
                    observed: observed.clone(),
                },
                audit,
            }
        }
        Some(actual) => failed(
            plan,
            at_ms,
            RollbackFailure::RestoredStateMismatch {
                expected: rollback_plan.expected_prior_state.clone(),
                actual: actual.clone(),
            },
        ),
        None => failed(plan, at_ms, RollbackFailure::RestoredStateNotObserved),
    }
}
