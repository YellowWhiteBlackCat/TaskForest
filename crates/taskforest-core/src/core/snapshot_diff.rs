//! Pure full-system snapshot differentials over two recorded observations.
//!
//! The diff contrasts the process set by exact live identity, resource totals,
//! and the shared health score. A missing observation remains `None`; a
//! delta is computed only when both endpoints have a current value.

use std::collections::{BTreeMap, BTreeSet};

use crate::core::metrics::SystemSnapshot;
use crate::core::process::{ProcessItem, ProcessLiveKey};

/// Maximum process delta rows retained in one rendered diff. Counts still
/// report every added, removed, and changed process in the full comparison.
pub const MAX_SNAPSHOT_DIFF_PROCESS_ROWS: usize = 48;

/// One resource total compared between two snapshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SnapshotResourceMetric {
    CpuUsagePct,
    MemoryUsedBytes,
    SwapUsedBytes,
    ProcessCount,
    ThreadCount,
    HealthScore,
}

impl SnapshotResourceMetric {
    /// Stable display order for every resource row.
    pub const ALL: [Self; 6] = [
        Self::CpuUsagePct,
        Self::MemoryUsedBytes,
        Self::SwapUsedBytes,
        Self::ProcessCount,
        Self::ThreadCount,
        Self::HealthScore,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::CpuUsagePct => "cpu_usage_pct",
            Self::MemoryUsedBytes => "memory_used_bytes",
            Self::SwapUsedBytes => "swap_used_bytes",
            Self::ProcessCount => "process_count",
            Self::ThreadCount => "thread_count",
            Self::HealthScore => "health_score",
        }
    }

    /// Locale-catalog key owned by this vocabulary.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::CpuUsagePct => "snapshot_diff.cpu",
            Self::MemoryUsedBytes => "snapshot_diff.memory",
            Self::SwapUsedBytes => "snapshot_diff.swap",
            Self::ProcessCount => "snapshot_diff.processes",
            Self::ThreadCount => "snapshot_diff.threads",
            Self::HealthScore => "snapshot_diff.health",
        }
    }
}

/// One endpoint comparison for a resource total.
#[derive(Clone, Debug, PartialEq)]
pub struct SnapshotResourceDelta {
    pub metric: SnapshotResourceMetric,
    pub base: Option<f64>,
    pub target: Option<f64>,
    pub delta: Option<f64>,
}

/// How one process participated in a snapshot differential.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SnapshotProcessDeltaKind {
    Added,
    Removed,
    Changed,
}

impl SnapshotProcessDeltaKind {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Changed => "changed",
        }
    }

    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Added => "snapshot_diff.added",
            Self::Removed => "snapshot_diff.removed",
            Self::Changed => "snapshot_diff.changed",
        }
    }
}

/// One bounded process-set change row.
#[derive(Clone, Debug, PartialEq)]
pub struct SnapshotProcessDelta {
    pub kind: SnapshotProcessDeltaKind,
    pub pid: u32,
    pub name: String,
    pub base_cpu_pct: Option<f32>,
    pub target_cpu_pct: Option<f32>,
    pub base_memory_bytes: Option<u64>,
    pub target_memory_bytes: Option<u64>,
}

/// Complete differential between two recorded system snapshots.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemSnapshotDiff {
    pub base_timestamp_ms: u64,
    pub target_timestamp_ms: u64,
    pub added_processes: usize,
    pub removed_processes: usize,
    pub changed_processes: usize,
    pub process_rows: Vec<SnapshotProcessDelta>,
    pub resources: Vec<SnapshotResourceDelta>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum ProcessDiffKey {
    Live(ProcessLiveKey),
    PidOnly(u32),
}

fn process_key(process: &ProcessItem) -> ProcessDiffKey {
    process
        .current_live_key()
        .map_or(ProcessDiffKey::PidOnly(process.pid), ProcessDiffKey::Live)
}

fn resource_delta(
    metric: SnapshotResourceMetric,
    base: Option<f64>,
    target: Option<f64>,
) -> SnapshotResourceDelta {
    let delta = match (base, target) {
        (Some(base), Some(target)) if base.is_finite() && target.is_finite() => Some(target - base),
        _ => None,
    };
    SnapshotResourceDelta {
        metric,
        base,
        target,
        delta,
    }
}

fn resource_rows(base: &SystemSnapshot, target: &SystemSnapshot) -> Vec<SnapshotResourceDelta> {
    let base_health = base.health_score().map(|score| f64::from(score.score));
    let target_health = target.health_score().map(|score| f64::from(score.score));
    let values = [
        (
            SnapshotResourceMetric::CpuUsagePct,
            base.cpu.current_global_usage_pct().map(f64::from),
            target.cpu.current_global_usage_pct().map(f64::from),
        ),
        (
            SnapshotResourceMetric::MemoryUsedBytes,
            base.memory.current_used_bytes().map(|bytes| bytes as f64),
            target.memory.current_used_bytes().map(|bytes| bytes as f64),
        ),
        (
            SnapshotResourceMetric::SwapUsedBytes,
            base.memory
                .current_swap_used_bytes()
                .map(|bytes| bytes as f64),
            target
                .memory
                .current_swap_used_bytes()
                .map(|bytes| bytes as f64),
        ),
        (
            SnapshotResourceMetric::ProcessCount,
            Some(base.processes as f64),
            Some(target.processes as f64),
        ),
        (
            SnapshotResourceMetric::ThreadCount,
            base.threads.map(|threads| threads as f64),
            target.threads.map(|threads| threads as f64),
        ),
        (
            SnapshotResourceMetric::HealthScore,
            base_health,
            target_health,
        ),
    ];
    values
        .into_iter()
        .map(|(metric, base, target)| resource_delta(metric, base, target))
        .collect()
}

/// Compare two full system snapshots and their observed process sets.
#[must_use]
pub fn diff_system_snapshots(
    base: &SystemSnapshot,
    base_processes: &[ProcessItem],
    target: &SystemSnapshot,
    target_processes: &[ProcessItem],
) -> SystemSnapshotDiff {
    let mut base_by_key = BTreeMap::new();
    for process in base_processes {
        base_by_key.entry(process_key(process)).or_insert(process);
    }
    let mut target_by_key = BTreeMap::new();
    for process in target_processes {
        target_by_key.entry(process_key(process)).or_insert(process);
    }

    let keys: BTreeSet<ProcessDiffKey> = base_by_key
        .keys()
        .chain(target_by_key.keys())
        .copied()
        .collect();
    let mut added_processes = 0usize;
    let mut removed_processes = 0usize;
    let mut changed_processes = 0usize;
    let mut process_rows = Vec::new();
    for key in keys {
        let base_process = base_by_key.get(&key).copied();
        let target_process = target_by_key.get(&key).copied();
        let delta = match (base_process, target_process) {
            (None, Some(target_process)) => {
                added_processes += 1;
                SnapshotProcessDelta {
                    kind: SnapshotProcessDeltaKind::Added,
                    pid: target_process.pid,
                    name: target_process.name.clone(),
                    base_cpu_pct: None,
                    target_cpu_pct: target_process.current_cpu_percentage(),
                    base_memory_bytes: None,
                    target_memory_bytes: target_process.current_memory_bytes(),
                }
            }
            (Some(base_process), None) => {
                removed_processes += 1;
                SnapshotProcessDelta {
                    kind: SnapshotProcessDeltaKind::Removed,
                    pid: base_process.pid,
                    name: base_process.name.clone(),
                    base_cpu_pct: base_process.current_cpu_percentage(),
                    target_cpu_pct: None,
                    base_memory_bytes: base_process.current_memory_bytes(),
                    target_memory_bytes: None,
                }
            }
            (Some(base_process), Some(target_process)) => {
                let base_cpu = base_process.current_cpu_percentage();
                let target_cpu = target_process.current_cpu_percentage();
                let base_memory = base_process.current_memory_bytes();
                let target_memory = target_process.current_memory_bytes();
                if base_cpu == target_cpu && base_memory == target_memory {
                    continue;
                }
                changed_processes += 1;
                SnapshotProcessDelta {
                    kind: SnapshotProcessDeltaKind::Changed,
                    pid: target_process.pid,
                    name: target_process.name.clone(),
                    base_cpu_pct: base_cpu,
                    target_cpu_pct: target_cpu,
                    base_memory_bytes: base_memory,
                    target_memory_bytes: target_memory,
                }
            }
            (None, None) => continue,
        };
        if process_rows.len() < MAX_SNAPSHOT_DIFF_PROCESS_ROWS {
            process_rows.push(delta);
        }
    }

    SystemSnapshotDiff {
        base_timestamp_ms: base.timestamp_ms,
        target_timestamp_ms: target.timestamp_ms,
        added_processes,
        removed_processes,
        changed_processes,
        process_rows,
        resources: resource_rows(base, target),
    }
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_snapshot_diff_tests.rs"]
mod tests;
