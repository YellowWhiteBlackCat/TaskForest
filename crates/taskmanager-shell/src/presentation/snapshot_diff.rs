//! Renderer-neutral snapshot differential wording and value formatting.
//!
//! Core owns the comparison and application owns the localized vocabulary;
//! this module folds the typed rows into the exact strings every frontend
//! paints, keeping missing endpoints as the shared dash.

use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::snapshot_diff::{
    SnapshotProcessDelta, SnapshotProcessDeltaKind, SnapshotResourceDelta, SnapshotResourceMetric,
    SystemSnapshotDiff,
};
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::i18n::{
    snapshot_process_delta_kind_label, snapshot_resource_metric_label, t,
};

use super::{missing_value, replay_clock_text};

/// One labeled resource delta tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotDiffResourceRow {
    pub label: String,
    pub transition: String,
    pub delta: String,
}

/// One labeled process change row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotDiffProcessRow {
    pub kind: SnapshotProcessDeltaKind,
    pub movement: String,
    pub identity: String,
    pub detail: String,
}

/// Relative timeline label for a recorded snapshot timestamp. The first
/// recorded timestamp anchors `T+00:00`; no unsupported local-time claim is
/// fabricated.
#[must_use]
pub fn snapshot_diff_timestamp_text(timestamp_ms: u64, earliest_ms: u64) -> String {
    format!(
        "T+{}",
        replay_clock_text(timestamp_ms.saturating_sub(earliest_ms))
    )
}

fn signed_percent(delta: f64) -> String {
    let body = precise_percent_text(delta.abs());
    if delta > 0.0 {
        format!("+{body}")
    } else if delta < 0.0 {
        format!("-{body}")
    } else {
        body
    }
}

fn signed_memory(delta: f64, units: UnitPreferences) -> String {
    if !delta.is_finite() {
        return missing_value();
    }
    let magnitude = delta.abs().round() as u64;
    let body = units.format_quantity(magnitude, QuantityFamily::Memory, false);
    if delta > 0.0 {
        format!("+{body}")
    } else if delta < 0.0 {
        format!("-{body}")
    } else {
        body
    }
}

fn signed_count(delta: f64) -> String {
    if !delta.is_finite() {
        return missing_value();
    }
    let rounded = delta.round() as i64;
    if rounded > 0 {
        format!("+{rounded}")
    } else {
        rounded.to_string()
    }
}

fn value_text(
    metric: SnapshotResourceMetric,
    value: Option<f64>,
    units: UnitPreferences,
) -> String {
    let Some(value) = value.filter(|value| value.is_finite()) else {
        return missing_value();
    };
    match metric {
        SnapshotResourceMetric::CpuUsagePct => precise_percent_text(value),
        SnapshotResourceMetric::MemoryUsedBytes | SnapshotResourceMetric::SwapUsedBytes => {
            units.format_quantity(value.max(0.0).round() as u64, QuantityFamily::Memory, false)
        }
        SnapshotResourceMetric::ProcessCount | SnapshotResourceMetric::ThreadCount => {
            format!("{:.0}", value)
        }
        SnapshotResourceMetric::HealthScore => format!("{:.0}", value),
    }
}

fn delta_text(
    metric: SnapshotResourceMetric,
    delta: Option<f64>,
    units: UnitPreferences,
) -> String {
    let Some(delta) = delta.filter(|delta| delta.is_finite()) else {
        return missing_value();
    };
    match metric {
        SnapshotResourceMetric::CpuUsagePct => signed_percent(delta),
        SnapshotResourceMetric::MemoryUsedBytes | SnapshotResourceMetric::SwapUsedBytes => {
            signed_memory(delta, units)
        }
        SnapshotResourceMetric::ProcessCount
        | SnapshotResourceMetric::ThreadCount
        | SnapshotResourceMetric::HealthScore => signed_count(delta),
    }
}

fn resource_transition(resource: &SnapshotResourceDelta, units: UnitPreferences) -> String {
    format!(
        "{} → {}",
        value_text(resource.metric, resource.base, units),
        value_text(resource.metric, resource.target, units)
    )
}

/// Format every resource row in the core-defined display order.
#[must_use]
pub fn snapshot_diff_resource_rows(
    diff: &SystemSnapshotDiff,
    units: UnitPreferences,
) -> Vec<SnapshotDiffResourceRow> {
    diff.resources
        .iter()
        .map(|resource| SnapshotDiffResourceRow {
            label: snapshot_resource_metric_label(resource.metric).to_owned(),
            transition: resource_transition(resource, units),
            delta: delta_text(resource.metric, resource.delta, units),
        })
        .collect()
}

fn process_value_text(value: Option<f32>, memory: Option<u64>, units: UnitPreferences) -> String {
    let cpu = value
        .filter(|value| value.is_finite())
        .map_or_else(missing_value, precise_percent_text);
    let memory = memory.map_or_else(missing_value, |bytes| {
        units.format_quantity(bytes, QuantityFamily::Memory, false)
    });
    format!("CPU {cpu} · Mem {memory}")
}

fn process_detail(delta: &SnapshotProcessDelta, units: UnitPreferences) -> String {
    match delta.kind {
        SnapshotProcessDeltaKind::Added => {
            process_value_text(delta.target_cpu_pct, delta.target_memory_bytes, units)
        }
        SnapshotProcessDeltaKind::Removed => {
            process_value_text(delta.base_cpu_pct, delta.base_memory_bytes, units)
        }
        SnapshotProcessDeltaKind::Changed => {
            let base_cpu = delta
                .base_cpu_pct
                .filter(|value| value.is_finite())
                .map_or_else(missing_value, precise_percent_text);
            let target_cpu = delta
                .target_cpu_pct
                .filter(|value| value.is_finite())
                .map_or_else(missing_value, precise_percent_text);
            let base_memory = delta.base_memory_bytes.map_or_else(missing_value, |bytes| {
                units.format_quantity(bytes, QuantityFamily::Memory, false)
            });
            let target_memory = delta
                .target_memory_bytes
                .map_or_else(missing_value, |bytes| {
                    units.format_quantity(bytes, QuantityFamily::Memory, false)
                });
            format!("CPU {base_cpu} → {target_cpu} · Mem {base_memory} → {target_memory}")
        }
    }
}

/// Format every bounded process change row with kind, identity, and resources.
#[must_use]
pub fn snapshot_diff_process_rows(
    diff: &SystemSnapshotDiff,
    units: UnitPreferences,
) -> Vec<SnapshotDiffProcessRow> {
    diff.process_rows
        .iter()
        .map(|delta| SnapshotDiffProcessRow {
            kind: delta.kind,
            movement: snapshot_process_delta_kind_label(delta.kind).to_owned(),
            identity: format!("{} ({})", delta.name, delta.pid),
            detail: process_detail(delta, units),
        })
        .collect()
}

/// Bounded summary of process-set change totals.
#[must_use]
pub fn snapshot_diff_process_summary(diff: &SystemSnapshotDiff) -> String {
    format!(
        "{} {} · {} {} · {} {}",
        t("snapshot_diff.added"),
        diff.added_processes,
        t("snapshot_diff.removed"),
        diff.removed_processes,
        t("snapshot_diff.changed"),
        diff.changed_processes
    )
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/snapshot_diff_tests.rs"]
mod tests;
