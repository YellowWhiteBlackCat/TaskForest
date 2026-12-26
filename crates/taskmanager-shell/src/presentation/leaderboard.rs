//! Renderer-neutral process-leaderboard wording and rank movement formatting.

use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::process::{
    LeaderboardEvolutionRow, LeaderboardMetric, LeaderboardMovement,
};
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::i18n::{leaderboard_movement_label, t};

use super::{missing_value, snapshot_diff_timestamp_text};

/// One localized leaderboard row rendered by every frontend.
#[derive(Clone, Debug, PartialEq)]
pub struct LeaderboardRowText {
    pub movement: String,
    pub movement_kind: LeaderboardMovement,
    pub rank: String,
    pub identity: String,
    pub detail: String,
    pub metric_value: String,
    pub bar_fraction: f32,
}

fn movement_text(movement: LeaderboardMovement) -> String {
    let symbol = match movement {
        LeaderboardMovement::New => "+",
        LeaderboardMovement::Exited => "-",
        LeaderboardMovement::Rose => "↑",
        LeaderboardMovement::Fell => "↓",
        LeaderboardMovement::Steady => "=",
    };
    format!("{symbol} {}", leaderboard_movement_label(movement))
}

fn rank_text(row: &LeaderboardEvolutionRow) -> String {
    match (row.previous_rank, row.current_rank) {
        (Some(previous), Some(current)) => format!("#{previous} → #{current}"),
        (None, Some(current)) => format!("#{current}"),
        (Some(previous), None) => format!("#{previous} → {}", missing_value()),
        (None, None) => missing_value().to_owned(),
    }
}

fn resource_detail(cpu: Option<f32>, memory: Option<u64>, units: UnitPreferences) -> String {
    let cpu = cpu
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map_or_else(missing_value, precise_percent_text);
    let memory = memory.map_or_else(missing_value, |bytes| {
        units.format_quantity(bytes, QuantityFamily::Memory, false)
    });
    format!("CPU {cpu} · Mem {memory}")
}

/// Format bounded rank-movement rows with current resources and fallback to
/// the last observed resources for an exited process.
#[must_use]
pub fn leaderboard_row_texts(
    rows: &[LeaderboardEvolutionRow],
    metric: LeaderboardMetric,
    units: UnitPreferences,
) -> Vec<LeaderboardRowText> {
    let selected = |row: &LeaderboardEvolutionRow| match metric {
        LeaderboardMetric::Cpu => row.current_cpu_pct.filter(|value| value.is_finite()),
        LeaderboardMetric::Memory => row.current_memory_bytes.map(|value| value as f32),
    };
    let peak = rows
        .iter()
        .filter_map(selected)
        .filter(|value| *value > 0.0)
        .fold(0.0_f32, f32::max);
    rows.iter()
        .map(|row| {
            let (cpu, memory) = if row.current_rank.is_some() {
                (row.current_cpu_pct, row.current_memory_bytes)
            } else {
                (row.previous_cpu_pct, row.previous_memory_bytes)
            };
            let bar_fraction = if peak > 0.0 {
                selected(row).map_or(0.0, |value| (value / peak).clamp(0.0, 1.0))
            } else {
                0.0
            };
            let metric_value = match metric {
                LeaderboardMetric::Cpu => cpu
                    .filter(|value| value.is_finite() && *value >= 0.0)
                    .map_or_else(missing_value, precise_percent_text),
                LeaderboardMetric::Memory => memory.map_or_else(missing_value, |bytes| {
                    units.format_quantity(bytes, QuantityFamily::Memory, false)
                }),
            };
            LeaderboardRowText {
                movement: movement_text(row.movement),
                movement_kind: row.movement,
                rank: rank_text(row),
                identity: format!("{} ({})", row.name, row.pid),
                detail: resource_detail(cpu, memory, units),
                metric_value,
                bar_fraction,
            }
        })
        .collect()
}

/// Count movement classes into the compact localized summary line.
#[must_use]
pub fn leaderboard_summary(rows: &[LeaderboardEvolutionRow]) -> String {
    let count = |kind: LeaderboardMovement| -> usize {
        rows.iter().filter(|row| row.movement == kind).count()
    };
    t("leaderboard.summary")
        .replace("{rose}", &count(LeaderboardMovement::Rose).to_string())
        .replace("{fell}", &count(LeaderboardMovement::Fell).to_string())
        .replace("{new}", &count(LeaderboardMovement::New).to_string())
        .replace("{exited}", &count(LeaderboardMovement::Exited).to_string())
}

/// Format the selected frame label over the recorded sample span.
#[must_use]
pub fn leaderboard_position_text(
    cursor_index: usize,
    total_samples: usize,
    current_timestamp_ms: u64,
    earliest_timestamp_ms: u64,
) -> String {
    format!(
        "{} {}/{} · {}",
        t("leaderboard.sample"),
        cursor_index.saturating_add(1),
        total_samples,
        snapshot_diff_timestamp_text(current_timestamp_ms, earliest_timestamp_ms)
    )
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/leaderboard_tests.rs"]
mod tests;
