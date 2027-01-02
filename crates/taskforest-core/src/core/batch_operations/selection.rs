//! Exact process multi-selection, deduplication and stale-target detection.

use serde::{Deserialize, Serialize};

use super::query::{ProcessRowKind, ProcessRowSnapshot};
use crate::core::process::{FrozenProcessIdentity, ProcessLiveKey};

pub const MAX_BATCH_SELECTION: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessSelection {
    identities: Vec<ProcessLiveKey>,
    duplicates_removed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProcessSelectionError {
    EmptySelection,
    TooManyTargets { count: usize, maximum: usize },
    RowIndexOutOfBounds { index: usize, row_count: usize },
    GroupOrRootRowNotActionable { pid: u32, row_kind: ProcessRowKind },
    MissingIdentity { pid: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SelectionTargetIssue {
    MissingProcess {
        selected: ProcessLiveKey,
    },
    StaleIdentity {
        selected: ProcessLiveKey,
        observed: Vec<ProcessLiveKey>,
    },
    AmbiguousSnapshot {
        selected: ProcessLiveKey,
        matching_rows: usize,
    },
}

impl ProcessSelection {
    pub fn from_identities(
        identities: impl IntoIterator<Item = ProcessLiveKey>,
    ) -> Result<Self, ProcessSelectionError> {
        let mut all: Vec<ProcessLiveKey> = identities.into_iter().collect();
        if all.is_empty() {
            return Err(ProcessSelectionError::EmptySelection);
        }
        if all.len() > MAX_BATCH_SELECTION {
            return Err(ProcessSelectionError::TooManyTargets {
                count: all.len(),
                maximum: MAX_BATCH_SELECTION,
            });
        }
        all.sort_unstable();
        let before = all.len();
        all.dedup();
        Ok(Self {
            duplicates_removed: before - all.len(),
            identities: all,
        })
    }

    pub fn from_rows(
        rows: &[ProcessRowSnapshot],
        selected_indices: &[usize],
    ) -> Result<Self, ProcessSelectionError> {
        let mut identities = Vec::with_capacity(selected_indices.len());
        for &index in selected_indices {
            let Some(row) = rows.get(index) else {
                return Err(ProcessSelectionError::RowIndexOutOfBounds {
                    index,
                    row_count: rows.len(),
                });
            };
            if row.row_kind != ProcessRowKind::Process {
                return Err(ProcessSelectionError::GroupOrRootRowNotActionable {
                    pid: row.pid,
                    row_kind: row.row_kind,
                });
            }
            let Some(identity) = row.identity else {
                return Err(ProcessSelectionError::MissingIdentity { pid: row.pid });
            };
            identities.push(identity);
        }
        Self::from_identities(identities)
    }

    pub fn identities(&self) -> &[ProcessLiveKey] {
        &self.identities
    }

    pub fn duplicates_removed(&self) -> usize {
        self.duplicates_removed
    }

    pub fn reconcile(
        &self,
        rows: &[ProcessRowSnapshot],
    ) -> Result<Vec<FrozenProcessIdentity>, Vec<SelectionTargetIssue>> {
        let mut resolved = Vec::new();
        let mut issues = Vec::new();
        for &selected in &self.identities {
            let exact: Vec<&ProcessRowSnapshot> = rows
                .iter()
                .filter(|row| {
                    row.row_kind == ProcessRowKind::Process
                        && row.pid == selected.pid()
                        && row.identity == Some(selected)
                })
                .collect();
            if exact.len() == 1 {
                let row = exact[0];
                match FrozenProcessIdentity::from_authoritative_parts(
                    row.pid,
                    row.name.clone(),
                    row.start_time_secs,
                    selected.start_token(),
                ) {
                    Some(identity) => resolved.push(identity),
                    None => issues.push(SelectionTargetIssue::MissingProcess { selected }),
                }
                continue;
            }
            if exact.len() > 1 {
                issues.push(SelectionTargetIssue::AmbiguousSnapshot {
                    selected,
                    matching_rows: exact.len(),
                });
                continue;
            }
            let mut observed: Vec<ProcessLiveKey> = rows
                .iter()
                .filter(|row| row.row_kind == ProcessRowKind::Process && row.pid == selected.pid())
                .filter_map(|row| row.identity)
                .collect();
            if observed.is_empty() {
                issues.push(SelectionTargetIssue::MissingProcess { selected });
            } else {
                observed.sort_unstable();
                observed.dedup();
                issues.push(SelectionTargetIssue::StaleIdentity { selected, observed });
            }
        }
        if issues.is_empty() {
            Ok(resolved)
        } else {
            Err(issues)
        }
    }
}
