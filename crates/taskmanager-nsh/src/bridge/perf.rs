//! Performance detail-page projection for the selected sidebar device.
//!
//! Each device kind replicates its GPUI detail page's pure projection one
//! for one: title/subtitle, the undroppable vital line (disk capacity,
//! network health+link, GPU VRAM), the ordered stat rows with GPUI's
//! keep-the-row-vs-omit-the-row contract, and the typed status footer.
//! Values come from the same typed snapshot facts and owner formatters
//! (quantity ladder, percent text, SMART presentation summaries); an
//! applicable-but-uncollected fact keeps its row with `None` (the shared
//! dash), an existence fact the host does not have contributes no row.
//! The CPU kinds additionally project the live-stats rows, the static
//! specification rows, and the per-core cell labels.

use taskforest_core::core::hardware::HardwareInfo;
use taskforest_core::core::metrics::{
    CpuFrequencySource, CpuMetrics, DiskDiscardReadout, DiskMetrics, FdPoolReadout,
    FileLockReadout, GpuClientProcess, GpuLinkReadout, GpuMetrics, GpuResetReadout,
    ListeningSocket, MemoryMetrics, MessageQueueInventory, NetworkAdapterType, NetworkMetrics,
    SemaphoreInventory, SystemSnapshot, SysvShmSegment,
};
use taskforest_core::core::percent::percent_text;
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskforest_core::core::{
    BatteryInfo, SensorCenterSnapshot, SensorMagnitude, SensorQuantity, SensorReading,
};
use taskmanager_application::i18n::t;
use taskmanager_shell::ShellApp;
use taskmanager_shell::presentation::smart::{
    endurance_used_readout, smart_section_visible, smart_temperature_label, spare_pool_readout,
};
use taskmanager_shell::presentation::{
    GraphSummaryItem, cpu_idle_state_summary, cpu_interrupt_summary, cpu_power_limits_summary,
    cpu_thermal_throttle_summary, cpu_topology_summary, device_action_i18n_key,
    device_status_i18n_key, effective_smart_status, gigahertz, gpu_display_identity, graph_summary,
    graph_summary_item_label, graph_summary_text, has_smart_fields, ipc_buffer_saturation,
    load_average_basis_summary, load_average_values_compact_summary, memory_usage_rate_is_visible,
    missing_value, observed_percentage, oom_imminent_warning,
    pressure_window_values_compact_summary, smart_availability_i18n_key, temperature_c,
    wifi_signal_quality_percent,
};
use taskmanager_shell::viewmodel::StatRow;

use super::devices::disk_temperature_samples;

/// The selected device's detail-page projection.
#[derive(Clone, Debug, PartialEq)]
pub struct PerfDetailView {
    /// Owner sidebar key this detail belongs to (`cpu` when nothing is
    /// selected, mirroring GPUI's default CPU device page).
    pub key: String,
    pub title: String,
    pub subtitle: String,
    /// The page's undroppable one-line fact, when the GPUI page has one.
    pub vital: Option<String>,
    /// Ordered stat rows in GPUI panel order.
    pub stats: Vec<StatRow>,
    /// Typed status/SMART footer copy, when GPUI paints a footer.
    pub footer: Option<String>,
    /// Per-core cell labels (CPU detail only; empty elsewhere).
    pub core_labels: Vec<String>,
}

mod cpu;
mod disk;
pub(crate) mod dynamic;
mod gpu;
pub(crate) mod memory;
mod network;

pub(super) use self::cpu::cpu_detail;
pub use self::disk::UsageEntryView;
pub(super) use self::disk::disk_detail;
pub(super) use self::disk::{
    directory_usage_controls, directory_usage_lines, partition_lines, smart_details_text,
};
pub(super) use self::dynamic::{battery_detail, fan_detail};
pub(super) use self::gpu::gpu_detail;
pub(super) use self::memory::memory_detail;
pub(super) use self::network::network_detail;
pub(super) use self::network::network_link_speed_graph_max;

/// Project the detail page for `selected` (default CPU).
#[must_use]
pub(super) fn perf_detail(
    shell: &ShellApp,
    snapshot: Option<&SystemSnapshot>,
    selected: Option<&str>,
    units: UnitPreferences,
) -> Option<PerfDetailView> {
    let store = shell.projection();
    let key = selected.unwrap_or("cpu");
    let (prefix, id) = match key.split_once(':') {
        Some((prefix, id)) => (prefix, id),
        None => (key, ""),
    };
    let _ = id;
    match prefix {
        "memory" => {
            let snap = snapshot?;
            Some(memory_detail(
                &snap.memory,
                units,
                &snap.sysv_shm_segments,
                snap.fd_pool,
                &snap.msg_queues,
                &snap.semaphores,
                &snap.file_locks,
            ))
        }
        "disk" => {
            let snap = snapshot?;
            let disk = snap
                .disks
                .iter()
                .find(|disk| format!("disk:{}", disk.device_id) == key)?;
            let temp_samples =
                disk_temperature_samples(shell, &disk.device_id, disk.device_generation.get());
            Some(disk_detail(disk, units, &temp_samples, &snap.disk_discards))
        }
        "network" => {
            let snap = snapshot?;
            let net = snap
                .networks
                .iter()
                .find(|net| format!("network:{}", net.device_id) == key)?;
            Some(network_detail(net, units, &snap.listening_sockets))
        }
        "gpu" => {
            let snap = snapshot?;
            let (index, gpu) = snap
                .gpu
                .iter()
                .enumerate()
                .find(|(_, gpu)| format!("gpu:{}", gpu.device_id) == key)?;
            Some(gpu_detail(
                gpu,
                index,
                units,
                &snap.gpu_clients,
                &snap.gpu_resets,
                &snap.gpu_links,
            ))
        }
        "battery" => {
            let powers = store.power_supplies.as_ref()?;
            let (index, battery) = powers
                .batteries
                .iter()
                .enumerate()
                .find(|(_, battery)| format!("battery:{}", battery.id) == key)?;
            Some(battery_detail(battery, index))
        }
        "fan" => {
            let sensors = store.sensors.as_ref()?;
            let fan = sensors
                .readings
                .iter()
                .filter(|reading| reading.quantity() == &SensorQuantity::FanSpeed)
                .find(|reading| format!("fan:{}", reading.id()) == key)?;
            Some(fan_detail(sensors, fan))
        }
        _ => {
            let snap = snapshot?;
            Some(cpu_detail(
                snap,
                store.hardware.as_ref(),
                units,
                shell.msr_readout_state(),
                shell.rapl_power_state(),
            ))
        }
    }
}

pub(super) fn status_footer(
    status: taskforest_core::core::device_state::DeviceStatus,
) -> Option<String> {
    use taskforest_core::core::device_state::DeviceStatus;
    if status == DeviceStatus::Healthy {
        None
    } else {
        Some(t(device_action_i18n_key(status)).to_owned())
    }
}

pub(super) fn detail(
    key: &str,
    title: String,
    subtitle: String,
    vital: Option<String>,
    stats: Vec<StatRow>,
    footer: Option<String>,
) -> PerfDetailView {
    PerfDetailView {
        key: key.to_owned(),
        title,
        subtitle,
        vital,
        stats,
        footer,
        core_labels: Vec::new(),
    }
}

/// The shared dynamic-scaling ceiling for one network lane pair: the
/// greater finite peak floored at 1.0, or the link-speed ceiling when
/// dynamic scaling is off (GPUI render_network).
pub(super) fn shared_lane_peak(
    primary: &[f32],
    secondary: &[f32],
    link_ceiling: Option<f32>,
) -> f32 {
    let floored = |samples: &[f32]| {
        samples
            .iter()
            .copied()
            .filter(|value| value.is_finite())
            .fold(1.0_f32, f32::max)
    };
    let observed = floored(primary).max(floored(secondary));
    link_ceiling.unwrap_or(observed)
}
