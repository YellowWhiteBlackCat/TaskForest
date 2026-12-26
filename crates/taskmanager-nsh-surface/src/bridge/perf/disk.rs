//! Disk detail-page projection: capacity vital line, ordered stat rows, SMART temperature trend, and status footer mirroring GPUI `disk_stats`.

use super::*;

use super::fact_icon::{fact_row, spec_row};
use taskforest_core::core::metrics::ScalarAvailability;
use taskforest_core::core::{DirectoryScanStatus, DirectoryUsageEntry, DirectoryUsageSnapshot};

pub(crate) fn disk_detail(
    d: &DiskMetrics,
    units: UnitPreferences,
    temperature_samples: &[f32],
    discards: &[DiskDiscardReadout],
    pressure: &SystemPressureSnapshot,
) -> PerfDetailView {
    let rate = |value: Option<u64>| {
        value.map(|value| units.format_quantity(value, QuantityFamily::Drive, true))
    };
    let qty = |value: Option<u64>| {
        value.map(|value| units.format_quantity(value, QuantityFamily::Drive, false))
    };
    let mut stats = vec![
        fact_row(
            "device.status",
            t("device.status"),
            Some(t(device_status_i18n_key(d.device_state.status)).to_owned()),
        ),
        fact_row(
            "disk.active_time",
            t("disk.active_time"),
            d.current_active_time_pct().map(percent_text),
        ),
        fact_row(
            "disk.read",
            t("disk.read"),
            rate(d.current_read_bytes_per_sec()),
        ),
        fact_row(
            "disk.write",
            t("disk.write"),
            rate(d.current_write_bytes_per_sec()),
        ),
        fact_row(
            "disk.iops",
            t("disk.iops"),
            d.current_iops().map(|value| value.to_string()),
        ),
        fact_row(
            "disk.response",
            t("disk.response"),
            d.current_response_time_ms()
                .map(|value| format!("{value:.2} ms")),
        ),
        fact_row(
            "disk.queue_depth",
            t("disk.queue_depth"),
            d.current_average_queue_depth()
                .map(|value| format!("{value:.2}")),
        ),
        fact_row(
            "disk.service_time",
            t("disk.service_time"),
            d.current_service_time_ms()
                .map(|value| format!("{value:.2} ms")),
        ),
    ];
    for (label, value) in storage_io_stall_rows(d, pressure) {
        stats.push(StatRow::text(label, Some(value)));
    }
    for (label, value) in filesystem_lock_latency_rows(d) {
        stats.push(StatRow::text(label, Some(value)));
    }
    stats.extend([
        spec_row(
            "disk.capacity",
            t("disk.capacity"),
            qty(d.current_capacity_bytes()),
        ),
        fact_row(
            "disk.free",
            t("disk.free"),
            qty(d.current_available_bytes()),
        ),
    ]);
    if let Some(discard) = discards.iter().find(|readout| readout.device == d.name) {
        let supported = discard.granularity_bytes > 0 && discard.max_bytes > 0;
        stats.push(spec_row(
            "disk.discard",
            t("disk.discard"),
            Some(
                t(if supported {
                    "disk.discard_supported"
                } else {
                    "disk.discard_unsupported"
                })
                .to_owned(),
            ),
        ));
        if discard.granularity_bytes > 0 {
            stats.push(spec_row(
                "disk.discard_granularity",
                t("disk.discard_granularity"),
                qty(Some(discard.granularity_bytes)),
            ));
        }
    }
    stats.extend([
        spec_row(
            "common.type",
            t("common.type"),
            (!d.disk_type.trim().is_empty()).then(|| d.disk_type.trim().to_string()),
        ),
        spec_row(
            "disk.filesystem",
            t("disk.filesystem"),
            (!d.fs_type.trim().is_empty()).then(|| d.fs_type.trim().to_string()),
        ),
    ]);
    if d.current_read_merges_per_sec().is_some() || d.current_write_merges_per_sec().is_some() {
        stats.push(fact_row(
            "disk.merged_requests",
            t("disk.merged_requests"),
            Some(format!(
                "{} / {}",
                d.current_read_merges_per_sec()
                    .map_or_else(missing_value, |value| value.to_string()),
                d.current_write_merges_per_sec()
                    .map_or_else(missing_value, |value| value.to_string())
            )),
        ));
    }
    if let Some(serial) = d.serial.as_deref().filter(|value| !value.is_empty()) {
        stats.push(spec_row(
            "disk.serial",
            t("disk.serial"),
            Some(serial.to_owned()),
        ));
    }
    if let Some(revision) = d.revision.as_deref().filter(|value| !value.is_empty()) {
        stats.push(spec_row(
            "disk.revision",
            t("disk.revision"),
            Some(revision.to_owned()),
        ));
    }
    if let Some(temp) = d.smart_temperature_c {
        let label = smart_temperature_label(
            t("common.temperature"),
            d.smart_critical_warning == Some(true),
        );
        let val = match d.smart_temp_critical_c {
            Some(crit) if crit > 0.0 => format!("{:.0} / {:.0} °C", temp, crit),
            _ => format!("{:.0} °C", temp),
        };
        stats.push(StatRow::text(label, Some(val)));
        if let Some(trend) = temperature_trend_stat_row(temperature_samples) {
            stats.push(trend);
        }
    }
    for (index, temperature) in d.smart_temperature_sensors_c.iter().enumerate() {
        if temperature.is_finite() {
            stats.push(StatRow::text(
                format!("{} {}", t("disk.temperature_sensor"), index + 1),
                Some(format!("{temperature:.0} °C")),
            ));
        }
    }
    if let Some(pct) = d.smart_percent_used {
        stats.push(fact_row(
            "disk.endurance_used",
            t("disk.endurance_used"),
            Some(endurance_used_readout(Some(pct), None)),
        ));
    }
    if d.smart_available_spare_pct.is_some() {
        stats.push(fact_row(
            "disk.available_spare",
            t("disk.available_spare"),
            Some(spare_pool_readout(d, None)),
        ));
    }
    if let Some(hours) = d.smart_power_on_hours {
        let days = hours / 24;
        stats.push(fact_row(
            "disk.power_on",
            t("disk.power_on"),
            Some(
                t("disk.power_on_format")
                    .replace("{hours}", &hours.to_string())
                    .replace("{days}", &days.to_string()),
            ),
        ));
    }
    if let Some(count) = d.smart_unsafe_shutdowns {
        stats.push(fact_row(
            "disk.unsafe_shutdowns",
            t("disk.unsafe_shutdowns"),
            Some(count.to_string()),
        ));
    }
    if smart_section_visible(d) && !has_smart_fields(d) {
        stats.push(fact_row(
            "disk.smart_status",
            t("disk.smart_status"),
            Some(t(device_status_i18n_key(effective_smart_status(d))).to_owned()),
        ));
    }
    if d.media_removable() == Some(true) {
        stats.push(spec_row(
            "disk.removable",
            t("disk.removable"),
            Some(t("common.yes").to_owned()),
        ));
    }
    detail(
        &format!("disk:{}", d.device_id),
        if d.model.is_empty() {
            d.name.trim_start_matches("/dev/").to_string()
        } else {
            d.model.clone()
        },
        // The context names only the facts the device actually reports: an
        // absent type or filesystem never leaves a dangling separator.
        [
            Some(d.name.trim_start_matches("/dev/")),
            (!d.disk_type.trim().is_empty()).then(|| d.disk_type.trim()),
            (!d.fs_type.trim().is_empty()).then(|| d.fs_type.trim()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · "),
        Some(disk_vital_line(d, units)),
        stats,
        disk_footer(d),
    )
}

fn disk_vital_line(d: &DiskMetrics, units: UnitPreferences) -> String {
    let mut segments: Vec<String> = Vec::new();
    match (d.current_capacity_bytes(), d.current_available_bytes()) {
        (Some(total), Some(free)) if total > 0 => {
            let used = total.saturating_sub(free).min(total);
            segments.push(format!(
                "{} / {}",
                units.format_quantity(used, QuantityFamily::Drive, false),
                units.format_quantity(total, QuantityFamily::Drive, false),
            ));
        }
        _ => segments.push(missing_value()),
    }
    if !d.partitions.is_empty() {
        segments.push(format!(
            "{} {}",
            d.partitions.len(),
            t("disk.partitions").to_lowercase()
        ));
    }
    segments.join(" · ")
}

fn disk_footer(disk: &DiskMetrics) -> Option<String> {
    if !smart_section_visible(disk) {
        return None;
    }
    use taskforest_core::core::device_state::DeviceStatus;
    let status = effective_smart_status(disk);
    if status != DeviceStatus::Healthy || !has_smart_fields(disk) {
        return status_footer(status);
    }
    Some(t("disk.smart_health").to_owned())
}

fn temperature_trend_stat_row(samples: &[f32]) -> Option<StatRow> {
    let summary = graph_summary(samples)?;
    let raw_full = graph_summary_text(&summary, None, " · ", |value| format!("{value:.0} °C"));
    Some(StatRow::trend(
        t("proc.trend"),
        format!(
            "{} {:.0} °C",
            graph_summary_item_label(GraphSummaryItem::Latest),
            summary.latest
        ),
        format!(
            "{} {:.0} °C",
            graph_summary_item_label(GraphSummaryItem::Average),
            summary.average
        ),
        format!(
            "{} {:.0} °C",
            graph_summary_item_label(GraphSummaryItem::Maximum),
            summary.maximum
        ),
        raw_full,
    ))
}

/// Entry rows painted in the directory-usage panel (GPUI bound).
const MAX_VISIBLE_USAGE_ENTRIES: usize = 4;
/// Mount pills painted in the directory-usage panel (GPUI bound).
const MAX_VISIBLE_USAGE_MOUNTS: usize = 4;
/// Directory-usage panel body lines replicating GPUI
/// `directory_usage_panel`: mount targets, typed scan status, honest
/// totals row, and the bounded entry list. The interactive scan/drill
/// controls project separately via [`directory_usage_controls`].
pub(crate) fn directory_usage_lines(
    snapshot: Option<&DirectoryUsageSnapshot>,
    disk: &DiskMetrics,
    units: UnitPreferences,
) -> Vec<String> {
    let mounts: Vec<&str> = disk
        .partitions
        .iter()
        .map(|partition| partition.mount_point.as_str())
        .filter(|mount| !mount.is_empty())
        .collect();
    if mounts.is_empty() {
        return vec![t("disk.usage_no_mounts").to_owned()];
    }
    let own = snapshot.filter(|snapshot| snapshot_targets_disk(snapshot, disk));
    let mut lines = vec![mounts[..mounts.len().min(MAX_VISIBLE_USAGE_MOUNTS)].join(" · ")];
    if mounts.len() > MAX_VISIBLE_USAGE_MOUNTS {
        lines.push(t("disk.usage_more_mounts").replace(
            "{count}",
            &(mounts.len() - MAX_VISIBLE_USAGE_MOUNTS).to_string(),
        ));
    }
    let Some(snapshot) = own else {
        lines.push(t("disk.usage_idle").to_owned());
        return lines;
    };
    lines.push(usage_status_text(snapshot));
    lines.push(usage_totals_text(snapshot, units));
    let visible = snapshot.entries.len().min(MAX_VISIBLE_USAGE_ENTRIES);
    for entry in snapshot.entries.iter().take(visible) {
        lines.push(usage_entry_line(snapshot, entry, units));
    }
    if snapshot.entries.len() > visible {
        lines.push(format!(
            "+{} {}",
            snapshot.entries.len() - visible,
            t("disk.usage_more_entries")
        ));
    }
    lines
}

/// One bounded entry row (GPUI `entry_row` text form).
fn usage_entry_line(
    snapshot: &DirectoryUsageSnapshot,
    entry: &DirectoryUsageEntry,
    units: UnitPreferences,
) -> String {
    let label = if entry.path.is_empty() {
        snapshot.root.clone()
    } else {
        entry.path.clone()
    };
    let indent = "  ".repeat(entry.depth as usize);
    let size_text = match entry.size_bytes.current_value() {
        Some(bytes) => units.format_quantity(*bytes, QuantityFamily::Drive, false),
        None if entry.unreadable.is_some() => t("disk.usage_unreadable").to_owned(),
        None => missing_value(),
    };
    let count_text = match entry.file_count.current_value() {
        Some(count) => format!("{} {}", count, t("disk.usage_files")),
        None => String::new(),
    };
    let mut line = format!("{indent}{label}");
    if !count_text.is_empty() {
        line.push_str(&format!(" · {count_text}"));
    }
    line.push_str(&format!(" · {size_text}"));
    line
}

/// One drillable directory-usage entry (GPUI `entry_row` click target):
/// the row label plus the full drill root when a drill is offered.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageEntryView {
    pub label: String,
    pub drill_root: Option<String>,
}

/// Interactive controls projection for the directory-usage panel:
/// visible mount targets (scan pills), whether the disk's own scan is
/// running (cancel affordance), and the bounded drillable entries
/// (GPUI: entries drill only with a non-empty path while not scanning).
pub(crate) fn directory_usage_controls(
    snapshot: Option<&DirectoryUsageSnapshot>,
    disk: &DiskMetrics,
) -> (Vec<String>, bool, Vec<UsageEntryView>) {
    let mounts: Vec<String> = disk
        .partitions
        .iter()
        .map(|partition| partition.mount_point.clone())
        .filter(|mount| !mount.is_empty())
        .take(MAX_VISIBLE_USAGE_MOUNTS)
        .collect();
    let own = snapshot.filter(|snapshot| snapshot_targets_disk(snapshot, disk));
    let scanning = own.is_some_and(|s| s.status == DirectoryScanStatus::Scanning);
    let entries = own.map_or_else(Vec::new, |snapshot| {
        snapshot
            .entries
            .iter()
            .take(MAX_VISIBLE_USAGE_ENTRIES)
            .map(|entry| {
                let drillable =
                    !entry.path.is_empty() && snapshot.status != DirectoryScanStatus::Scanning;
                UsageEntryView {
                    label: if entry.path.is_empty() {
                        snapshot.root.clone()
                    } else {
                        entry.path.clone()
                    },
                    drill_root: drillable.then(|| format!("{}/{}", snapshot.root, entry.path)),
                }
            })
            .collect()
    });
    (mounts, scanning, entries)
}

fn snapshot_targets_disk(snapshot: &DirectoryUsageSnapshot, disk: &DiskMetrics) -> bool {
    disk.partitions.iter().any(|partition| {
        if partition.mount_point.is_empty() {
            return false;
        }
        if partition.mount_point == "/" {
            return snapshot.root.starts_with('/');
        }
        snapshot.root == partition.mount_point
            || snapshot
                .root
                .strip_prefix(&partition.mount_point)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

fn usage_status_text(snapshot: &DirectoryUsageSnapshot) -> String {
    use taskforest_core::core::DirectoryScanStatus;
    match snapshot.status {
        DirectoryScanStatus::Scanning => t("disk.usage_scanning").to_owned(),
        DirectoryScanStatus::Completed => t("disk.usage_completed").to_owned(),
        DirectoryScanStatus::Cancelled => t("disk.usage_cancelled").to_owned(),
        DirectoryScanStatus::Failed(_) => t("disk.usage_failed").to_owned(),
    }
}

fn usage_totals_text(snapshot: &DirectoryUsageSnapshot, units: UnitPreferences) -> String {
    let totals = &snapshot.totals;
    let mut text = format!(
        "{} {} · {} {}",
        totals.files_counted,
        t("disk.usage_files"),
        totals.directories_visited,
        t("disk.usage_dirs"),
    );
    if let Some(bytes) = totals.bytes_counted.current_value() {
        text.push_str(" · ");
        text.push_str(&units.format_quantity(*bytes, QuantityFamily::Drive, false));
    }
    if matches!(
        totals.bytes_counted.availability(),
        ScalarAvailability::Partial(_)
    ) {
        text.push_str(" · ");
        text.push_str(t("disk.usage_partial"));
    }
    if totals.unreadable_directories > 0 {
        text.push_str(&format!(
            " · {} {}",
            totals.unreadable_directories,
            t("disk.usage_unreadable_dirs")
        ));
    }
    if totals.capped {
        text.push_str(" · ");
        text.push_str(t("disk.usage_capped"));
    }
    text
}

#[cfg(test)]
#[path = "../../../tests/headless/bridge_partition_projection_tests.rs"]
mod partition_tests;
