//! Mutex contention ranking shared by every frontend.
//!
//! The core tracker owns sampled wait accounting and the bounded ranking;
//! this module renders the compact localized line without inventing durations
//! before a healthy interval has been observed.

use taskforest_core::core::process_telemetry::MutexContentionProjection;
use taskmanager_application::i18n::{more_rows_label, t};

/// Maximum mutex contention entries rendered inline before the shared
/// more-rows marker carries the remainder.
pub const MAX_DISPLAYED_MUTEX_CONTENTION: usize = 4;

fn wait_seconds_text(wait_ms: u64) -> String {
    format!("{:.1} s", wait_ms as f64 / 1_000.0)
}

/// Render the ranked mutex contention summary: a explicit baseline line while
/// only the first sample exists, then bounded per-address sampled wait rows.
#[must_use]
pub fn mutex_contention_summary(projection: &MutexContentionProjection) -> Option<String> {
    if projection.is_empty() {
        return None;
    }
    let label = t("proc_insights.mutex_profiler");
    if projection.sampled_intervals == 0 {
        return Some(format!(
            "{label}: {} · {} {}",
            t("proc_insights.mutex_sampling"),
            projection.total_active_waiters(),
            t("proc_insights.futex_waiting")
        ));
    }
    let mut parts = Vec::new();
    for entry in projection
        .entries
        .iter()
        .take(MAX_DISPLAYED_MUTEX_CONTENTION)
    {
        parts.push(format!(
            "0x{:x} {} {} · {} {} · {} {}",
            entry.uaddr,
            wait_seconds_text(entry.sampled_wait_ms),
            t("proc_insights.mutex_sampled"),
            t("proc_insights.mutex_longest"),
            wait_seconds_text(entry.longest_wait_ms),
            entry.active_waiters,
            t("proc_insights.futex_waiting"),
        ));
    }
    let hidden = projection
        .entries
        .len()
        .saturating_sub(MAX_DISPLAYED_MUTEX_CONTENTION);
    if hidden > 0 {
        parts.push(more_rows_label(hidden));
    }
    Some(format!("{label}: {}", parts.join(" · ")))
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/mutex_contention_tests.rs"]
mod tests;
