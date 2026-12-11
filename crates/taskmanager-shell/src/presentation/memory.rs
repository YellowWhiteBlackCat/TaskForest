//! Memory readout rules shared by every frontend.
//!
//! The used-rate row deliberately hides changes the host cannot distinguish
//! from zero. All four shapes ask the same question before painting
//! `mem.usage_rate`, so the floor and its predicate live here rather than in
//! a renderer.

use taskforest_core::core::metrics::{FdPoolReadout, MemoryMetrics, MessageQueueInventory};
use taskmanager_application::i18n;

/// Absolute used-rate floor, in MiB/s, below which the row reports absence.
pub const MEMORY_USAGE_RATE_NOISE_FLOOR_MIB_PER_SEC: f32 = 0.05;

/// Whether a measured memory used-rate is large enough to paint as a rate.
/// Non-finite observations are absent, never fabricated as zero.
#[must_use]
pub fn memory_usage_rate_is_visible(rate: f32) -> bool {
    rate.is_finite() && rate.abs() >= MEMORY_USAGE_RATE_NOISE_FLOOR_MIB_PER_SEC
}

/// Available-memory ratio at or below which the OOM verdict arms.
pub const OOM_WARNING_AVAILABLE_RATIO: f64 = 0.05;

/// Available-memory ratio at or below which the OOM watch verdict arms.
pub const OOM_WATCH_AVAILABLE_RATIO: f64 = 0.10;

/// OOM-imminent warning over the typed memory facts: low available
/// memory alone is not a verdict — the kernel must also be paying
/// for it. A warning requires available memory at or below 5% with
/// direct-reclaim scanning active and swap-in traffic flowing; a
/// watch requires at or below 10% with either signal active.
/// Absent signals or ample available memory yield no verdict and
/// the caller omits the row; unavailable facts are never read as
/// measured zeroes.
#[must_use]
pub fn oom_imminent_warning(memory: &MemoryMetrics) -> Option<String> {
    let total = memory.current_total_bytes()?;
    let available = memory.current_available_bytes()?;
    if total == 0 {
        return None;
    }
    let ratio = available as f64 / total as f64;
    let scanning = memory
        .current_direct_scan_pages_per_sec()
        .is_some_and(|rate| rate > 0);
    let swapping = memory
        .current_swap_in_bytes_per_sec()
        .is_some_and(|rate| rate > 0);
    let key = if ratio <= OOM_WARNING_AVAILABLE_RATIO && scanning && swapping {
        "mem.oom_warning"
    } else if ratio <= OOM_WATCH_AVAILABLE_RATIO && (scanning || swapping) {
        "mem.oom_watch"
    } else {
        return None;
    };
    Some(i18n::t(key).to_owned())
}

/// Filling ratio at or above which an IPC channel reports saturated.
pub const IPC_SATURATION_RATIO: f64 = 0.90;

/// Filling ratio at or above which an IPC channel reports pressure.
pub const IPC_PRESSURE_RATIO: f64 = 0.75;

/// IPC buffer saturation verdict over the observed inventories:
/// the worst filling ratio across message-queue byte occupancy
/// (against the kernel per-queue ceiling, when known) and global
/// file-descriptor occupancy (against the kernel maximum, when
/// known). Channels without a known ceiling do not participate;
/// no participating channel yields no verdict, and a calm worst
/// ratio yields none either — the caller omits the row.
#[must_use]
pub fn ipc_buffer_saturation(
    queues: &MessageQueueInventory,
    fd_pool: Option<FdPoolReadout>,
) -> Option<String> {
    let mut worst: f64 = 0.0;
    let mut seen = false;
    if let Some(max_bytes) = queues.max_bytes.filter(|value| *value > 0) {
        for queue in &queues.sysv {
            seen = true;
            worst = worst.max(queue.bytes as f64 / max_bytes as f64);
        }
    }
    if let Some(fd_pool) = fd_pool.filter(|pool| pool.max > 0) {
        seen = true;
        worst = worst.max(fd_pool.allocated as f64 / fd_pool.max as f64);
    }
    if !seen {
        return None;
    }
    let key = if worst >= IPC_SATURATION_RATIO {
        "mem.ipc_saturated"
    } else if worst >= IPC_PRESSURE_RATIO {
        "mem.ipc_pressure"
    } else {
        return None;
    };
    Some(i18n::t(key).to_owned())
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/memory_tests.rs"]
mod tests;
