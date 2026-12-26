//! GPU detail-page projection: identity title, VRAM vital line, and ordered stat rows mirroring GPUI `gpu_stats`.

use super::fact_icon::{fact_row, pair_row, spec_row};
use super::*;

/// The complete VRAM composition accepted by the old GPUI GPU page.
///
/// Dedicated and shared pairs are independent owner facts. The compact
/// composition is admitted only when both pairs are current; an absent pair
/// is not interpreted as an empty memory family. Other is the optional
/// residual exposed by a separate aggregate memory pair, never a guessed
/// system-RAM bucket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GpuVramOther {
    pub(crate) used: u64,
    pub(crate) total: u64,
    pub(crate) free: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GpuVramComposition {
    pub(crate) dedicated_used: u64,
    pub(crate) dedicated_total: u64,
    pub(crate) dedicated_free: u64,
    pub(crate) shared_used: u64,
    pub(crate) shared_total: u64,
    pub(crate) shared_free: u64,
    pub(crate) total_used: u64,
    pub(crate) total_capacity: u64,
    pub(crate) total_free: u64,
    pub(crate) other: Option<GpuVramOther>,
}

pub(crate) fn gpu_vram_composition(g: &GpuMetrics) -> Option<GpuVramComposition> {
    let (Some(dedicated_used), Some(dedicated_total)) = (
        g.current_dedicated_vram_used_bytes(),
        g.current_dedicated_vram_total_bytes(),
    ) else {
        return None;
    };
    let (Some(shared_used), Some(shared_total)) = (
        g.current_shared_vram_used_bytes(),
        g.current_shared_vram_total_bytes(),
    ) else {
        return None;
    };
    if dedicated_total == 0 && shared_total == 0 {
        return None;
    }
    let dedicated_used = dedicated_used.min(dedicated_total);
    let shared_used = shared_used.min(shared_total);
    let dedicated_free = dedicated_total.saturating_sub(dedicated_used);
    let shared_free = shared_total.saturating_sub(shared_used);
    let total_capacity = dedicated_total.saturating_add(shared_total);
    let total_used = dedicated_used
        .saturating_add(shared_used)
        .min(total_capacity);
    let total_free = total_capacity.saturating_sub(total_used);
    let other = match (
        g.current_memory_used_bytes(),
        g.current_memory_total_bytes(),
    ) {
        (Some(aggregate_used), Some(aggregate_total))
            if aggregate_total >= total_capacity && aggregate_used >= total_used =>
        {
            let total = aggregate_total.saturating_sub(total_capacity);
            let used = aggregate_used.saturating_sub(total_used).min(total);
            Some(GpuVramOther {
                used,
                total,
                free: total.saturating_sub(used),
            })
        }
        _ => None,
    };
    Some(GpuVramComposition {
        dedicated_used,
        dedicated_total,
        dedicated_free,
        shared_used,
        shared_total,
        shared_free,
        total_used,
        total_capacity,
        total_free,
        other,
    })
}

/// Leading numeric rate of a verbatim kernel speed string
/// (`16.0 GT/s PCIe` -> 16.0); placeholders such as `Unknown`
/// have no numeric rate and never compare.
fn link_speed_value(text: &str) -> Option<f64> {
    let prefix: String = text
        .trim()
        .chars()
        .take_while(|ch| ch.is_ascii_digit() || *ch == '.')
        .collect();
    prefix.parse().ok()
}

/// Lane count of a verbatim kernel width string (`x16`/`16` -> 16).
fn link_width_value(text: &str) -> Option<u64> {
    let trimmed = text.trim();
    let digits = trimmed
        .strip_prefix('x')
        .or_else(|| trimmed.strip_prefix('X'))
        .unwrap_or(trimmed);
    digits.parse().ok()
}

/// Whether the negotiated link sits below the device maximum on a
/// comparable axis (speed or width). An absent or unparsable side
/// never flags degradation: kernel placeholder values stay plain
/// readouts, not verdicts.
fn link_below_max(readout: &GpuLinkReadout) -> bool {
    let speed_below = match (
        readout.link_speed.as_deref().and_then(link_speed_value),
        readout.max_link_speed.as_deref().and_then(link_speed_value),
    ) {
        (Some(current), Some(max)) => current < max,
        _ => false,
    };
    let width_below = match (
        readout.link_width.as_deref().and_then(link_width_value),
        readout.max_link_width.as_deref().and_then(link_width_value),
    ) {
        (Some(current), Some(max)) => current < max,
        _ => false,
    };
    speed_below || width_below
}

pub(crate) fn gpu_detail(
    g: &GpuMetrics,
    index: usize,
    units: UnitPreferences,
    clients: &[GpuClientProcess],
    resets: &[GpuResetReadout],
    links: &[GpuLinkReadout],
) -> PerfDetailView {
    let identity = gpu_display_identity(g);
    let title = identity
        .headline
        .map_or_else(|| format!("{} {index}", t("common.gpu")), str::to_owned);
    let subtitle = identity.qualifier.unwrap_or_default().to_owned();
    let vram = gpu_vram_composition(g);
    let pair = |used: Option<u64>, total: Option<u64>| match (used, total) {
        (Some(used), Some(total)) if total > 0 => {
            Some(units.format_quantity_pair(used, total, QuantityFamily::Memory, false))
        }
        _ => None,
    };
    let mut stats: Vec<StatRow> = vec![
        fact_row(
            "device.status",
            t("device.status"),
            Some(t(device_status_i18n_key(g.device_state.status)).to_owned()),
        ),
        fact_row(
            "common.utilization",
            t("common.utilization"),
            g.current_utilization_pct().map(percent_text),
        ),
    ];
    if let Some(name) = g
        .marketing_name
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        stats.push(spec_row(
            "gpu.marketing_name",
            t("gpu.marketing_name"),
            Some(name.to_owned()),
        ));
    }
    if let Some(api) = &g.graphics_api {
        if let Some(version) = api
            .opengl_version
            .as_deref()
            .filter(|value| !value.is_empty())
        {
            stats.push(spec_row(
                "gpu.opengl_version",
                t("gpu.opengl_version"),
                Some(version.to_owned()),
            ));
        }
        if let Some(version) = api
            .vulkan_version
            .as_deref()
            .filter(|value| !value.is_empty())
        {
            stats.push(spec_row(
                "gpu.vulkan_version",
                t("gpu.vulkan_version"),
                Some(version.to_owned()),
            ));
        }
        if let Some(version) = api
            .mesa_version
            .as_deref()
            .filter(|value| !value.is_empty())
        {
            stats.push(spec_row(
                "gpu.mesa_version",
                t("gpu.mesa_version"),
                Some(version.to_owned()),
            ));
        }
    }
    if let Some(width) = g.memory_bus_width_bits.filter(|width| *width > 0) {
        stats.push(spec_row(
            "gpu.memory_bus_width",
            t("gpu.memory_bus_width"),
            Some(format!("{width} bit")),
        ));
    }
    if let Some(bandwidth) = g
        .memory_bandwidth_gbps
        .filter(|value| value.is_finite() && *value > 0.0)
    {
        stats.push(spec_row(
            "gpu.memory_bandwidth",
            t("gpu.memory_bandwidth"),
            Some(format!("{bandwidth:.1} GB/s")),
        ));
    }
    if let Some(depth) = g.queue_depth {
        stats.push(fact_row(
            "gpu.queue_depth",
            t("gpu.queue_depth"),
            Some(depth.to_string()),
        ));
    }
    if let Some(mhz) = g.current_frequency_mhz() {
        stats.push(spec_row(
            "common.clock",
            t("common.clock"),
            Some(format!("{mhz} MHz")),
        ));
    }
    if let Some(mhz) = g.current_max_frequency_mhz() {
        stats.push(spec_row(
            "gpu.max_clock",
            t("gpu.max_clock"),
            Some(format!("{mhz} MHz")),
        ));
    }
    if let Some(percentage) = g.current_idle_residency_pct() {
        stats.push(fact_row(
            "gpu.idle_residency",
            t("gpu.idle_residency"),
            Some(observed_percentage(Some(percentage))),
        ));
    }
    if let Some(w) = g.current_power_w() {
        stats.push(fact_row(
            "common.power",
            t("common.power"),
            Some(format!("{w:.1} W")),
        ));
    }
    if let Some(limit) = g
        .power_limit_w
        .filter(|value| value.is_finite() && *value > 0.0)
    {
        stats.push(fact_row(
            "gpu.power_limit",
            t("gpu.power_limit"),
            Some(format!("{limit:.1} W")),
        ));
    }
    if let Some(rpm) = g.current_fan_speed_rpm() {
        stats.push(fact_row(
            "fan.rpm",
            t("fan.rpm"),
            Some(format!("{rpm} RPM")),
        ));
    }
    if let Some(pct) = g.current_fan_speed_pct().filter(|value| value.is_finite()) {
        stats.push(fact_row("fan.pwm", t("fan.pwm"), Some(percent_text(pct))));
    }
    if let Some(d) = &g.driver {
        stats.push(spec_row(
            "common.driver",
            t("common.driver"),
            Some(d.clone()),
        ));
    }
    if let Some(version) = g
        .driver_version
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        stats.push(spec_row(
            "gpu.driver_version",
            t("gpu.driver_version"),
            Some(version.to_owned()),
        ));
    }
    if let Some(version) = g.vbios_version.as_deref().filter(|value| !value.is_empty()) {
        stats.push(spec_row(
            "gpu.vbios_version",
            t("gpu.vbios_version"),
            Some(version.to_owned()),
        ));
    }
    if let Some(value) = g.current_temperature_c() {
        stats.push(fact_row(
            "common.temperature",
            t("common.temperature"),
            Some(format!("{:.0} °C", value.round())),
        ));
    }
    if let Some(value) = pair(
        g.current_dedicated_vram_used_bytes(),
        g.current_dedicated_vram_total_bytes(),
    ) {
        stats.push(pair_row(
            "gpu.dedicated_vram",
            t("gpu.dedicated_vram"),
            Some(value),
        ));
    }
    if let Some(value) = pair(
        g.current_shared_vram_used_bytes(),
        g.current_shared_vram_total_bytes(),
    ) {
        stats.push(pair_row(
            "gpu.shared_vram",
            t("gpu.shared_vram"),
            Some(value),
        ));
    }
    if let Some(value) = pair(
        g.current_memory_used_bytes(),
        g.current_memory_total_bytes(),
    ) {
        stats.push(pair_row("gpu.vram", t("gpu.vram"), Some(value)));
    }
    for engine in &g.engines {
        stats.push(StatRow::text(
            engine.name.clone(),
            Some(observed_percentage(Some(engine.usage_pct))),
        ));
    }
    if let Some(reason) = g
        .current_throttle_reason_text()
        .filter(|reason| !reason.is_empty())
    {
        stats.push(fact_row(
            "gpu.throttling",
            t("gpu.throttling"),
            Some(reason),
        ));
    }
    if let Some(slot) = g.pci_slot.as_deref().filter(|slot| !slot.trim().is_empty()) {
        stats.push(spec_row(
            "gpu.pci_slot",
            t("gpu.pci_slot"),
            Some(slot.to_owned()),
        ));
    }
    if let Some(connected) = g.display_connected {
        stats.push(spec_row(
            "gpu.display_output",
            t("gpu.display_output"),
            Some(t(if connected { "common.yes" } else { "common.no" }).to_owned()),
        ));
    }
    // Client inventory is system-wide; the first adapter page hosts
    // it (rows carry their render-device node for attribution).
    if index == 0 && !clients.is_empty() {
        stats.push(fact_row(
            "gpu.clients",
            t("gpu.clients"),
            Some(clients.len().to_string()),
        ));
        for client in clients.iter().take(16) {
            let name = client
                .process_name
                .as_deref()
                .filter(|name| !name.is_empty())
                .map_or_else(missing_value, ToOwned::to_owned);
            let memory = client.memory_bytes.map_or_else(missing_value, |bytes| {
                units.format_quantity(bytes, QuantityFamily::Memory, false)
            });
            let device = client
                .device
                .as_deref()
                .map_or_else(missing_value, ToOwned::to_owned);
            stats.push(StatRow::text(
                format!("{} {}", client.pid, name),
                Some(format!("{device} · {memory}")),
            ));
        }
    }
    if index == 0 && !resets.is_empty() {
        stats.push(fact_row(
            "gpu.resets",
            t("gpu.resets"),
            Some(resets.len().to_string()),
        ));
        for readout in resets.iter().take(16) {
            stats.push(StatRow::text(
                format!("{} {}", readout.device, readout.source),
                Some(readout.count.to_string()),
            ));
        }
    }
    if index == 0 && !links.is_empty() {
        stats.push(fact_row(
            "gpu.links",
            t("gpu.links"),
            Some(links.len().to_string()),
        ));
        for readout in links.iter().take(16) {
            let speed = readout
                .link_speed
                .as_deref()
                .map_or_else(missing_value, ToOwned::to_owned);
            let width = readout
                .link_width
                .as_deref()
                .map_or_else(missing_value, ToOwned::to_owned);
            stats.push(StatRow::spec(
                readout.device.clone(),
                Some(format!("{speed} · {width}")),
            ));
            if readout.max_link_speed.is_some() || readout.max_link_width.is_some() {
                let max_speed = readout
                    .max_link_speed
                    .as_deref()
                    .map_or_else(missing_value, ToOwned::to_owned);
                let max_width = readout
                    .max_link_width
                    .as_deref()
                    .map_or_else(missing_value, ToOwned::to_owned);
                stats.push(StatRow::spec(
                    format!("{} · {}", readout.device, t("gpu.link_max")),
                    Some(format!("{max_speed} · {max_width}")),
                ));
            }
            if link_below_max(readout) {
                stats.push(StatRow::spec(
                    format!("{} · {}", readout.device, t("gpu.link_degraded")),
                    Some(format!("{speed} · {width}")),
                ));
            }
        }
    }
    PerfDetailView {
        gpu_vram: vram,
        ..detail(
            &format!("gpu:{}", g.device_id),
            title,
            subtitle,
            gpu_vram_vital_line(vram.as_ref(), units),
            stats,
            status_footer(g.device_state.status),
        )
    }
}

fn gpu_vram_vital_line(
    vram: Option<&GpuVramComposition>,
    units: UnitPreferences,
) -> Option<String> {
    let vram = vram?;
    let mut segments = vec![format!(
        "{} / {}",
        units.format_quantity(vram.dedicated_used, QuantityFamily::Memory, false),
        units.format_quantity(vram.dedicated_total, QuantityFamily::Memory, false)
    )];
    if vram.shared_total > 0 {
        segments.push(format!(
            "{} / {}",
            units.format_quantity(vram.shared_used, QuantityFamily::Memory, false),
            units.format_quantity(vram.shared_total, QuantityFamily::Memory, false)
        ));
    }
    Some(segments.join(" · "))
}

#[cfg(test)]
#[path = "../../../tests/headless/bridge_gpu_composition_tests.rs"]
mod tests;
