//! CPU detail-page projection: live-stats rows, static specification rows, and per-core cell labels mirroring GPUI `cpu_view` comments.

use super::*;
use taskmanager_application::i18n::format_duration;

pub(crate) fn cpu_detail(
    snap: &SystemSnapshot,
    hardware: Option<&HardwareInfo>,
    units: UnitPreferences,
) -> PerfDetailView {
    let cpu = &snap.cpu;
    let mut stats: Vec<StatRow> = Vec::new();
    if let Some(utilization) = cpu.current_global_usage_pct() {
        stats.push(StatRow::text(
            t("common.utilization"),
            Some(percent_text(utilization)),
        ));
    }
    if let Some(speed) =
        cpu_frequency_readout_for_source(cpu.current_frequency_mhz(), cpu.frequency_source)
    {
        let value = match cpu
            .frequency_source
            .is_bogomips()
            .then(|| t("cpu.frequency_bogomips"))
        {
            Some(note) => format!("{speed} · {note}"),
            None => speed,
        };
        stats.push(StatRow::text(t("common.speed"), Some(value)));
    }
    if let Some(temperature) =
        cpu_temperature_readout_for_source(cpu.current_temperature_c(), cpu.temperature_source)
    {
        let value = match core_temperature_note(cpu) {
            Some(note) => format!("{temperature} · {note}"),
            None => temperature,
        };
        stats.push(StatRow::text(t("common.temperature"), Some(value)));
    }
    stats.push(StatRow::text(
        t("cpu.processes"),
        Some(snap.processes.to_string()),
    ));
    if let Some(threads) = snap.threads {
        stats.push(StatRow::text(
            t("common.threads"),
            Some(threads.to_string()),
        ));
    }
    if let Some(pressure) = snap.pressure.as_ref()
        && let Some(cpu_pressure) = pressure.cpu.current_value()
    {
        stats.push(StatRow::text(
            t("perf.stall"),
            Some(format!(
                "some {}",
                pressure_window_values_compact_summary(&cpu_pressure.some)
            )),
        ));
        if let Some(full) = cpu_pressure.full.as_ref() {
            stats.push(StatRow::text(
                t("perf.stall_full"),
                Some(pressure_window_values_compact_summary(full).to_owned()),
            ));
        }
    }
    if let Some(load) = snap.load_average.as_ref() {
        stats.push(StatRow::text(
            t("system.load_normalized"),
            Some(load_average_values_compact_summary(load).to_owned()),
        ));
        stats.push(StatRow::text(
            t("system.load_basis"),
            Some(load_average_basis_summary(load).to_owned()),
        ));
    }
    stats.push(StatRow::text(
        t("common.up_time"),
        Some(format_duration(snap.uptime_secs)),
    ));
    if let Some(hardware) = hardware {
        for (label, value) in cpu_spec_rows(cpu, hardware, units) {
            stats.push(StatRow::text(label, Some(value)));
        }
    }
    let core_count = cpu.current_core_usage_len().max(1);
    let core_labels = (0..core_count)
        .map(|index| {
            per_core_cell_label(
                cpu.current_core_usage_pct(index),
                cpu.current_core_temperature_c(index),
                cpu.current_core_frequency_mhz(index),
            )
        })
        .collect();
    PerfDetailView {
        core_labels,
        ..detail(
            "cpu",
            t("common.cpu").to_owned(),
            cpu_brand(cpu),
            None,
            stats,
            None,
        )
    }
}

fn cpu_brand(cpu: &CpuMetrics) -> String {
    cpu.brand
        .as_deref()
        .map(str::trim)
        .filter(|brand| !brand.is_empty())
        .map_or_else(missing_value, str::to_string)
}

fn cpu_frequency_readout_for_source(
    frequency_value: Option<u64>,
    source: CpuFrequencySource,
) -> Option<String> {
    match (frequency_value, source) {
        (Some(value), CpuFrequencySource::BogoMips) => Some(format!("{value}.00 BogoMIPS")),
        (Some(value), CpuFrequencySource::Native) => Some(gigahertz(value as f64)),
        (None, _) => None,
    }
}

fn cpu_temperature_readout_for_source(
    temperature_c: Option<f32>,
    source: taskforest_core::core::metrics::CpuTemperatureSource,
) -> Option<String> {
    let temperature = temperature_c?;
    let readout = format!("{:.0} °C", temperature.round());
    match source.qualifier_note_key() {
        Some(key) => Some(format!("{readout} · {}", t(key))),
        None => Some(readout),
    }
}

fn core_temperature_note(cpu: &CpuMetrics) -> Option<String> {
    let reporting: Vec<f32> = (0..cpu.current_core_temperature_len())
        .filter_map(|index| cpu.current_core_temperature_c(index))
        .collect();
    if reporting.len() < 2 {
        return None;
    }
    let average = reporting.iter().copied().sum::<f32>() / reporting.len() as f32;
    let maximum = reporting.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let minimum = reporting.iter().copied().fold(f32::INFINITY, f32::min);
    Some(if (maximum - minimum) < 1.0 {
        format!("{} {:.0} °C", t("common.cores"), maximum.round())
    } else {
        format!(
            "{} {:.0} · {} {:.0} °C",
            t("common.avg"),
            average.round(),
            t("common.max"),
            maximum.round()
        )
    })
}

fn per_core_cell_label(
    usage_pct: Option<f32>,
    temperature_value: Option<f32>,
    frequency_mhz: Option<u64>,
) -> String {
    let usage = usage_pct
        .filter(|value| value.is_finite())
        .map(percent_text);
    let frequency = frequency_mhz.map(|value| gigahertz(value as f64));
    let temperature = temperature_value
        .filter(|value| value.is_finite())
        .map(temperature_c);
    let mut parts = Vec::with_capacity(3);
    parts.extend(usage);
    parts.extend(frequency);
    parts.extend(temperature);
    if parts.is_empty() {
        missing_value()
    } else {
        parts.join(" · ")
    }
}

/// Static CPU specification rows (GPUI `cpu_spec_rows` minus the
/// escalation-backed thermal-status segments, which have no NSH lane).
fn cpu_spec_rows(
    cpu: &CpuMetrics,
    hardware: &HardwareInfo,
    units: UnitPreferences,
) -> Vec<(String, String)> {
    let cache = |kb: Option<u64>| -> String {
        // `*_cache_kb` is KiB; the quantity ladder takes bytes.
        kb.map_or_else(missing_value, |v| {
            units.format_quantity(v.saturating_mul(1024), QuantityFamily::Memory, false)
        })
    };
    let base_speed = hardware
        .base_freq_mhz
        .map_or_else(missing_value, |mhz| gigahertz(mhz as f64));
    let multiplier = cpu
        .clock_multiplier(hardware.base_freq_mhz)
        .map_or_else(missing_value, |multiplier| {
            format!("\u{00d7}{multiplier:.1}")
        });
    let mut rows: Vec<(String, String)> = Vec::new();
    if let Some(codename) = hardware.cpu_identity.codename() {
        rows.push((t("system.cpu_codename").to_owned(), codename.to_string()));
    }
    if let Some(process) = hardware.cpu_identity.process_node() {
        rows.push((t("system.cpu_process").to_owned(), process.to_string()));
    }
    if let Some(vendor) = hardware.cpu_identity.vendor_id.as_deref() {
        rows.push((t("system.cpu_vendor").to_owned(), vendor.to_owned()));
    }
    if let Some(code) = hardware.cpu_identity.code() {
        rows.push((t("system.cpu_identity").to_owned(), code));
    }
    rows.push((t("cpu.base_speed").to_owned(), base_speed));
    if let Some(power_limits) = cpu_power_limits_summary(cpu) {
        rows.push((t("cpu.power_limits").to_owned(), power_limits));
    }
    rows.extend([
        (t("cpu.multiplier").to_owned(), multiplier),
        (
            t("common.sockets").to_owned(),
            hardware
                .sockets
                .map_or_else(missing_value, |count| count.to_string()),
        ),
        (
            t("common.cores").to_owned(),
            cpu.physical_cores
                .map_or_else(missing_value, |cores| cores.to_string()),
        ),
    ]);
    let core = &hardware.core_breakdown;
    if core.e_cores != 0 || core.lp_cores != 0 {
        for (key, count) in [
            ("cpu.performance_cores", core.p_cores),
            ("cpu.efficiency_cores", core.e_cores),
            ("cpu.low_power_cores", core.lp_cores),
        ] {
            if count > 0 {
                rows.push((t(key).to_owned(), count.to_string()));
            }
        }
    }
    rows.extend([
        (
            t("cpu.logical_processors").to_owned(),
            cpu.logical_cores
                .map_or_else(missing_value, |cores| cores.to_string()),
        ),
        (
            t("common.virtualization").to_owned(),
            hardware
                .virt
                .clone()
                .unwrap_or_else(|| t("common.none").to_owned()),
        ),
        (
            t("common.l1_data_cache").to_owned(),
            cache(cpu.l1d_cache_kb),
        ),
        (
            t("common.l1_instruction_cache").to_owned(),
            cache(cpu.l1i_cache_kb),
        ),
        (t("common.l2_cache").to_owned(), cache(cpu.l2_cache_kb)),
        (t("common.l3_cache").to_owned(), cache(cpu.l3_cache_kb)),
    ]);
    if let Some(driver) = &cpu.performance_policy.frequency_implementation {
        rows.push((t("cpu.cpufreq_driver").to_owned(), driver.clone()));
    }
    if let Some(governor) = &cpu.performance_policy.active_policy {
        rows.push((t("cpu.cpufreq_governor").to_owned(), governor.clone()));
    }
    if let Some(preference) = &cpu.performance_policy.energy_preference {
        rows.push((t("cpu.power_preference").to_owned(), preference.clone()));
    }
    if let Some(topology) = cpu_topology_summary(cpu) {
        rows.push((t("cpu.topology").to_owned(), topology));
    }
    if let Some(idle_states) = cpu_idle_state_summary(cpu) {
        rows.push((t("cpu.idle_states").to_owned(), idle_states));
    }
    if let Some(interrupts) = cpu_interrupt_summary(cpu) {
        rows.push((t("cpu.interrupts").to_owned(), interrupts));
    }
    if let Some(throttle) = cpu_thermal_throttle_summary(cpu) {
        rows.push((t("cpu.thermal_throttle").to_owned(), throttle));
    }
    let missing = missing_value();
    rows.retain(|(_, value)| !value.trim().is_empty() && value != &missing);
    rows
}
