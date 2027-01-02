//! Multi-selection batch action requests, approval, rollback and outcomes.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::query::{ProcessRowKind, ProcessRowSnapshot};
use super::selection::{ProcessSelection, SelectionTargetIssue};
use super::topology::{
    CoreSelectionError, CpuCoreMask, CpuTopologyError, ObservedCpuTopology, validate_affinity_mask,
};
use crate::core::FailureKind;
use crate::core::process::{FrozenProcessIdentity, PriorityTier, ProcessLiveKey, ProcessSignal};

pub const MAX_BATCH_AUDIT_TEXT_CHARS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchPlatform {
    Linux,
    Windows,
    MacOs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchActionKind {
    Signal,
    Priority,
    Affinity,
    Freeze,
    Thaw,
    EndTree,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum BatchAction {
    Signal(ProcessSignal),
    SetPriority(PriorityTier),
    SetAffinity(CpuCoreMask),
    Freeze,
    Thaw,
    EndTree,
}

impl BatchAction {
    pub const fn kind(&self) -> BatchActionKind {
        match self {
            Self::Signal(_) => BatchActionKind::Signal,
            Self::SetPriority(_) => BatchActionKind::Priority,
            Self::SetAffinity(_) => BatchActionKind::Affinity,
            Self::Freeze => BatchActionKind::Freeze,
            Self::Thaw => BatchActionKind::Thaw,
            Self::EndTree => BatchActionKind::EndTree,
        }
    }
}

pub fn batch_action_supported(platform: BatchPlatform, action: &BatchAction) -> bool {
    !matches!(
        (platform, action),
        (BatchPlatform::MacOs, BatchAction::SetAffinity(_))
            | (
                BatchPlatform::Windows,
                BatchAction::Signal(
                    ProcessSignal::Stop
                        | ProcessSignal::Continue
                        | ProcessSignal::Hangup
                        | ProcessSignal::Interrupt
                        | ProcessSignal::User1
                        | ProcessSignal::User2,
                ),
            )
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchAuditField {
    RequestId,
    RequestedBy,
    Reason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchAudit {
    pub request_id: String,
    pub requested_by: String,
    pub requested_at_ms: u64,
    pub reason: Option<String>,
}

impl BatchAudit {
    pub fn new(
        request_id: impl Into<String>,
        requested_by: impl Into<String>,
        requested_at_ms: u64,
    ) -> Self {
        Self {
            request_id: request_id.into(),
            requested_by: requested_by.into(),
            requested_at_ms,
            reason: None,
        }
    }

    pub fn validate(&self) -> Result<(), BatchAuditField> {
        for (text, field) in [
            (self.request_id.as_str(), BatchAuditField::RequestId),
            (self.requested_by.as_str(), BatchAuditField::RequestedBy),
        ] {
            if text.trim().is_empty() || text.trim().chars().count() > MAX_BATCH_AUDIT_TEXT_CHARS {
                return Err(field);
            }
        }
        if let Some(reason) = &self.reason
            && (reason.trim().is_empty()
                || reason.trim().chars().count() > MAX_BATCH_AUDIT_TEXT_CHARS)
        {
            return Err(BatchAuditField::Reason);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchActionConfirmation {
    pub confirmed: bool,
    pub action: BatchAction,
    pub targets: Vec<ProcessLiveKey>,
}

impl BatchActionConfirmation {
    pub fn confirmed(action: &BatchAction, selection: &ProcessSelection) -> Self {
        Self {
            confirmed: true,
            action: action.clone(),
            targets: selection.identities().to_vec(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchApproval {
    pub confirmation: BatchActionConfirmation,
    pub audit: BatchAudit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BatchSkipReason {
    PlatformUnsupported {
        platform: BatchPlatform,
        action_kind: BatchActionKind,
    },
    AlreadyInDesiredState,
    PreviousStateUnobserved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BatchRollback {
    RestorePriority { previous_nice: i32 },
    RestoreAffinity { previous_cores: Vec<u32> },
    RestoreFrozenState { was_frozen: bool },
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BatchTargetState {
    Actionable { rollback: BatchRollback },
    Skipped { reason: BatchSkipReason },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchTargetPlan {
    pub identity: FrozenProcessIdentity,
    pub state: BatchTargetState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchActionPlan {
    pub platform: BatchPlatform,
    pub action: BatchAction,
    pub audit: BatchAudit,
    pub confirmation: BatchActionConfirmation,
    pub frozen_targets: Vec<FrozenProcessIdentity>,
    pub entries: Vec<BatchTargetPlan>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BatchPlanError {
    ConfirmationRequired,
    ConfirmationActionMismatch,
    ConfirmationTargetsMismatch,
    InvalidAuditField { field: BatchAuditField },
    SelectionInvalid { issues: Vec<SelectionTargetIssue> },
    CoreSelection { error: CoreSelectionError },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BatchTargetOutcome {
    Applied,
    Failed { failure: FailureKind },
    Skipped { reason: BatchSkipReason },
    IdentityChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchAuditRecord {
    pub at_ms: u64,
    pub request_id: String,
    pub identity: FrozenProcessIdentity,
    pub outcome: BatchTargetOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchExecutionReport {
    pub outcomes: Vec<(FrozenProcessIdentity, BatchTargetOutcome)>,
    pub audit: Vec<BatchAuditRecord>,
    pub rollback: Vec<(FrozenProcessIdentity, BatchRollback)>,
    pub partial_failure: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BatchOutcomeError {
    DuplicateOutcome { target: ProcessLiveKey },
    UnexpectedTarget { target: ProcessLiveKey },
    MissingOutcome { target: ProcessLiveKey },
    OutcomeForSkippedTarget { target: ProcessLiveKey },
    InvalidTargetIdentity,
}

impl BatchActionPlan {
    pub fn build(
        platform: BatchPlatform,
        selection: &ProcessSelection,
        rows: &[ProcessRowSnapshot],
        action: BatchAction,
        topology: Option<&ObservedCpuTopology>,
        approval: &BatchApproval,
    ) -> Result<Self, BatchPlanError> {
        approval
            .audit
            .validate()
            .map_err(|field| BatchPlanError::InvalidAuditField { field })?;
        if !approval.confirmation.confirmed {
            return Err(BatchPlanError::ConfirmationRequired);
        }
        if approval.confirmation.action != action {
            return Err(BatchPlanError::ConfirmationActionMismatch);
        }
        if approval.confirmation.targets != selection.identities() {
            return Err(BatchPlanError::ConfirmationTargetsMismatch);
        }
        let frozen = selection
            .reconcile(rows)
            .map_err(|issues| BatchPlanError::SelectionInvalid { issues })?;
        let supported = batch_action_supported(platform, &action);
        if supported && let BatchAction::SetAffinity(mask) = &action {
            let Some(topology) = topology else {
                return Err(BatchPlanError::CoreSelection {
                    error: CoreSelectionError::Topology {
                        error: CpuTopologyError::NotObserved,
                    },
                });
            };
            validate_affinity_mask(topology, platform, mask)
                .map_err(|error| BatchPlanError::CoreSelection { error })?;
        }
        let mut entries = Vec::with_capacity(frozen.len());
        for identity in &frozen {
            let key = identity.live_key();
            let row = key.and_then(|key| {
                rows.iter().find(|row| {
                    row.row_kind == ProcessRowKind::Process && row.identity == Some(key)
                })
            });
            entries.push(BatchTargetPlan {
                identity: identity.clone(),
                state: plan_target_state(platform, supported, &action, row),
            });
        }
        Ok(Self {
            platform,
            action,
            audit: approval.audit.clone(),
            confirmation: approval.confirmation.clone(),
            frozen_targets: frozen,
            entries,
        })
    }

    pub fn record_outcomes(
        &self,
        at_ms: u64,
        outcomes: impl IntoIterator<Item = (ProcessLiveKey, BatchTargetOutcome)>,
    ) -> Result<BatchExecutionReport, BatchOutcomeError> {
        let mut submitted = BTreeMap::new();
        for (target, outcome) in outcomes {
            if submitted.insert(target, outcome).is_some() {
                return Err(BatchOutcomeError::DuplicateOutcome { target });
            }
        }
        let known: BTreeSet<ProcessLiveKey> = self
            .entries
            .iter()
            .filter_map(|entry| entry.identity.live_key())
            .collect();
        if let Some((&target, _)) = submitted.iter().find(|(target, _)| !known.contains(target)) {
            return Err(BatchOutcomeError::UnexpectedTarget { target });
        }
        let mut report = BatchExecutionReport {
            outcomes: Vec::with_capacity(self.entries.len()),
            audit: Vec::with_capacity(self.entries.len()),
            rollback: Vec::new(),
            partial_failure: false,
        };
        let mut applied = 0;
        let mut failed = 0;
        for entry in &self.entries {
            let target = entry
                .identity
                .live_key()
                .ok_or(BatchOutcomeError::InvalidTargetIdentity)?;
            let outcome = match &entry.state {
                BatchTargetState::Skipped { reason } => {
                    if submitted.contains_key(&target) {
                        return Err(BatchOutcomeError::OutcomeForSkippedTarget { target });
                    }
                    BatchTargetOutcome::Skipped {
                        reason: reason.clone(),
                    }
                }
                BatchTargetState::Actionable { rollback } => {
                    let outcome = submitted
                        .remove(&target)
                        .ok_or(BatchOutcomeError::MissingOutcome { target })?;
                    if outcome == BatchTargetOutcome::Applied
                        && *rollback != BatchRollback::Unavailable
                    {
                        report
                            .rollback
                            .push((entry.identity.clone(), rollback.clone()));
                    }
                    outcome
                }
            };
            match &outcome {
                BatchTargetOutcome::Applied => applied += 1,
                BatchTargetOutcome::Failed { .. } | BatchTargetOutcome::IdentityChanged => {
                    failed += 1;
                }
                BatchTargetOutcome::Skipped { .. } => {}
            }
            report.audit.push(BatchAuditRecord {
                at_ms,
                request_id: self.audit.request_id.clone(),
                identity: entry.identity.clone(),
                outcome: outcome.clone(),
            });
            report.outcomes.push((entry.identity.clone(), outcome));
        }
        report.partial_failure = applied > 0 && (failed > 0 || self.entries.len() > applied);
        Ok(report)
    }
}

fn plan_target_state(
    platform: BatchPlatform,
    supported: bool,
    action: &BatchAction,
    row: Option<&ProcessRowSnapshot>,
) -> BatchTargetState {
    if !supported {
        return BatchTargetState::Skipped {
            reason: BatchSkipReason::PlatformUnsupported {
                platform,
                action_kind: action.kind(),
            },
        };
    }
    let Some(row) = row else {
        return BatchTargetState::Skipped {
            reason: BatchSkipReason::PreviousStateUnobserved,
        };
    };
    match action {
        BatchAction::Signal(_) | BatchAction::EndTree => BatchTargetState::Actionable {
            rollback: BatchRollback::Unavailable,
        },
        BatchAction::SetPriority(tier) => {
            if row.nice == Some(tier.canonical_nice()) {
                BatchTargetState::Skipped {
                    reason: BatchSkipReason::AlreadyInDesiredState,
                }
            } else {
                BatchTargetState::Actionable {
                    rollback: row
                        .nice
                        .map_or(BatchRollback::Unavailable, |previous_nice| {
                            BatchRollback::RestorePriority { previous_nice }
                        }),
                }
            }
        }
        BatchAction::SetAffinity(mask) => {
            let already_affine = row.affinity_cores.as_deref().is_some_and(|cores| {
                cores.len() == mask.cores().len()
                    && cores
                        .iter()
                        .zip(mask.cores())
                        .all(|(&observed, &wanted)| u32::try_from(wanted).ok() == Some(observed))
            });
            if already_affine {
                BatchTargetState::Skipped {
                    reason: BatchSkipReason::AlreadyInDesiredState,
                }
            } else {
                BatchTargetState::Actionable {
                    rollback: row
                        .affinity_cores
                        .clone()
                        .map_or(BatchRollback::Unavailable, |previous_cores| {
                            BatchRollback::RestoreAffinity { previous_cores }
                        }),
                }
            }
        }
        BatchAction::Freeze => match row.frozen {
            Some(true) => BatchTargetState::Skipped {
                reason: BatchSkipReason::AlreadyInDesiredState,
            },
            Some(false) => BatchTargetState::Actionable {
                rollback: BatchRollback::RestoreFrozenState { was_frozen: false },
            },
            None => BatchTargetState::Skipped {
                reason: BatchSkipReason::PreviousStateUnobserved,
            },
        },
        BatchAction::Thaw => match row.frozen {
            Some(false) => BatchTargetState::Skipped {
                reason: BatchSkipReason::AlreadyInDesiredState,
            },
            Some(true) => BatchTargetState::Actionable {
                rollback: BatchRollback::RestoreFrozenState { was_frozen: true },
            },
            None => BatchTargetState::Skipped {
                reason: BatchSkipReason::PreviousStateUnobserved,
            },
        },
    }
}
