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

use taskforest_core::core::hardware::{CpuType, HardwareInfo};
use taskforest_core::core::identity::DeviceId;
use taskforest_core::core::metrics::{
    CpuFrequencySource, CpuMetrics, DiskDiscardReadout, DiskMetrics, FdPoolReadout,
    FileLockReadout, GpuClientProcess, GpuLinkReadout, GpuMetrics, GpuResetReadout,
    ListeningSocket, MemoryMetrics, MessageQueueInventory, NetworkAdapterType, NetworkMetrics,
    PosixShmSegment, SemaphoreInventory, SystemPressureSnapshot, SystemSnapshot, SysvShmSegment,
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
    cpu_softirq_rows, cpu_thermal_throttle_summary, cpu_topology_summary, device_action_i18n_key,
    device_status_i18n_key, display_backlight_audit_rows, display_backlight_audit_summary,
    effective_smart_status, filesystem_lock_latency_rows, finite_max_floored, gigahertz,
    gpu_display_identity, graph_summary, graph_summary_item_label, graph_summary_text,
    has_smart_fields, ipc_buffer_saturation, load_average_basis_summary,
    load_average_values_compact_summary, memory_usage_rate_is_visible, missing_value,
    numa_thrashing_rows, numa_thrashing_summary, observed_percentage, oom_imminent_warning,
    orphan_ipc_reclamation_rows, orphan_ipc_reclamation_summary,
    pressure_window_values_compact_summary, shared_memory_cross_audit_rows,
    shared_memory_cross_audit_summary, shared_memory_exposure_rows, shared_memory_security_summary,
    sleep_inhibit_audit_rows, sleep_inhibit_audit_summary, storage_io_stall_rows, temperature_c,
    usb_runtime_pm_rows, usb_runtime_pm_summary, wifi_signal_quality_percent,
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
    /// Per-logical-CPU topology class from `hardware.cpu_types` (CPU detail
    /// only; empty on non-CPU pages or homogeneous systems without metadata).
    pub core_types: Vec<CpuType>,
    /// Complete dedicated/shared GPU memory composition, when the provider
    /// supplied both pairs. A missing family never becomes a fabricated zero.
    pub(crate) gpu_vram: Option<GpuVramComposition>,
    /// Typed memory-composition segments for the selected Memory page.
    pub(crate) memory_composition: Option<MemoryCompositionView>,
    /// Safe action for the selected GPU's on-demand per-engine request lane.
    pub gpu_engine_action: Option<GpuEngineRowsAction>,
}

mod cpu;
mod disk;
pub(crate) mod dynamic;
pub(crate) mod fact_icon;
mod gpu_engine_rows;
use taskmanager_shell::presentation::gpu_engine_rows::GpuEngineRowsAction;
mod gpu;
pub(crate) mod memory;
mod network;
mod partition;
pub(super) mod smart;

pub(super) use self::cpu::cpu_detail;
pub use self::disk::UsageEntryView;
pub(super) use self::disk::disk_detail;
pub(super) use self::disk::{directory_usage_controls, directory_usage_lines};
pub(super) use self::dynamic::{battery_detail, fan_detail};
pub(crate) use self::gpu::{GpuVramComposition, GpuVramOther, gpu_detail};
pub(crate) use self::memory::{MemoryCompositionView, MemorySegmentView, MemorySwapView};
pub(super) use self::memory::{MemoryDetailInventories, memory_detail};
pub(super) use self::network::network_detail;
pub(super) use self::network::network_link_speed_graph_max;
pub(super) use self::partition::{filesystem_space_text, partition_lines};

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
                MemoryDetailInventories {
                    sysv_shm: &snap.sysv_shm_segments,
                    posix_shm: &snap.posix_shm_segments,
                    fd_pool: snap.fd_pool,
                    msg_queues: &snap.msg_queues,
                    semaphores: &snap.semaphores,
                    file_locks: &snap.file_locks,
                    shared_memory_cross_audit: &snap.shared_memory_cross_audit,
                },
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
            let pressure = snap.pressure.unwrap_or_default();
            Some(disk_detail(
                disk,
                units,
                &temp_samples,
                &snap.disk_discards,
                &pressure,
            ))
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
            let mut detail = gpu_detail(
                gpu,
                index,
                units,
                &snap.gpu_clients,
                &snap.gpu_resets,
                &snap.gpu_links,
            );
            let gpu_device_id = DeviceId::new(gpu.device_id.clone());
            gpu_engine_rows::append_for_gpu(shell, &mut detail.stats, &gpu_device_id);
            detail.gpu_engine_action = Some(gpu_engine_rows::action_for_gpu(shell, &gpu.device_id));
            Some(detail)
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
        core_types: Vec::new(),
        gpu_vram: None,
        memory_composition: None,
        gpu_engine_action: None,
    }
}

/// Dynamic throughput scaling includes all three painted lanes, so an
/// observed total above either direction is not silently flattened.
/// Fixed network scaling still obeys the owner's configured ceiling.
pub(super) fn shared_lane_peak(
    primary: &[f32],
    secondary: &[f32],
    aggregate: &[f32],
    link_ceiling: Option<f32>,
) -> f32 {
    link_ceiling.unwrap_or_else(|| {
        [primary, secondary, aggregate]
            .into_iter()
            .fold(1.0, finite_max_floored)
    })
}
