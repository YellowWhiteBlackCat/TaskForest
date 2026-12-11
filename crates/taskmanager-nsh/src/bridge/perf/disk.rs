//! Disk detail-page projection: capacity vital line, ordered stat rows, SMART temperature trend, and status footer mirroring GPUI `disk_stats`.

use super::*;

use taskforest_core::core::metrics::{DiskPartition, ScalarAvailability};
use taskforest_core::core::{DirectoryScanStatus, DirectoryUsageEntry, DirectoryUsageSnapshot};

pub(crate) fn disk_detail(
    d: &DiskMetrics,
    units: UnitPreferences,
    temperature_samples: &[f32],
    discards: &[DiskDiscardReadout],
) -> PerfDetailView {
    let rate = |value: Option<u64>| {
        value.map(|value| units.format_quantity(value, QuantityFamily::Drive, true))
    };
    let qty = |value: Option<u64>| {
        value.map(|value| units.format_quantity(value, QuantityFamily::Drive, false))
    };
    let mut stats = vec![
        StatRow::text(
            t("device.status"),
            Some(t(device_status_i18n_key(d.device_state.status)).to_owned()),
        ),
        StatRow::text(
            t("disk.active_time"),
            d.current_active_time_pct().map(percent_text),
        ),
        StatRow::text(t("disk.read"), rate(d.current_read_bytes_per_sec())),
        StatRow::text(t("disk.write"), rate(d.current_write_bytes_per_sec())),
        StatRow::text(
            t("disk.iops"),
            d.current_iops().map(|value| value.to_string()),
        ),
        StatRow::text(
            t("disk.response"),
            d.current_response_time_ms()
                .map(|value| format!("{value:.2} ms")),
        ),
        StatRow::text(
            t("disk.queue_depth"),
            d.current_average_queue_depth()
                .map(|value| format!("{value:.2}")),
        ),
        StatRow::text(
            t("disk.service_time"),
            d.current_service_time_ms()
                .map(|value| format!("{value:.2} ms")),
        ),
        StatRow::text(t("disk.capacity"), qty(d.current_capacity_bytes())),
        StatRow::text(t("disk.free"), qty(d.current_available_bytes())),
    ];
    if let Some(discard) = discards.iter().find(|readout| readout.device == d.name) {
        let supported = discard.granularity_bytes > 0 && discard.max_bytes > 0;
        stats.push(StatRow::text(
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
            stats.push(StatRow::text(
                t("disk.discard_granularity"),
                qty(Some(discard.granularity_bytes)),
            ));
        }
    }
    stats.extend([
        StatRow::text(
            t("common.type"),
            (!d.disk_type.trim().is_empty()).then(|| d.disk_type.trim().to_string()),
        ),
        StatRow::text(
            t("disk.filesystem"),
            (!d.fs_type.trim().is_empty()).then(|| d.fs_type.trim().to_string()),
        ),
    ]);
    if d.current_read_merges_per_sec().is_some() || d.current_write_merges_per_sec().is_some() {
        stats.push(StatRow::text(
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
        stats.push(StatRow::text(t("disk.serial"), Some(serial.to_owned())));
    }
    if let Some(revision) = d.revision.as_deref().filter(|value| !value.is_empty()) {
        stats.push(StatRow::text(t("disk.revision"), Some(revision.to_owned())));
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
        stats.push(StatRow::text(
            t("disk.endurance_used"),
            Some(endurance_used_readout(Some(pct), None)),
        ));
    }
    if d.smart_available_spare_pct.is_some() {
        stats.push(StatRow::text(
            t("disk.available_spare"),
            Some(spare_pool_readout(d, None)),
        ));
    }
    if let Some(hours) = d.smart_power_on_hours {
        let days = hours / 24;
        stats.push(StatRow::text(
            t("disk.power_on"),
            Some(
                t("disk.power_on_format")
                    .replace("{hours}", &hours.to_string())
                    .replace("{days}", &days.to_string()),
            ),
        ));
    }
    if let Some(count) = d.smart_unsafe_shutdowns {
        stats.push(StatRow::text(
            t("disk.unsafe_shutdowns"),
            Some(count.to_string()),
        ));
    }
    if smart_section_visible(d) && !has_smart_fields(d) {
        stats.push(StatRow::text(
            t("disk.smart_status"),
            Some(t(device_status_i18n_key(effective_smart_status(d))).to_owned()),
        ));
    }
    if d.media_removable() == Some(true) {
        stats.push(StatRow::text(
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
        format!(
            "{} · {} · {}",
            d.name.trim_start_matches("/dev/"),
            d.disk_type,
            d.fs_type
        ),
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

/// Mounted partitions receiving a full usage row (GPUI bound).
const MAX_VISIBLE_MOUNTED_PARTITIONS: usize = 4;
/// Entry rows painted in the directory-usage panel (GPUI bound).
const MAX_VISIBLE_USAGE_ENTRIES: usize = 4;
/// Mount pills painted in the directory-usage panel (GPUI bound).
const MAX_VISIBLE_USAGE_MOUNTS: usize = 4;

/// Partition panel body lines replicating GPUI `partition_panel`:
/// label and usage rows for mounted partitions (bounded), a
/// more-count line past the bound, and one dim summary line for
/// unmounted partitions.
pub(crate) fn partition_lines(disk: &DiskMetrics, units: UnitPreferences) -> Vec<String> {
    if disk.partitions.is_empty() {
        return vec![t("disk.no_partitions").to_owned()];
    }
    let mounted: Vec<&DiskPartition> = disk
        .partitions
        .iter()
        .filter(|partition| !partition.mount_point.trim().is_empty())
        .collect();
    let unmounted: Vec<&DiskPartition> = disk
        .partitions
        .iter()
        .filter(|partition| partition.mount_point.trim().is_empty())
        .collect();
    let mut lines = Vec::new();
    for partition in mounted.iter().take(MAX_VISIBLE_MOUNTED_PARTITIONS) {
        lines.push(partition_label(partition));
        lines.push(partition_usage_text(partition, units));
    }
    if mounted.len() > MAX_VISIBLE_MOUNTED_PARTITIONS {
        lines.push(t("disk.partitions_more").replace(
            "{count}",
            &(mounted.len() - MAX_VISIBLE_MOUNTED_PARTITIONS).to_string(),
        ));
    }
    if !unmounted.is_empty() {
        let names = unmounted
            .iter()
            .map(|partition| partition.name.trim_start_matches("/dev/"))
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        lines.push(t("disk.unmounted_summary").replace("{names}", &names));
    }
    lines
}

fn partition_usage_text(partition: &DiskPartition, units: UnitPreferences) -> String {
    match (
        partition.current_used_bytes(),
        partition.current_free_bytes(),
        partition.current_capacity_bytes(),
    ) {
        (Some(used), Some(free), Some(total)) if total > 0 => {
            let used = used.min(total);
            let percent = (used as f64 / total as f64).clamp(0.0, 1.0) * 100.0;
            format!(
                "{} · {} {} · {}",
                units.format_quantity_pair(used, total, QuantityFamily::Drive, false),
                units.format_quantity(free, QuantityFamily::Drive, false),
                t("disk.free"),
                percent_text(percent)
            )
        }
        _ => {
            if partition.device_state.status
                == taskforest_core::core::device_state::DeviceStatus::Healthy
            {
                t("disk.usage_unavailable").to_owned()
            } else {
                t(device_status_i18n_key(partition.device_state.status)).to_owned()
            }
        }
    }
}

fn partition_label(partition: &DiskPartition) -> String {
    let raw_name = partition.name.trim();
    let raw_mount = partition.mount_point.trim();
    let is_windows_path = raw_name.contains(':')
        || raw_name.starts_with('\\')
        || raw_mount.contains(':')
        || raw_mount.starts_with('\\')
        || cfg!(target_os = "windows");
    let name = raw_name.trim_start_matches("/dev/");
    let mount = raw_mount.trim_start_matches("/dev/");
    let prefix = if !is_windows_path && !name.starts_with('/') && !name.is_empty() {
        "/dev/"
    } else {
        ""
    };
    if mount.is_empty() {
        format!("{prefix}{name} · {}", t("disk.unmounted"))
    } else if partition.fs_type.is_empty() {
        if name.eq_ignore_ascii_case(mount) || name.is_empty() {
            mount.to_string()
        } else {
            format!("{prefix}{name} · {mount}")
        }
    } else if name.eq_ignore_ascii_case(mount) || name.is_empty() {
        format!("{mount} · {}", partition.fs_type)
    } else {
        format!("{prefix}{name} · {mount} · {}", partition.fs_type)
    }
}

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

/// SMART dialog body text replicating GPUI `render_smart_dialog`:
/// identity + availability rows, temperature with its critical
/// qualifier, sensor rows, endurance/spare readouts with the dialog's
/// note clauses, power-on hours in the dialog's h/yr/d spelling, and
/// the critical-warning line. `None` when the SMART section is not
/// visible for this disk.
pub(crate) fn smart_details_text(disk: &DiskMetrics) -> Option<String> {
    if !smart_section_visible(disk) {
        return None;
    }
    let mut rows = vec![
        format!(
            "{}: {}",
            t("common.disk"),
            disk.name.trim_start_matches("/dev/")
        ),
        format!(
            "{}: {}",
            t("disk.smart_status"),
            t(smart_availability_i18n_key(disk.smart_availability))
        ),
    ];
    if let Some(temperature) = disk.smart_temperature_c {
        let label = smart_temperature_label(
            t("common.temperature"),
            disk.smart_critical_warning == Some(true),
        );
        let value = match disk.smart_temp_critical_c {
            Some(critical) if critical > 0.0 => {
                format!("{temperature:.0} °C  (critical: {critical:.0} °C)")
            }
            _ => format!("{temperature:.0} °C"),
        };
        rows.push(format!("{label}: {value}"));
    }
    if let Some(critical) = disk.smart_temp_critical_c
        && disk.smart_temperature_c.is_none()
    {
        rows.push(format!("{}: {critical:.0} °C", t("disk.critical_temp")));
    }
    for (index, temperature) in disk.smart_temperature_sensors_c.iter().enumerate() {
        if temperature.is_finite() {
            rows.push(format!(
                "{} {}: {temperature:.0} °C",
                t("disk.temperature_sensor"),
                index + 1
            ));
        }
    }
    if let Some(percent) = disk.smart_percent_used {
        let value = endurance_used_readout(Some(percent), Some(t("disk.exceeded_rated_life")));
        rows.push(format!("{}: {value}", t("disk.endurance_used")));
    }
    if disk.smart_available_spare_pct.is_some() {
        let value = spare_pool_readout(disk, Some(t("disk.spare_warning_clause")));
        rows.push(format!("{}: {value}", t("disk.available_spare")));
    }
    if let Some(hours) = disk.smart_power_on_hours {
        let days = hours / 24;
        rows.push(format!(
            "{}: {hours} h  ({:.1} yr, {days} d)",
            t("disk.power_on_hours"),
            days as f64 / 365.25
        ));
    }
    if let Some(count) = disk.smart_unsafe_shutdowns {
        rows.push(format!("{}: {count}", t("disk.unsafe_shutdowns")));
    }
    if disk.smart_critical_warning == Some(true) {
        rows.push(t("disk.warning_text").to_owned());
    }
    Some(rows.join("\n"))
}
