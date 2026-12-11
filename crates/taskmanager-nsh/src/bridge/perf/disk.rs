//! Disk detail-page projection: capacity vital line, ordered stat rows, SMART temperature trend, and status footer mirroring GPUI `disk_stats`.

use super::*;

pub(crate) fn disk_detail(
    d: &DiskMetrics,
    units: UnitPreferences,
    temperature_samples: &[f32],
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
        StatRow::text(
            t("common.type"),
            (!d.disk_type.trim().is_empty()).then(|| d.disk_type.trim().to_string()),
        ),
        StatRow::text(
            t("disk.filesystem"),
            (!d.fs_type.trim().is_empty()).then(|| d.fs_type.trim().to_string()),
        ),
    ];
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
