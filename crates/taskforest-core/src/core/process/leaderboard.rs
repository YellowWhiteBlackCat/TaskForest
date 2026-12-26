//! Pure leaderboard ranking and rank-shift evolution over process samples.
//!
//! Each snapshot ranks observed processes by one selected resource scalar.
//! Evolution compares the previous and current samples by exact live identity
//! so a recycled PID is an exit plus an entry, never a rank move.

use std::collections::BTreeMap;

use super::{ProcessItem, ProcessLiveKey};

/// Maximum current leaders presented by one leaderboard frame.
pub const MAX_LEADERBOARD_ROWS: usize = 5;

/// Resource scalar used to order the process leaderboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LeaderboardMetric {
    #[default]
    Cpu,
    Memory,
}

impl LeaderboardMetric {
    pub const ALL: [Self; 2] = [Self::Cpu, Self::Memory];

    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Memory => "memory",
        }
    }

    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Cpu => "leaderboard.cpu",
            Self::Memory => "leaderboard.memory",
        }
    }
}

/// How one process stands changed between consecutive leaderboard samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LeaderboardMovement {
    New,
    Exited,
    Rose,
    Fell,
    Steady,
}

impl LeaderboardMovement {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Exited => "exited",
            Self::Rose => "rose",
            Self::Fell => "fell",
            Self::Steady => "steady",
        }
    }

    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::New => "leaderboard.new",
            Self::Exited => "leaderboard.exited",
            Self::Rose => "leaderboard.rose",
            Self::Fell => "leaderboard.fell",
            Self::Steady => "leaderboard.steady",
        }
    }
}

/// One ranked process row with its previous standing and current resources.
#[derive(Clone, Debug, PartialEq)]
pub struct LeaderboardEvolutionRow {
    pub pid: u32,
    pub name: String,
    pub previous_rank: Option<u32>,
    pub current_rank: Option<u32>,
    pub movement: LeaderboardMovement,
    pub previous_cpu_pct: Option<f32>,
    pub current_cpu_pct: Option<f32>,
    pub previous_memory_bytes: Option<u64>,
    pub current_memory_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum ProcessKey {
    Live(ProcessLiveKey),
    PidOnly(u32),
}

fn process_key(process: &ProcessItem) -> ProcessKey {
    process
        .current_live_key()
        .map_or(ProcessKey::PidOnly(process.pid), ProcessKey::Live)
}

fn cpu_value(process: &ProcessItem) -> Option<f64> {
    process
        .current_cpu_percentage()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(f64::from)
}

fn memory_value(process: &ProcessItem) -> Option<f64> {
    process.current_memory_bytes().map(|value| value as f64)
}

fn metric_value(process: &ProcessItem, metric: LeaderboardMetric) -> Option<f64> {
    match metric {
        LeaderboardMetric::Cpu => cpu_value(process),
        LeaderboardMetric::Memory => memory_value(process),
    }
}

fn ranked(
    processes: &[ProcessItem],
    metric: LeaderboardMetric,
) -> BTreeMap<ProcessKey, (u32, &ProcessItem)> {
    let mut unique = BTreeMap::new();
    for process in processes {
        unique.entry(process_key(process)).or_insert(process);
    }
    let mut ranked: Vec<(ProcessKey, f64, &ProcessItem)> = unique
        .into_iter()
        .filter_map(|(key, process)| {
            metric_value(process, metric).map(|value| (key, value, process))
        })
        .collect();
    ranked.sort_by(|left, right| {
        right
            .1
            .total_cmp(&left.1)
            .then_with(|| left.0.cmp(&right.0))
    });
    ranked
        .into_iter()
        .enumerate()
        .map(|(index, (key, _, process))| {
            let rank = u32::try_from(index + 1).unwrap_or(u32::MAX);
            (key, (rank, process))
        })
        .collect()
}

/// Compare consecutive process samples and return bounded rank movements.
#[must_use]
pub fn leaderboard_evolution(
    previous: Option<&[ProcessItem]>,
    current: &[ProcessItem],
    metric: LeaderboardMetric,
    limit: usize,
) -> Vec<LeaderboardEvolutionRow> {
    let limit = limit.min(MAX_LEADERBOARD_ROWS);
    if limit == 0 {
        return Vec::new();
    }
    let previous = previous.map_or_else(BTreeMap::new, |items| ranked(items, metric));
    let current = ranked(current, metric);
    let mut keys: Vec<ProcessKey> = previous.keys().chain(current.keys()).copied().collect();
    keys.sort_unstable();
    keys.dedup();
    let mut rows: Vec<(ProcessKey, LeaderboardEvolutionRow)> = Vec::new();
    for key in keys {
        let before = previous.get(&key).copied();
        let after = current.get(&key).copied();
        let previous_rank = before.map(|(rank, _)| rank);
        let current_rank = after.map(|(rank, _)| rank);
        let in_scope = previous_rank.is_some_and(|rank| rank as usize <= limit)
            || current_rank.is_some_and(|rank| rank as usize <= limit);
        if !in_scope {
            continue;
        }
        let movement = match (previous_rank, current_rank) {
            (None, Some(_)) => LeaderboardMovement::New,
            (Some(_), None) => LeaderboardMovement::Exited,
            (Some(before), Some(after)) if after < before => LeaderboardMovement::Rose,
            (Some(before), Some(after)) if after > before => LeaderboardMovement::Fell,
            _ => LeaderboardMovement::Steady,
        };
        let before_process = before.map(|(_, process)| process);
        let after_process = after.map(|(_, process)| process);
        let Some(sample) = after_process.or(before_process) else {
            continue;
        };
        rows.push((
            key,
            LeaderboardEvolutionRow {
                pid: sample.pid,
                name: sample.name.clone(),
                previous_rank,
                current_rank,
                movement,
                previous_cpu_pct: before_process.and_then(ProcessItem::current_cpu_percentage),
                current_cpu_pct: after_process.and_then(ProcessItem::current_cpu_percentage),
                previous_memory_bytes: before_process.and_then(ProcessItem::current_memory_bytes),
                current_memory_bytes: after_process.and_then(ProcessItem::current_memory_bytes),
            },
        ));
    }
    rows.sort_by(|(left_key, left), (right_key, right)| {
        left.current_rank
            .unwrap_or(u32::MAX)
            .cmp(&right.current_rank.unwrap_or(u32::MAX))
            .then_with(|| {
                left.previous_rank
                    .unwrap_or(u32::MAX)
                    .cmp(&right.previous_rank.unwrap_or(u32::MAX))
            })
            .then_with(|| left_key.cmp(right_key))
    });
    rows.truncate(limit.saturating_mul(2));
    rows.into_iter().map(|(_, row)| row).collect()
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_leaderboard_tests.rs"]
mod tests;
