//! CPU detail-page projection: live-stats rows, static specification rows, and per-core cell labels mirroring GPUI `cpu_view` comments.

use super::fact_icon::fact_row;
use super::*;
use taskforest_core::core::metrics::{MsrReadoutSnapshot, RaplPowerSnapshot};
use taskmanager_application::i18n::{format_duration, more_rows_label};
use taskmanager_application::{MsrReadoutState, RaplPowerState};
use taskmanager_shell::presentation::msr_thermal_status_segments;

pub(crate) fn cpu_detail(
    snap: &SystemSnapshot,
    hardware: Option<&HardwareInfo>,
    units: UnitPreferences,
    msr_state: &MsrReadoutState,
    rapl_state: &RaplPowerState,
) -> PerfDetailView {
    let cpu = &snap.cpu;
    let mut stats: Vec<StatRow> = Vec::new();
    if let Some(utilization) = cpu.current_global_usage_pct() {
        stats.push(fact_row(
            "common.utilization",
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
        stats.push(fact_row("common.speed", t("common.speed"), Some(value)));
    }
    if let Some(temperature) =
        cpu_temperature_readout_for_source(cpu.current_temperature_c(), cpu.temperature_source)
    {
        stats.push(fact_row(
            "common.temperature",
            t("common.temperature"),
            Some(temperature),
        ));
        // The per-core spread is a SEPARATE fact: it gets its own line
        // under the reading instead of being glued to the value, so the
        // rail's value column stays scannable and the reader never has to
        // parse "53 °C · Avg 42 · Max 51" to learn which is the reading.
        if let Some(note) = core_temperature_note(cpu) {
            stats.push(StatRow::continuation(note));
        }
    }
    stats.push(fact_row(
        "cpu.processes",
        t("cpu.processes"),
        Some(snap.processes.to_string()),
    ));
    if let Some(threads) = snap.threads {
        stats.push(fact_row(
            "common.threads",
            t("common.threads"),
            Some(threads.to_string()),
        ));
    }
    if let Some(summary) = numa_thrashing_summary(cpu) {
        stats.push(fact_row(
            "cpu.numa_thrashing",
            t("cpu.numa_thrashing"),
            Some(summary),
        ));
        for (label, detail) in numa_thrashing_rows(cpu) {
            stats.push(StatRow::text(label, Some(detail)));
        }
    }
    if let Some(pressure) = snap.pressure.as_ref()
        && let Some(cpu_pressure) = pressure.cpu.current_value()
    {
        stats.push(fact_row(
            "perf.stall",
            t("perf.stall"),
            Some(format!(
                "some {}",
                pressure_window_values_compact_summary(&cpu_pressure.some)
            )),
        ));
        if let Some(full) = cpu_pressure.full.as_ref() {
            stats.push(fact_row(
                "perf.stall_full",
                t("perf.stall_full"),
                Some(pressure_window_values_compact_summary(full).to_owned()),
            ));
        }
    }
    if let Some(load) = snap.load_average.as_ref() {
        stats.push(fact_row(
            "system.load_normalized",
            t("system.load_normalized"),
            Some(load_average_values_compact_summary(load).to_owned()),
        ));
        stats.push(fact_row(
            "system.load_basis",
            t("system.load_basis"),
            Some(load_average_basis_summary(load).to_owned()),
        ));
    }
    stats.push(fact_row(
        "common.up_time",
        t("common.up_time"),
        Some(format_duration(snap.uptime_secs)),
    ));
    stats.extend(package_power_rows(rapl_state));
    if let Some(audit) = snap.display_backlights.as_ref() {
        stats.push(fact_row(
            "power.backlight",
            t("power.backlight"),
            Some(display_backlight_audit_summary(audit)),
        ));
        let displays = hardware.map_or(&[][..], |info| info.displays.as_slice());
        for (label, detail) in display_backlight_audit_rows(audit, displays) {
            stats.push(StatRow::text(label, Some(detail)));
        }
    }
    if let Some(audit) = snap.usb_runtime_pm.as_ref() {
        stats.push(fact_row(
            "power.usb_pm",
            t("power.usb_pm"),
            Some(usb_runtime_pm_summary(audit)),
        ));
        for (label, detail) in usb_runtime_pm_rows(audit) {
            stats.push(StatRow::text(label, Some(detail)));
        }
    }
    if let Some(audit) = snap.sleep_inhibitors.as_ref() {
        stats.push(fact_row(
            "power.sleep_inhibitors",
            t("power.sleep_inhibitors"),
            Some(sleep_inhibit_audit_summary(audit)),
        ));
        for (label, detail) in sleep_inhibit_audit_rows(audit) {
            stats.push(StatRow::text(label, Some(detail)));
        }
    }
    stats.extend(msr_rows(msr_state));
    stats.extend(numa_memory_rows(cpu, units));
    if let Some(hardware) = hardware {
        // These are facts about the device, not live readings: the renderer
        // keeps them below the live section.
        for (label, value) in cpu_spec_rows(cpu, hardware, units, msr_state) {
            stats.push(StatRow::spec(label, Some(value)));
        }
    }
    let core_count = cpu.current_core_usage_len().max(1);
    // The per-core chart shows live utilization as its value, so the label
    // carries only the context the value does not: frequency and temperature.
    let core_labels = (0..core_count)
        .map(|index| {
            per_core_spec_label(
                cpu.current_core_temperature_c(index),
                cpu.current_core_frequency_mhz(index),
            )
        })
        .collect();
    let core_types = hardware.map_or_else(Vec::new, |info| info.cpu_types.clone());
    PerfDetailView {
        core_labels,
        core_types,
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

fn per_core_spec_label(temperature_value: Option<f32>, frequency_mhz: Option<u64>) -> String {
    let frequency = frequency_mhz.map(|value| gigahertz(value as f64));
    let temperature = temperature_value
        .filter(|value| value.is_finite())
        .map(temperature_c);
    let mut parts = Vec::with_capacity(2);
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
    msr_state: &MsrReadoutState,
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
    if let Some(enabled) = cpu.performance_policy.boost_enabled {
        rows.push((
            t("cpu.boost").to_owned(),
            t(if enabled {
                "common.enabled"
            } else {
                "common.disabled"
            })
            .to_owned(),
        ));
    }
    if let Some(max_mhz) = cpu.performance_policy.boost_max_frequency_mhz {
        rows.push((t("cpu.boost_max").to_owned(), format!("{max_mhz} MHz")));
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
    for (label, value) in cpu_softirq_rows(cpu) {
        rows.push((label, value));
    }
    if let Some(throttle) = cpu_thermal_throttle_summary(cpu) {
        rows.push((t("cpu.thermal_throttle").to_owned(), throttle));
    }
    for segment in msr_thermal_status_segments(msr_state) {
        rows.push((t("cpu.thermal_status").to_owned(), segment));
    }
    let missing = missing_value();
    rows.retain(|(_, value)| !value.trim().is_empty() && value != &missing);
    rows
}

/// Package-power section rows (GPUI `package_power_model` + section
/// render): only an accepted payload (Ready / Loading-with-last-good)
/// contributes rows; every other state renders no section in the
/// details panel. Capped at GPUI's three visible rows plus the
/// more-rows line; an accepted empty payload renders the typed
/// none line under the heading label.
/// Per-NUMA-node local-memory capacity and hit-ratio rows folded from
/// each package's typed facts, keyed by every node identity the
/// package reports (primary node, package id when unreported). The
/// capacity stays the package total across its nodes — never a
/// fabricated per-node split. Unobserved facts contribute no row.
fn numa_memory_rows(cpu: &CpuMetrics, units: UnitPreferences) -> Vec<StatRow> {
    let mut rows = Vec::new();
    for package in &cpu.packages {
        let node = if package.numa_node_ids.is_empty() {
            package
                .numa_node_id
                .unwrap_or(package.package_id)
                .to_string()
        } else {
            package
                .numa_node_ids
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        if let Some(bytes) = package.local_memory_bytes {
            rows.push(fact_row(
                "cpu.numa_local_memory",
                t("cpu.numa_local_memory").replace("{id}", &node),
                Some(units.format_quantity(bytes, QuantityFamily::Memory, false)),
            ));
        }
        if let Some(ratio) = package.numa_hit_ratio_pct {
            rows.push(fact_row(
                "cpu.numa_hit_ratio",
                t("cpu.numa_hit_ratio").replace("{id}", &node),
                Some(percent_text(ratio)),
            ));
        }
    }
    rows
}

fn package_power_rows(state: &RaplPowerState) -> Vec<StatRow> {
    let snapshot: &RaplPowerSnapshot = match state {
        RaplPowerState::Ready(ready) => &ready.snapshot,
        RaplPowerState::Loading {
            last_good: Some(ready),
            ..
        } => &ready.snapshot,
        _ => return Vec::new(),
    };
    let rows: Vec<(String, String)> = snapshot
        .packages
        .iter()
        .map(|row| (row.name.clone(), format!("{:.1} W", row.power_w)))
        .collect();
    if rows.is_empty() {
        return vec![fact_row(
            "cpu.package_power",
            t("cpu.package_power"),
            Some(t("cpu.package_power_none").to_owned()),
        )];
    }
    const MAX_VISIBLE_PACKAGE_ROWS: usize = 3;
    let visible = rows.len().min(MAX_VISIBLE_PACKAGE_ROWS);
    let mut out: Vec<StatRow> = rows
        .into_iter()
        .take(visible)
        .map(|(label, value)| StatRow::text(label, Some(value)))
        .collect();
    let hidden = snapshot.packages.len().saturating_sub(visible);
    if hidden > 0 {
        out.push(fact_row(
            "cpu.package_power",
            t("cpu.package_power"),
            Some(more_rows_label(hidden)),
        ));
    }
    out
}

/// MSR-readout section rows (GPUI `msr_readouts_model` + `fact_rows`):
/// one row per real register fact, node by node; capped at GPUI's five
/// visible rows plus the more-rows line. Non-ready states render no
/// section rows.
fn msr_rows(state: &MsrReadoutState) -> Vec<StatRow> {
    let snapshot: &MsrReadoutSnapshot = match state {
        MsrReadoutState::Ready(ready) => &ready.snapshot,
        MsrReadoutState::Loading {
            last_good: Some(ready),
            ..
        } => &ready.snapshot,
        _ => return Vec::new(),
    };
    let mut rows: Vec<(String, String)> = Vec::new();
    for readout in &snapshot.packages {
        let node = format!("CPU {}", readout.cpu);
        let push = |key: &'static str, value: String, rows: &mut Vec<(String, String)>| {
            rows.push((format!("{node} · {}", t(key)), value));
        };
        if let Some(temperature) = readout.temperature_c {
            push(
                "cpu.msr_temperature",
                format!("{temperature:.1} °C"),
                &mut rows,
            );
        }
        if let Some(multiplier) = readout.multiplier {
            push(
                "cpu.msr_multiplier",
                format!("\u{00d7}{multiplier:.1}"),
                &mut rows,
            );
        }
        if let Some(minimum) = readout.multiplier_min {
            push(
                "cpu.msr_multiplier_min",
                format!("\u{00d7}{minimum:.1}"),
                &mut rows,
            );
        }
        if let Some(maximum) = readout.multiplier_max {
            push(
                "cpu.msr_multiplier_max",
                format!("\u{00d7}{maximum:.1}"),
                &mut rows,
            );
        }
        if let Some(vcore) = readout.vcore_v {
            push("cpu.msr_vcore", format!("{vcore:.3} V"), &mut rows);
        }
    }
    if rows.is_empty() {
        return vec![fact_row(
            "cpu.msr_readouts",
            t("cpu.msr_readouts"),
            Some(t("cpu.msr_readouts_none").to_owned()),
        )];
    }
    const MAX_VISIBLE_MSR_ROWS: usize = 5;
    let visible = rows.len().min(MAX_VISIBLE_MSR_ROWS);
    let hidden = rows.len() - visible;
    let mut out: Vec<StatRow> = rows
        .into_iter()
        .take(visible)
        .map(|(label, value)| StatRow::text(label, Some(value)))
        .collect();
    if hidden > 0 {
        out.push(fact_row(
            "cpu.msr_readouts",
            t("cpu.msr_readouts"),
            Some(more_rows_label(hidden)),
        ));
    }
    out
}
