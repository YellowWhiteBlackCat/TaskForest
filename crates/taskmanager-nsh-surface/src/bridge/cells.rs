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

use super::columns::CPU_TOKEN;
use super::projections::trunc;
use crate::text::one_line;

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
        (
            "User",
            item.current_user()
                .map_or_else(missing_value, |user| one_line(&user).into_owned()),
        ),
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
                .map_or_else(missing_value, |bytes| {
                    units.format_quantity(bytes, QuantityFamily::Network, true)
                }),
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
        ProcessStatusFilter::Other | ProcessStatusFilter::All => one_line(status).into_owned(),
    }
}

/// Selected-process detail text for the root hint line.
pub(super) fn selected_detail_text(item: &ProcessItem, units: UnitPreferences) -> String {
    format!(
        "{}\n{} {} · {} {} · {}\n{}\n{} {} · {} {}",
        one_line(&item.name),
        t("proc.pid"),
        item.pid,
        t("prop.parent_pid"),
        item.parent_pid
            .map_or_else(missing_value, |ppid| ppid.to_string()),
        status_label(&item.status),
        one_line(&trunc(&item.cmdline, 80)),
        t("common.cpu"),
        observed_precise_percentage(item.current_cpu_percentage()),
        t("common.memory"),
        item.current_memory_bytes()
            .map_or_else(missing_value, |bytes| {
                units.format_quantity(bytes, QuantityFamily::Memory, false)
            })
    )
}

/// Which of a device row's two caption lines carries its primary reading.
///
/// The reference GPUI row keeps the reading in the family's own place: the
/// aggregate channels (`cpu`, `memory`) read on their SECOND line (the
/// brand above, the measurement below), while the concrete devices
/// (`disk`, `network`) read on their FIRST (the measurement above, the
/// identity below). The renderer honours that order, so the rail reads like
/// the reference; the marker only says which line may NOT be truncated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarReadingLine {
    /// The FIRST caption line carries the reading.
    First,
    /// The SECOND caption line carries the reading.
    Second,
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
    /// The row's PRIMARY READING: the measurement a reader scans the rail
    /// for (the processor's usage and clock, the memory's share, a disk's
    /// activity, a link's rates, a GPU's utilization).
    ///
    /// The owner bounds it HERE, at the projection, because only the owner
    /// knows which part of a formatted caption is the measurement and which
    /// is a trailing qualifier (the processor's per-core temperature
    /// spread). The renderer paints this string on the reading line so that
    /// it is never ELLIPSIZED: the measurement comes first, so a rail too
    /// narrow for the whole line loses its tail, never the number.
    pub reading: String,
    /// Which caption line the reading belongs to.
    pub reading_line: SidebarReadingLine,
    /// Unicode sparkline of the device's recent samples (empty when
    /// the correlated ring has no measured points yet).
    pub spark: String,
    /// Recent raw samples for graphical mini-waveforms (empty when uncollected).
    pub samples: Vec<f32>,
    /// Effective visibility after override/category resolution.
    pub visible: bool,
}
