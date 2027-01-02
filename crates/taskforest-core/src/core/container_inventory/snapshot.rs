//! Source outcomes and bounded, deterministically ordered inventory snapshots.
//!
//! A source reports exactly one typed outcome: an observed list (possibly
//! empty), a partial list with typed failure, or a typed unavailable/malformed
//! state. Failed sources contribute no rows and never fold into an observed
//! empty list. Snapshot assembly sorts sources and rows deterministically and
//! enforces hard row/source ceilings.

use serde::{Deserialize, Serialize};

use crate::core::failure::FailureKind;
use crate::core::process::container::ContainerRuntime;

use super::model::{
    ContainerInventoryEntry, MAX_CONTAINER_INVENTORY_ROWS, MAX_CONTAINER_SOURCES, runtime_sort_rank,
};

/// Outcome of one runtime source list attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "status", content = "failure", rename_all = "snake_case")]
pub enum ContainerSourceOutcome {
    ObservedEmpty,
    Observed,
    Partial(FailureKind),
    DaemonUnavailable,
    PermissionDenied,
    RuntimeAbsent,
    Unsupported,
    Malformed,
}

impl ContainerSourceOutcome {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::ObservedEmpty => "observed_empty",
            Self::Observed => "observed",
            Self::Partial(_) => "partial",
            Self::DaemonUnavailable => "daemon_unavailable",
            Self::PermissionDenied => "permission_denied",
            Self::RuntimeAbsent => "runtime_absent",
            Self::Unsupported => "unsupported",
            Self::Malformed => "malformed",
        }
    }

    #[must_use]
    pub const fn is_success(self) -> bool {
        matches!(self, Self::Observed | Self::ObservedEmpty)
    }

    #[must_use]
    pub const fn failure_kind(self) -> Option<FailureKind> {
        match self {
            Self::Observed | Self::ObservedEmpty => None,
            Self::Partial(failure) => Some(failure),
            Self::DaemonUnavailable => Some(FailureKind::TemporarilyUnavailable),
            Self::PermissionDenied => Some(FailureKind::PermissionDenied),
            Self::RuntimeAbsent => Some(FailureKind::MissingDependency),
            Self::Unsupported => Some(FailureKind::Unsupported),
            Self::Malformed => Some(FailureKind::ProviderFault),
        }
    }
}

/// One runtime source snapshot: its typed outcome plus any rows it observed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerSourceSnapshot {
    pub runtime: ContainerRuntime,
    pub outcome: ContainerSourceOutcome,
    #[serde(default)]
    pub containers: Vec<ContainerInventoryEntry>,
}

impl ContainerSourceSnapshot {
    /// A source that answered with a complete list (possibly empty).
    #[must_use]
    pub fn observed(runtime: ContainerRuntime, containers: Vec<ContainerInventoryEntry>) -> Self {
        let containers = sorted_entries(containers);
        let outcome = if containers.is_empty() {
            ContainerSourceOutcome::ObservedEmpty
        } else {
            ContainerSourceOutcome::Observed
        };
        Self {
            runtime,
            outcome,
            containers,
        }
    }

    /// A source that returned usable rows while some rows or fields failed.
    #[must_use]
    pub fn partial(
        runtime: ContainerRuntime,
        containers: Vec<ContainerInventoryEntry>,
        failure: FailureKind,
    ) -> Self {
        Self {
            runtime,
            outcome: ContainerSourceOutcome::Partial(failure),
            containers: sorted_entries(containers),
        }
    }

    #[must_use]
    pub fn daemon_unavailable(runtime: ContainerRuntime) -> Self {
        Self {
            runtime,
            outcome: ContainerSourceOutcome::DaemonUnavailable,
            containers: Vec::new(),
        }
    }

    #[must_use]
    pub fn permission_denied(runtime: ContainerRuntime) -> Self {
        Self {
            runtime,
            outcome: ContainerSourceOutcome::PermissionDenied,
            containers: Vec::new(),
        }
    }

    #[must_use]
    pub fn runtime_absent(runtime: ContainerRuntime) -> Self {
        Self {
            runtime,
            outcome: ContainerSourceOutcome::RuntimeAbsent,
            containers: Vec::new(),
        }
    }

    #[must_use]
    pub fn unsupported(runtime: ContainerRuntime) -> Self {
        Self {
            runtime,
            outcome: ContainerSourceOutcome::Unsupported,
            containers: Vec::new(),
        }
    }

    #[must_use]
    pub fn malformed(runtime: ContainerRuntime) -> Self {
        Self {
            runtime,
            outcome: ContainerSourceOutcome::Malformed,
            containers: Vec::new(),
        }
    }
}

fn sorted_entries(mut entries: Vec<ContainerInventoryEntry>) -> Vec<ContainerInventoryEntry> {
    entries.sort_by(|left, right| left.identity.cmp(&right.identity));
    entries
}

/// Combined typed outcome over every consulted runtime source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ContainerInventoryOutcome {
    ObservedEmpty,
    Observed {
        container_count: usize,
    },
    Partial {
        container_count: usize,
        failed_sources: usize,
    },
    DaemonUnavailable,
    PermissionDenied,
    RuntimeAbsent,
    Unsupported,
    Malformed,
}

impl ContainerInventoryOutcome {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::ObservedEmpty => "observed_empty",
            Self::Observed { .. } => "observed",
            Self::Partial { .. } => "partial",
            Self::DaemonUnavailable => "daemon_unavailable",
            Self::PermissionDenied => "permission_denied",
            Self::RuntimeAbsent => "runtime_absent",
            Self::Unsupported => "unsupported",
            Self::Malformed => "malformed",
        }
    }
}

/// Bounded, deterministically ordered container/sandbox inventory snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerInventorySnapshot {
    pub observed_at_ms: u64,
    #[serde(default)]
    pub sources: Vec<ContainerSourceSnapshot>,
    #[serde(default)]
    pub containers: Vec<ContainerInventoryEntry>,
    pub total_containers: usize,
    pub rows_truncated: bool,
}

impl ContainerInventorySnapshot {
    /// Assemble one bounded, deterministically ordered snapshot from typed
    /// runtime sources. Failed sources contribute no rows, and a failed source
    /// is never folded into an observed empty list.
    #[must_use]
    pub fn from_sources(observed_at_ms: u64, mut sources: Vec<ContainerSourceSnapshot>) -> Self {
        sources.sort_by_key(|source| runtime_sort_rank(source.runtime));
        sources.truncate(MAX_CONTAINER_SOURCES);
        let mut containers: Vec<ContainerInventoryEntry> = sources
            .iter()
            .flat_map(|source| source.containers.iter().cloned())
            .collect();
        containers.sort_by(|left, right| left.identity.cmp(&right.identity));
        let total_containers = containers.len();
        let rows_truncated = total_containers > MAX_CONTAINER_INVENTORY_ROWS;
        containers.truncate(MAX_CONTAINER_INVENTORY_ROWS);
        Self {
            observed_at_ms,
            sources,
            containers,
            total_containers,
            rows_truncated,
        }
    }

    /// Combined typed outcome over every consulted source.
    #[must_use]
    pub fn outcome(&self) -> ContainerInventoryOutcome {
        if self.sources.is_empty() {
            return ContainerInventoryOutcome::Unsupported;
        }
        let failed_sources = self
            .sources
            .iter()
            .filter(|source| !source.outcome.is_success())
            .count();
        let has_partial = self
            .sources
            .iter()
            .any(|source| matches!(source.outcome, ContainerSourceOutcome::Partial(_)));
        let has_success = self
            .sources
            .iter()
            .any(|source| source.outcome.is_success());
        if has_partial
            || (has_success && failed_sources > 0)
            || (failed_sources > 0 && self.total_containers > 0)
        {
            return ContainerInventoryOutcome::Partial {
                container_count: self.total_containers,
                failed_sources,
            };
        }
        if failed_sources == self.sources.len() {
            return self.dominant_failure_outcome();
        }
        if self.total_containers == 0 {
            ContainerInventoryOutcome::ObservedEmpty
        } else {
            ContainerInventoryOutcome::Observed {
                container_count: self.total_containers,
            }
        }
    }

    fn dominant_failure_outcome(&self) -> ContainerInventoryOutcome {
        let mut best: Option<(FailureKind, ContainerSourceOutcome)> = None;
        for source in &self.sources {
            if matches!(source.outcome, ContainerSourceOutcome::Partial(_)) {
                continue;
            }
            let Some(kind) = source.outcome.failure_kind() else {
                continue;
            };
            match best {
                None => best = Some((kind, source.outcome)),
                Some((current_kind, _)) if kind != current_kind => {
                    if kind.stronger(current_kind) == kind {
                        best = Some((kind, source.outcome));
                    }
                }
                Some(_) => {}
            }
        }
        match best.map(|(_, outcome)| outcome) {
            Some(ContainerSourceOutcome::DaemonUnavailable) => {
                ContainerInventoryOutcome::DaemonUnavailable
            }
            Some(ContainerSourceOutcome::PermissionDenied) => {
                ContainerInventoryOutcome::PermissionDenied
            }
            Some(ContainerSourceOutcome::RuntimeAbsent) => ContainerInventoryOutcome::RuntimeAbsent,
            Some(ContainerSourceOutcome::Malformed) => ContainerInventoryOutcome::Malformed,
            Some(ContainerSourceOutcome::Unsupported) => ContainerInventoryOutcome::Unsupported,
            Some(
                ContainerSourceOutcome::Partial(_)
                | ContainerSourceOutcome::Observed
                | ContainerSourceOutcome::ObservedEmpty,
            )
            | None => ContainerInventoryOutcome::Unsupported,
        }
    }

    /// Find the source report for one runtime family.
    #[must_use]
    pub fn source(&self, runtime: ContainerRuntime) -> Option<&ContainerSourceSnapshot> {
        self.sources.iter().find(|source| source.runtime == runtime)
    }

    /// Whether at least one bounded row is present.
    #[must_use]
    pub fn has_rows(&self) -> bool {
        !self.containers.is_empty()
    }
}
