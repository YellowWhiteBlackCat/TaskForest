//! Performance sidebar caption projections.
//!
//! One row per device (CPU, memory, each disk/NIC/GPU/battery/fan) with
//! the two caption lines GPUI's `sidebar/captions.rs` projects: category
//! switches are the fallback visibility policy, a concrete-device
//! override wins, and the persisted order applies last. Captions go
//! through the same shared quantity/percentage owners; the device status
//! badge lands on the second line when not healthy (disks carry only the
//! effective SMART badge, mirroring GPUI).

use taskforest_core::core::config::sidebar::{
    normalize_sidebar_preferences, ordered_indices, visible_with_override,
};
use taskforest_core::core::config::{Config, DeviceVisibilityPreferences};
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::t;
use taskmanager_shell::ShellApp;
use taskmanager_shell::presentation::device_status_i18n_key;
use taskmanager_shell::presentation::effective_smart_status;
use taskmanager_shell::presentation::gigahertz;
use taskmanager_shell::presentation::gpu_display_identity;
use taskmanager_shell::presentation::missing_value;
use taskmanager_shell::presentation::observed_percentage;
use taskmanager_shell::presentation::optional_wifi_signal_quality_percent;
use taskmanager_shell::presentation::smart::smart_section_visible;

use super::cells::SidebarDeviceView;
use super::devices::{DynamicFamily, device_samples, dynamic_samples, network_category};
use super::projections::sparkline;

/// Visible Performance sidebar devices in persisted order: category
/// switches are the fallback policy, a concrete-device override wins,
/// and captions mirror GPUI's `sidebar/captions.rs` projections one for
/// one (cpu brand + usage/freq/temp line, memory used/total + percent,
/// disk activity caption, network send/recv caption, GPU VRAM +
/// utilization/VRAM%/temp/power lines, battery capacity, fan RPM) —
/// through the same shared quantity/percentage owners, with the device
/// status badge appended to the second line when not healthy.
pub(super) fn sidebar_devices(
    snapshot: Option<&SystemSnapshot>,
    config: &Config,
    units: UnitPreferences,
    shell: &ShellApp,
    cpu_samples: &[f32],
    mem_samples: &[f32],
    edit_mode: bool,
) -> Vec<SidebarDeviceView> {
    let (order, overrides) =
        normalize_sidebar_preferences(&config.sidebar_order, &config.sidebar_device_overrides);
    let visibility = DeviceVisibilityPreferences::from_config(config);
    let mut entries: Vec<SidebarEntry> = Vec::new();
    let history = &shell.history.store().system_history;
    let (cpu_title, cpu_cap2) = match snapshot {
        Some(snap) => cpu_caption(snap),
        None => ("—".to_owned(), "—".to_owned()),
    };
    entries.push(SidebarEntry {
        key: "cpu".to_owned(),
        fallback_visible: visibility.cpu,
        title: t("common.cpu").to_owned(),
        cap1: cpu_title,
        cap2: cpu_cap2,
        spark: sparkline(cpu_samples),
        status: taskforest_core::core::device_state::DeviceStatus::Healthy,
    });
    let (mem_cap1, mem_cap2) = match snapshot {
        Some(snap) => mem_caption(snap, units),
        None => ("—".to_owned(), "—".to_owned()),
    };
    entries.push(SidebarEntry {
        key: "memory".to_owned(),
        fallback_visible: visibility.memory,
        title: t("common.memory").to_owned(),
        cap1: mem_cap1,
        cap2: mem_cap2,
        spark: sparkline(mem_samples),
        status: taskforest_core::core::device_state::DeviceStatus::Healthy,
    });
    if let Some(snap) = snapshot {
        for disk in &snap.disks {
            let title = if disk.model.is_empty() {
                let base = clean_disk_name(&disk.name);
                format!("{} ({base})", t("sidebar.drive"))
            } else {
                disk.model.clone()
            };
            let spark = sparkline(&device_samples(
                history,
                &format!("disk:{}", disk.device_id),
                disk.device_generation.get(),
            ));
            let base = clean_disk_name(&disk.name);
            let mut disk_cap2 = match disk.smart_temperature_c {
                Some(temp) if temp > 0.0 => {
                    format!("{base}  ·  {}  ·  {:.0} °C", disk.disk_type, temp.round())
                }
                _ => format!("{base}  ·  {}", disk.disk_type),
            };
            if smart_section_visible(disk) {
                append_status_badge(&mut disk_cap2, effective_smart_status(disk));
            }
            entries.push(SidebarEntry {
                key: format!("disk:{}", disk.device_id),
                fallback_visible: visibility.disks,
                title,
                cap1: disk_activity_caption(disk, units),
                cap2: disk_cap2,
                spark,
                // GPUI appends only the effective SMART badge (above, when
                // the SMART section is visible) — never the generic device
                // status on top of it.
                status: taskforest_core::core::device_state::DeviceStatus::Healthy,
            });
        }
        for net in &snap.networks {
            let spark = sparkline(&device_samples(
                history,
                &format!("network:{}", net.device_id),
                net.device_generation.get(),
            ));
            entries.push(SidebarEntry {
                key: format!("network:{}", net.device_id),
                fallback_visible: visibility.network_visible(net.adapter_type()),
                title: format!(
                    "{} ({})",
                    t(network_category(net.adapter_type())),
                    net.interface_name
                ),
                cap1: network_rate_caption(net, units),
                cap2: nic_caption_line2(net),
                spark,
                status: net.device_state.status,
            });
        }
        for (gpu_index, gpu) in snap.gpu.iter().enumerate() {
            let spark = sparkline(&device_samples(
                history,
                &format!("gpu:{}", gpu.device_id),
                gpu.device_generation.get(),
            ));
            entries.push(SidebarEntry {
                key: format!("gpu:{}", gpu.device_id),
                fallback_visible: visibility.gpus,
                title: {
                    let identity = gpu_display_identity(gpu);
                    identity
                        .headline
                        .map_or_else(|| format!("{} {gpu_index}", t("common.gpu")), str::to_owned)
                },
                cap1: gpu_caption_line1(gpu, units),
                cap2: gpu_caption_line2(gpu),
                spark,
                status: gpu.device_state.status,
            });
        }
        if let Some(powers) = shell.projection().power_supplies.as_ref() {
            for (battery_index, battery) in powers.batteries.iter().enumerate() {
                entries.push(SidebarEntry {
                    key: format!("battery:{}", battery.id),
                    fallback_visible: true,
                    title: battery_heading(battery, battery_index),
                    cap1: battery_capacity_caption(battery),
                    cap2: battery.status.clone(),
                    spark: sparkline(&dynamic_samples(
                        shell,
                        DynamicFamily::BatteryCapacity,
                        &battery.id,
                        battery.device_generation.get(),
                    )),
                    status: battery.device_state.status,
                });
            }
        }
        if let Some(sensors) = shell.projection().sensors.as_ref() {
            for (fan_index, reading) in sensors
                .readings
                .iter()
                .filter(|reading| {
                    reading.quantity() == &taskforest_core::core::sensors::SensorQuantity::FanSpeed
                })
                .enumerate()
            {
                entries.push(SidebarEntry {
                    key: format!("fan:{}", reading.id()),
                    fallback_visible: true,
                    title: format!("{} {}", t("common.fan"), fan_index + 1),
                    cap1: fan_speed_caption(reading),
                    cap2: reading.label().to_owned(),
                    spark: sparkline(&dynamic_samples(
                        shell,
                        DynamicFamily::FanRpm,
                        reading.id(),
                        reading.device_generation().get(),
                    )),
                    status: reading.state().status,
                });
            }
        }
    }
    let mut visible: Vec<SidebarDeviceView> = entries
        .into_iter()
        .map(|entry| {
            let mut cap2 = entry.cap2;
            append_status_badge(&mut cap2, entry.status);
            SidebarDeviceView {
                visible: visible_with_override(&entry.key, entry.fallback_visible, &overrides),
                key: entry.key,
                title: entry.title,
                cap1: entry.cap1,
                cap2,
                spark: entry.spark,
            }
        })
        .filter(|row| edit_mode || row.visible)
        .collect();
    let keys: Vec<String> = visible.iter().map(|row| row.key.clone()).collect();
    let indices = ordered_indices(&keys, &order);
    let mut ordered = Vec::with_capacity(visible.len());
    let mut taken = vec![false; visible.len()];
    for index in indices {
        ordered.push(std::mem::replace(
            &mut visible[index],
            SidebarDeviceView {
                key: String::new(),
                title: String::new(),
                cap1: String::new(),
                cap2: String::new(),
                spark: String::new(),
                visible: false,
            },
        ));
        taken[index] = true;
    }
    let _ = taken;
    ordered
}

/// Intermediate sidebar row before override/order resolution.
struct SidebarEntry {
    key: String,
    fallback_visible: bool,
    title: String,
    cap1: String,
    cap2: String,
    spark: String,
    status: taskforest_core::core::device_state::DeviceStatus,
}

fn clean_disk_name(name: &str) -> String {
    name.trim_start_matches("/dev/")
        .trim_end_matches('\\')
        .to_string()
}

fn disk_activity_caption(
    disk: &taskforest_core::core::metrics::DiskMetrics,
    units: UnitPreferences,
) -> String {
    use taskforest_core::core::units::QuantityFamily;
    let active = observed_percentage(disk.current_active_time_pct());
    let rate = match (
        disk.current_read_bytes_per_sec(),
        disk.current_write_bytes_per_sec(),
    ) {
        (Some(read), Some(write)) => {
            units.format_quantity(read.saturating_add(write), QuantityFamily::Drive, true)
        }
        _ => missing_value(),
    };
    format!("{active}  ·  {rate}")
}

fn network_rate_caption(
    net: &taskforest_core::core::metrics::NetworkMetrics,
    units: UnitPreferences,
) -> String {
    use taskforest_core::core::units::QuantityFamily;
    let tx = net
        .current_tx_bytes_per_sec()
        .map_or_else(missing_value, |value| {
            units.format_quantity(value, QuantityFamily::Network, true)
        });
    let rx = net
        .current_rx_bytes_per_sec()
        .map_or_else(missing_value, |value| {
            units.format_quantity(value, QuantityFamily::Network, true)
        });
    format!(
        "{} {}  {} {}",
        t("sidebar.send_label"),
        tx,
        t("sidebar.recv_label"),
        rx
    )
}

fn battery_heading(battery: &taskforest_core::core::BatteryInfo, index: usize) -> String {
    if battery.model_name.is_empty() {
        if battery.display_name.is_empty() {
            format!("{} {}", t("common.battery"), index)
        } else {
            battery.display_name.clone()
        }
    } else {
        battery.model_name.clone()
    }
}

fn nic_caption_line2(net: &taskforest_core::core::metrics::NetworkMetrics) -> String {
    use taskforest_core::core::metrics::NetworkAdapterType;
    use taskforest_core::core::percent::percent_text;
    let mut parts: Vec<String> = Vec::new();
    if net.adapter_type() == NetworkAdapterType::WiFi {
        if let Some(ssid) = net.current_ssid()
            && !ssid.is_empty()
        {
            parts.push(ssid.to_string());
        }
        if let Some(pct) = optional_wifi_signal_quality_percent(net.current_signal_dbm()) {
            parts.push(percent_text(pct));
        }
    } else {
        parts.push((*net.interface_name).to_owned());
    }
    if let Some(link) = net.current_link_speed_mbps() {
        parts.push(format!("{link} Mbps"));
    }
    if parts.is_empty() {
        net.ipv4_addr
            .as_deref()
            .map(str::to_owned)
            .unwrap_or_else(|| (*net.interface_name).to_owned())
    } else {
        parts.join("  ·  ")
    }
}

fn battery_capacity_caption(battery: &taskforest_core::core::BatteryInfo) -> String {
    observed_percentage(battery.current_capacity_pct().map(f32::from))
}

fn fan_speed_caption(reading: &taskforest_core::core::SensorReading) -> String {
    reading
        .current_number()
        .map_or_else(missing_value, |value| format!("{value:.0} RPM"))
}

fn cpu_caption(snap: &SystemSnapshot) -> (String, String) {
    let cpu = &snap.cpu;
    let brand = cpu
        .brand
        .as_deref()
        .map(str::trim)
        .filter(|brand| !brand.is_empty())
        .map_or_else(missing_value, str::to_string);
    let usage = observed_percentage(cpu.current_global_usage_pct());
    let freq_str = cpu.current_frequency_mhz().map(|mhz| {
        if mhz >= 1000 {
            gigahertz(mhz as f64)
        } else {
            format!("{mhz} MHz")
        }
    });
    let mut line2 = match (cpu.current_temperature_c(), freq_str) {
        (Some(temp), Some(freq)) => format!("{usage}  {freq} ({:.0} °C)", temp.round()),
        (Some(temp), None) => format!("{usage} ({:.0} °C)", temp.round()),
        (None, Some(freq)) => format!("{usage}  {freq}"),
        (None, None) => usage,
    };
    let mut min = f32::INFINITY;
    let mut max = f32::NEG_INFINITY;
    for index in 0..cpu.current_core_temperature_len() {
        if let Some(temp) = cpu.current_core_temperature_c(index) {
            min = min.min(temp);
            max = max.max(temp);
        }
    }
    if min.is_finite() {
        if (max - min).abs() < 0.5 {
            line2.push_str(&format!("  ·  cores {:.0} °C", min.round()));
        } else {
            line2.push_str(&format!(
                "  ·  cores {:.0}..{:.0} °C",
                min.round(),
                max.round()
            ));
        }
    }
    (brand, line2)
}

fn mem_caption(snap: &SystemSnapshot, units: UnitPreferences) -> (String, String) {
    use taskforest_core::core::units::QuantityFamily;
    let m = &snap.memory;
    let used = m.current_used_bytes().map_or_else(missing_value, |value| {
        units.format_quantity(value, QuantityFamily::Memory, false)
    });
    let total = m.current_total_bytes().map_or_else(missing_value, |value| {
        units.format_quantity(value, QuantityFamily::Memory, false)
    });
    (
        format!("{used} / {total}"),
        observed_percentage(m.used_percentage_observed()),
    )
}

fn append_status_badge(
    caption: &mut String,
    status: taskforest_core::core::device_state::DeviceStatus,
) {
    use taskforest_core::core::device_state::DeviceStatus;
    if status == DeviceStatus::Healthy {
        return;
    }
    if !caption.is_empty() {
        caption.push_str("  ·  ");
    }
    caption.push_str(t(device_status_i18n_key(status)));
}

fn gpu_caption_line1(
    gpu: &taskforest_core::core::metrics::GpuMetrics,
    units: UnitPreferences,
) -> String {
    use taskforest_core::core::units::QuantityFamily;
    let (vram_used, vram_total) = gpu_vram_pair(gpu);
    if let (Some(used), Some(total)) = (vram_used, vram_total)
        && total > 0
    {
        return format!(
            "VRAM {} / {}",
            units.format_quantity(used, QuantityFamily::Memory, false),
            units.format_quantity(total, QuantityFamily::Memory, false)
        );
    }
    if let Some(total) = vram_total
        && total > 0
    {
        return format!(
            "VRAM {}",
            units.format_quantity(total, QuantityFamily::Memory, false)
        );
    }
    match (gpu.current_frequency_mhz(), gpu.current_max_frequency_mhz()) {
        (Some(cur), Some(max)) if max > 0 => format!("{cur} / {max} MHz"),
        (Some(cur), _) => format!("{cur} MHz"),
        _ => gpu
            .driver
            .as_deref()
            .map_or_else(String::new, |driver| format!("Driver {driver}")),
    }
}

fn gpu_caption_line2(gpu: &taskforest_core::core::metrics::GpuMetrics) -> String {
    use taskforest_core::core::percent::percent_text;
    use taskforest_core::core::units::bytes_percent;
    let mut parts = Vec::new();
    if let Some(util) = gpu.current_utilization_pct() {
        parts.push(percent_text(util));
    }
    let (vram_used, vram_total) = gpu_vram_pair(gpu);
    if let (Some(used), Some(total)) = (vram_used, vram_total)
        && let Some(pct) = bytes_percent(used, total)
    {
        parts.push(format!("VRAM {}", percent_text(pct.min(100.0))));
    }
    if let Some(temp) = gpu.current_temperature_c() {
        parts.push(format!("{:.0} °C", temp.round()));
    }
    if let Some(power) = gpu.current_power_w()
        && power > 0.0
    {
        parts.push(format!("{:.0} W", power));
    }
    if parts.is_empty() {
        observed_percentage(gpu.current_utilization_pct())
    } else {
        parts.join("  ·  ")
    }
}

fn gpu_vram_pair(gpu: &taskforest_core::core::metrics::GpuMetrics) -> (Option<u64>, Option<u64>) {
    if let (Some(used), Some(total)) = (
        gpu.current_dedicated_vram_used_bytes(),
        gpu.current_dedicated_vram_total_bytes(),
    ) && total > 512 * 1024 * 1024
    {
        (Some(used), Some(total))
    } else if let (Some(used), Some(total)) = (
        gpu.current_memory_used_bytes(),
        gpu.current_memory_total_bytes(),
    ) && total > 0
    {
        (Some(used), Some(total))
    } else if let (Some(used), Some(total)) = (
        gpu.current_dedicated_vram_used_bytes(),
        gpu.current_dedicated_vram_total_bytes(),
    ) && total > 0
    {
        (Some(used.min(total)), Some(total))
    } else {
        (None, None)
    }
}
