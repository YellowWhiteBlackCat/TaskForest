//! Renderer-neutral snapshot differential wording and value formatting.
//!
//! Core owns the comparison and application owns the localized vocabulary;
//! this module folds the typed rows into the exact strings every frontend
//! paints, keeping missing endpoints as the shared dash.

use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::snapshot_diff::{
    SnapshotMetricGroup, SnapshotObservationState, SnapshotProcessDelta, SnapshotProcessDeltaKind,
    SnapshotResourceDelta, SnapshotResourceMetric, SnapshotServiceDelta, SnapshotServiceDeltaKind,
    SystemSnapshotDiff,
};
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::i18n::{
    snapshot_metric_group_label, snapshot_observation_state_label,
    snapshot_process_delta_kind_label, snapshot_resource_metric_label,
    snapshot_service_delta_kind_label, t,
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

/// One labeled service change row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotDiffServiceRow {
    pub kind: SnapshotServiceDeltaKind,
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

fn signed_quantity(delta: f64, family: QuantityFamily, units: UnitPreferences) -> String {
    if !delta.is_finite() {
        return missing_value();
    }
    let magnitude = delta.abs().round() as u64;
    let body = units.format_quantity(magnitude, family, true);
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

fn signed_temperature(delta: f64) -> String {
    if !delta.is_finite() {
        return missing_value();
    }
    if delta > 0.0 {
        format!("+{delta:.1}°C")
    } else {
        format!("{delta:.1}°C")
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
        SnapshotResourceMetric::CpuUsagePct
        | SnapshotResourceMetric::DiskActiveTimePct
        | SnapshotResourceMetric::NetworkUtilizationPct
        | SnapshotResourceMetric::GpuUtilizationPct => precise_percent_text(value),
        SnapshotResourceMetric::MemoryUsedBytes
        | SnapshotResourceMetric::SwapUsedBytes
        | SnapshotResourceMetric::GpuMemoryUsedBytes => {
            units.format_quantity(value.max(0.0).round() as u64, QuantityFamily::Memory, false)
        }
        SnapshotResourceMetric::DiskReadBytesPerSec
        | SnapshotResourceMetric::DiskWriteBytesPerSec => {
            units.format_quantity(value.max(0.0).round() as u64, QuantityFamily::Drive, true)
        }
        SnapshotResourceMetric::NetworkRxBytesPerSec
        | SnapshotResourceMetric::NetworkTxBytesPerSec => {
            units.format_quantity(value.max(0.0).round() as u64, QuantityFamily::Network, true)
        }
        SnapshotResourceMetric::GpuTemperatureC => format!("{value:.1}°C"),
        SnapshotResourceMetric::ProcessCount | SnapshotResourceMetric::ThreadCount => {
            format!("{value:.0}")
        }
        SnapshotResourceMetric::HealthScore => format!("{value:.0}"),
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
        SnapshotResourceMetric::CpuUsagePct
        | SnapshotResourceMetric::DiskActiveTimePct
        | SnapshotResourceMetric::NetworkUtilizationPct
        | SnapshotResourceMetric::GpuUtilizationPct => signed_percent(delta),
        SnapshotResourceMetric::MemoryUsedBytes
        | SnapshotResourceMetric::SwapUsedBytes
        | SnapshotResourceMetric::GpuMemoryUsedBytes => signed_memory(delta, units),
        SnapshotResourceMetric::DiskReadBytesPerSec
        | SnapshotResourceMetric::DiskWriteBytesPerSec => {
            signed_quantity(delta, QuantityFamily::Drive, units)
        }
        SnapshotResourceMetric::NetworkRxBytesPerSec
        | SnapshotResourceMetric::NetworkTxBytesPerSec => {
            signed_quantity(delta, QuantityFamily::Network, units)
        }
        SnapshotResourceMetric::GpuTemperatureC => signed_temperature(delta),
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

fn resource_label(resource: &SnapshotResourceDelta) -> String {
    let label = snapshot_resource_metric_label(resource.metric);
    match resource.subject.as_deref() {
        Some(subject) if !subject.is_empty() => format!("{label} · {subject}"),
        _ => label.to_owned(),
    }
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
            label: resource_label(resource),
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
        SnapshotProcessDeltaKind::Changed | SnapshotProcessDeltaKind::IdentityChanged => {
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

fn process_identity(delta: &SnapshotProcessDelta, cross_host: bool) -> String {
    let base = match delta.previous_name.as_deref() {
        Some(previous) => format!("{previous} → {}", delta.name),
        None => delta.name.clone(),
    };
    let host = if cross_host {
        format!(" @ {}", delta.host)
    } else {
        String::new()
    };
    format!("{base} ({}){host}", delta.pid)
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
            identity: process_identity(delta, diff.cross_host),
            detail: process_detail(delta, units),
        })
        .collect()
}

/// Bounded summary of process-set change totals.
#[must_use]
pub fn snapshot_diff_process_summary(diff: &SystemSnapshotDiff) -> String {
    let base = format!(
        "{} {} · {} {} · {} {}",
        t("snapshot_diff.added"),
        diff.added_processes,
        t("snapshot_diff.removed"),
        diff.removed_processes,
        t("snapshot_diff.changed"),
        diff.changed_processes
    );
    if diff.identity_changed_processes == 0 {
        base
    } else {
        format!(
            "{base} · {} {}",
            t("snapshot_diff.identity_changed"),
            diff.identity_changed_processes
        )
    }
}

fn service_status_text(status: Option<&str>) -> String {
    match status {
        None => missing_value(),
        Some("Active") => t("svc.active").to_owned(),
        Some("Inactive") => t("svc.inactive").to_owned(),
        Some("Failed") => t("svc.failed").to_owned(),
        Some("Unknown") => t("snapshot_diff.state.missing").to_owned(),
        Some(other) => other.to_owned(),
    }
}

fn service_identity(delta: &SnapshotServiceDelta, cross_host: bool) -> String {
    let host = if cross_host {
        format!(" @ {}", delta.host)
    } else {
        String::new()
    };
    format!("{} ({}){host}", delta.name, delta.service_id)
}

fn service_detail(delta: &SnapshotServiceDelta) -> String {
    match delta.kind {
        SnapshotServiceDeltaKind::Added => service_status_text(delta.target_status.as_deref()),
        SnapshotServiceDeltaKind::Removed => service_status_text(delta.base_status.as_deref()),
        SnapshotServiceDeltaKind::Changed => format!(
            "{} → {}",
            service_status_text(delta.base_status.as_deref()),
            service_status_text(delta.target_status.as_deref())
        ),
    }
}

/// Format every bounded service change row.
#[must_use]
pub fn snapshot_diff_service_rows(diff: &SystemSnapshotDiff) -> Vec<SnapshotDiffServiceRow> {
    diff.service_rows
        .iter()
        .map(|delta| SnapshotDiffServiceRow {
            kind: delta.kind,
            movement: snapshot_service_delta_kind_label(delta.kind).to_owned(),
            identity: service_identity(delta, diff.cross_host),
            detail: service_detail(delta),
        })
        .collect()
}

fn group_states(
    diff: &SystemSnapshotDiff,
    group: SnapshotMetricGroup,
) -> Option<(SnapshotObservationState, SnapshotObservationState)> {
    diff.groups
        .iter()
        .find(|row| row.group == group)
        .map(|row| (row.base_state, row.target_state))
}

/// Bounded summary of service-set change totals, preserving missing service
/// observations instead of presenting them as a proven zero-change set.
#[must_use]
pub fn snapshot_diff_service_summary(diff: &SystemSnapshotDiff) -> String {
    if let Some((base, target)) = group_states(diff, SnapshotMetricGroup::Service)
        && (base != SnapshotObservationState::Observed
            || target != SnapshotObservationState::Observed)
    {
        return format!(
            "{}: {} → {}",
            t("snapshot_diff.services"),
            snapshot_observation_state_label(base),
            snapshot_observation_state_label(target)
        );
    }
    format!(
        "{} · {} {} · {} {} · {} {}",
        t("snapshot_diff.services"),
        t("snapshot_diff.added"),
        diff.added_services,
        t("snapshot_diff.removed"),
        diff.removed_services,
        t("snapshot_diff.changed"),
        diff.changed_services
    )
}

/// One localized line naming every diagnostic group's observation state at
/// both endpoints so an unobserved disk/network/GPU/service group never
/// disappears as if it were a measured zero.
#[must_use]
pub fn snapshot_diff_group_summary(diff: &SystemSnapshotDiff) -> String {
    diff.groups
        .iter()
        .map(|row| {
            format!(
                "{} {} / {}",
                snapshot_metric_group_label(row.group),
                snapshot_observation_state_label(row.base_state),
                snapshot_observation_state_label(row.target_state)
            )
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/snapshot_diff_tests.rs"]
mod tests;
