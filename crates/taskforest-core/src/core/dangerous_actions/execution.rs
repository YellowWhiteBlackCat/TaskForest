//! Observed-receipt execution evaluation for dangerous actions.
//!
//! Success requires the post-state verification step to observe the exact
//! expected state; partial application and missing/mismatched observations are
//! surfaced as typed failures and nothing is auto-rolled-back or reinstalled.

use serde::{Deserialize, Serialize};

use super::audit::{DangerousActionAuditEntry, DangerousAuditOutcome};
use super::model::{DangerousStepFailure, ObservedState};
use super::plan::{DangerousActionPlan, DangerousOperation};

/// Adapter-returned outcome for one planned step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step_outcome", rename_all = "snake_case")]
pub enum DangerousStepOutcome {
    Succeeded {
        #[serde(default)]
        observed: Option<ObservedState>,
    },
    Failed {
        failure: DangerousStepFailure,
    },
    Cancelled,
}

/// Adapter-returned receipt for one step index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousStepReceipt {
    pub step_index: u32,
    pub outcome: DangerousStepOutcome,
}

/// Evaluated per-step result; `None` means the step was not run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousStepResult {
    pub step_index: u32,
    pub outcome: Option<DangerousStepOutcome>,
}

/// Typed overall execution outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "execution_outcome", rename_all = "snake_case")]
pub enum DangerousExecutionOutcome {
    Succeeded,
    PartiallyApplied {
        completed_steps: u32,
        failed_step: u32,
        failure: DangerousStepFailure,
    },
    Failed {
        failed_step: u32,
        failure: DangerousStepFailure,
    },
    Cancelled {
        at_step: u32,
        completed_steps: u32,
    },
}

/// Evaluated execution record for one target, with audit visible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousExecutionRecord {
    pub outcome: DangerousExecutionOutcome,
    pub steps: Vec<DangerousStepResult>,
    pub audit: DangerousActionAuditEntry,
}

fn audit_outcome_for_execution(outcome: &DangerousExecutionOutcome) -> DangerousAuditOutcome {
    match outcome {
        DangerousExecutionOutcome::Succeeded => DangerousAuditOutcome::Succeeded,
        DangerousExecutionOutcome::PartiallyApplied {
            completed_steps,
            failed_step,
            failure,
        } => DangerousAuditOutcome::PartiallyApplied {
            completed_steps: *completed_steps,
            failed_step: *failed_step,
            failure: failure.clone(),
        },
        DangerousExecutionOutcome::Failed {
            failed_step,
            failure,
        } => DangerousAuditOutcome::Failed {
            failed_step: *failed_step,
            failure: failure.clone(),
        },
        DangerousExecutionOutcome::Cancelled {
            at_step,
            completed_steps,
        } => DangerousAuditOutcome::Cancelled {
            at_step: *at_step,
            completed_steps: *completed_steps,
        },
    }
}

/// Evaluate adapter step receipts against a plan without executing anything.
///
/// The post-state step must return `Some(ObservedState)` equal to the plan's
/// expected state; missing or mismatched observations are typed failures.
/// Partial application (mutation succeeded, verification failed) is surfaced
/// as `PartiallyApplied`. Nothing is auto-rolled-back or auto-reinstalled.
pub fn evaluate_execution(
    plan: &DangerousActionPlan,
    receipts: &[DangerousStepReceipt],
    at_ms: u64,
) -> DangerousExecutionRecord {
    let mut results = Vec::with_capacity(plan.steps.len());
    let mut completed_steps = 0_u32;
    let mut mutation_applied = false;
    let mut failure: Option<(u32, DangerousStepFailure)> = None;
    let mut cancelled: Option<(u32, u32)> = None;
    let mut stopped = false;

    for step in &plan.steps {
        if stopped {
            results.push(DangerousStepResult {
                step_index: step.index,
                outcome: None,
            });
            continue;
        }
        let receipt = receipts
            .iter()
            .find(|receipt| receipt.step_index == step.index);
        let Some(receipt) = receipt else {
            results.push(DangerousStepResult {
                step_index: step.index,
                outcome: None,
            });
            failure = Some((step.index, DangerousStepFailure::MissingReceipt));
            stopped = true;
            continue;
        };
        match &receipt.outcome {
            DangerousStepOutcome::Succeeded { observed } => {
                let mut step_failure = None;
                if matches!(step.operation, DangerousOperation::VerifyPostState) {
                    match observed {
                        Some(actual) if *actual == plan.expected_post_state => {}
                        Some(_) => {
                            step_failure = Some(DangerousStepFailure::PostStateMismatch);
                        }
                        None => {
                            step_failure = Some(DangerousStepFailure::PostStateUnobserved);
                        }
                    }
                }
                if let Some(failed) = step_failure {
                    results.push(DangerousStepResult {
                        step_index: step.index,
                        outcome: Some(DangerousStepOutcome::Failed {
                            failure: failed.clone(),
                        }),
                    });
                    failure = Some((step.index, failed));
                    stopped = true;
                } else {
                    completed_steps += 1;
                    if step.operation.is_apply_mutation() {
                        mutation_applied = true;
                    }
                    results.push(DangerousStepResult {
                        step_index: step.index,
                        outcome: Some(receipt.outcome.clone()),
                    });
                }
            }
            DangerousStepOutcome::Failed {
                failure: step_failure,
            } => {
                results.push(DangerousStepResult {
                    step_index: step.index,
                    outcome: Some(receipt.outcome.clone()),
                });
                failure = Some((step.index, step_failure.clone()));
                stopped = true;
            }
            DangerousStepOutcome::Cancelled => {
                results.push(DangerousStepResult {
                    step_index: step.index,
                    outcome: Some(receipt.outcome.clone()),
                });
                cancelled = Some((step.index, completed_steps));
                stopped = true;
            }
        }
    }

    let outcome = if let Some((at_step, completed)) = cancelled {
        DangerousExecutionOutcome::Cancelled {
            at_step,
            completed_steps: completed,
        }
    } else if let Some((failed_step, failure)) = failure {
        if mutation_applied {
            DangerousExecutionOutcome::PartiallyApplied {
                completed_steps,
                failed_step,
                failure,
            }
        } else {
            DangerousExecutionOutcome::Failed {
                failed_step,
                failure,
            }
        }
    } else {
        DangerousExecutionOutcome::Succeeded
    };
    let audit = plan.audit_entry(at_ms, audit_outcome_for_execution(&outcome));
    DangerousExecutionRecord {
        outcome,
        steps: results,
        audit,
    }
}
