//! Process-row cell formatting for the bridge.
//!
//! Every formatter is the shared owner GPUI uses (`UnitPreferences`
//! quantities, `precise_percent_text`, shell `cpu_time_compact` /
//! `start_clock_local` / status classification); `None` renders the
//! shared missing dash, never a fabricated zero.

use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::process::ProcessItem;
use taskforest_core::core::time::LocalTimeRulesObservation;
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::i18n::t;
use taskmanager_shell::ProcessStatusFilter;
use taskmanager_shell::presentation::{
    cpu_time_compact, missing_value, observed_precise_percentage, start_clock_local,
};

use super::projections::trunc;

use super::columns::CPU_TOKEN;

/// The last `points` samples of a series (graph data-points pref,
/// clamped to the shared 10..=600 ladder range).
pub(super) fn tail_points(samples: &[f32], points: u32) -> Vec<f32> {
    let keep = (points as usize).clamp(10, 600);
    if samples.len() <= keep {
        return samples.to_vec();
    }
    samples[samples.len() - keep..].to_vec()
}

/// Pre-formatted data cells for one process row, in canonical contract
/// token order (Name excluded — the row binds it directly). Every
/// formatter is the shared owner GPUI uses (`UnitPreferences`
/// quantities, `precise_percent_text`, shell `cpu_time_compact` /
/// `start_clock_local` / status classification); `None` renders the
/// shared missing dash, never a fabricated zero.
pub(super) fn proc_cells(
    item: &ProcessItem,
    units: UnitPreferences,
    local_rules: &LocalTimeRulesObservation,
) -> (Vec<(&'static str, String)>, Vec<bool>) {
    let memory = |bytes: u64| units.format_quantity(bytes, QuantityFamily::Memory, false);
    let rate = |bytes: u64| units.format_quantity(bytes, QuantityFamily::Drive, true);
    let cells = vec![
        ("User", item.current_user().unwrap_or_else(missing_value)),
        ("PID", item.pid.to_string()),
        (
            "Threads",
            item.current_threads()
                .map_or_else(missing_value, |value| value.to_string()),
        ),
        (
            "StartTime",
            start_clock_local(item.current_start_time_secs(), local_rules),
        ),
        ("Status", status_label(&item.status)),
        (
            CPU_TOKEN,
            item.current_cpu_percentage()
                .map_or_else(missing_value, precise_percent_text),
        ),
        (
            "Memory",
            item.current_memory_bytes()
                .map_or_else(missing_value, memory),
        ),
        (
            "Swap",
            item.current_swap_bytes().map_or_else(missing_value, memory),
        ),
        (
            "MemoryPss",
            item.memory_proportional_shared_bytes()
                .map_or_else(missing_value, memory),
        ),
        (
            "DiskRead",
            item.current_disk_read_bytes_per_sec()
                .map_or_else(missing_value, rate),
        ),
        (
            "DiskWrite",
            item.current_disk_write_bytes_per_sec()
                .map_or_else(missing_value, rate),
        ),
        (
            "Network",
            item.current_network_bytes_per_sec()
                .map_or_else(missing_value, rate),
        ),
        (
            "CPUTime",
            item.current_cpu_time_secs()
                .map_or_else(missing_value, cpu_time_compact),
        ),
        (
            "FDs",
            item.current_fds()
                .map_or_else(missing_value, |value| value.to_string()),
        ),
        (
            "Nice",
            item.current_nice().map_or_else(missing_value, format_nice),
        ),
    ];
    // Zero flags aligned with `cells`: only typed numeric zeros count
    // (GPUI's gray-zero rule); unavailable facts are never "zero".
    let is_zero_u64 = |value: Option<u64>| value == Some(0);
    let flags = vec![
        false,
        false,
        item.current_threads() == Some(0),
        false,
        false,
        item.current_cpu_percentage() == Some(0.0),
        is_zero_u64(item.current_memory_bytes()),
        is_zero_u64(item.current_swap_bytes()),
        is_zero_u64(item.memory_proportional_shared_bytes()),
        is_zero_u64(item.current_disk_read_bytes_per_sec()),
        is_zero_u64(item.current_disk_write_bytes_per_sec()),
        is_zero_u64(item.current_network_bytes_per_sec()),
        is_zero_u64(item.current_cpu_time_secs()),
        item.current_fds() == Some(0),
        item.current_nice() == Some(0),
    ];
    (cells, flags)
}

fn format_nice(nice: i32) -> String {
    if nice > 0 {
        format!("+{nice}")
    } else {
        nice.to_string()
    }
}

fn status_label(status: &str) -> String {
    match ProcessStatusFilter::classify(status) {
        ProcessStatusFilter::Running => t("proc.status_running").to_owned(),
        ProcessStatusFilter::Sleeping => t("proc.status_sleeping").to_owned(),
        ProcessStatusFilter::Stopped => t("proc.status_stopped").to_owned(),
        ProcessStatusFilter::Zombie => t("proc.status_zombie").to_owned(),
        ProcessStatusFilter::Other | ProcessStatusFilter::All => status.to_owned(),
    }
}

/// Tail-sliced series for the five performance charts, in chart order
/// (cpu, memory, gpu, network, disk).
pub(super) type SeriesTails = (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>);

/// Tail-sliced (cpu, mem, gpu, net) series for the graph data-points
/// preference, in one place so every chart surface agrees.
pub(super) fn series_tails(
    cpu: &[f32],
    mem: &[f32],
    gpu: &std::collections::VecDeque<f32>,
    net: &std::collections::VecDeque<f32>,
    disk: &[f32],
    points: u32,
) -> SeriesTails {
    let gpu_samples: Vec<f32> = gpu.iter().copied().collect();
    let net_samples: Vec<f32> = net.iter().copied().collect();
    (
        tail_points(cpu, points),
        tail_points(mem, points),
        tail_points(&gpu_samples, points),
        tail_points(&net_samples, points),
        tail_points(disk, points),
    )
}

/// Selected-process detail text for the root hint line.
pub(super) fn selected_detail_text(
    processes: Option<&[ProcessItem]>,
    selected_pid: Option<u32>,
) -> Option<String> {
    let pid = selected_pid?;
    let item = processes?.iter().find(|item| item.pid == pid)?;
    Some(format!(
        "{}\nPID {} · PPID {} · {}\n{}\nCPU {} · MEM {}",
        item.name,
        item.pid,
        item.parent_pid
            .map_or_else(|| "—".to_owned(), |ppid| ppid.to_string()),
        item.status,
        trunc(&item.cmdline, 80),
        observed_precise_percentage(item.current_cpu_percentage()),
        match item.current_memory_bytes() {
            Some(bytes) => format!("{} MB", bytes / 1_000_000),
            None => "—".to_owned(),
        }
    ))
}

/// One Performance sidebar device row (owner key format shared with
/// GPUI: `cpu`, `memory`, `disk:<id>`, `network:<id>`, `gpu:<id>`).
#[derive(Clone, Debug, PartialEq)]
pub struct SidebarDeviceView {
    pub key: String,
    pub title: String,
    /// First caption line (GPUI `cap1`): brand/VRAM/activity headline.
    pub cap1: String,
    /// Second caption line (GPUI `cap2`): usage/rate detail. The status
    /// badge, when the device is not healthy, is appended here — the
    /// same line the GPUI row paints dimmed.
    pub cap2: String,
    /// Unicode sparkline of the device's recent samples (empty when
    /// the correlated ring has no measured points yet).
    pub spark: String,
    /// Effective visibility after override/category resolution.
    pub visible: bool,
}
