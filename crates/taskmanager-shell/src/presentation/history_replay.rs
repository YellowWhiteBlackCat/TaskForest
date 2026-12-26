//! Common persisted-series headings; identity stays owned by the core key.

use taskforest_core::core::history::HistorySeriesKey;

#[must_use]
pub fn row_heading(key: &HistorySeriesKey) -> String {
    let mut heading = key.metric().slug().to_owned();
    if let Some(device) = key.device() {
        heading.push_str(" · ");
        heading.push_str(device.as_str());
    }
    if let Some(core) = key.core_index() {
        heading.push_str(&format!(" · core {core}"));
    }
    heading
}

/// Format a peak value according to standard scale rules.
#[must_use]
pub fn format_peak(peak: f64) -> String {
    if peak.abs() >= 100.0 {
        format!("{peak:.0}")
    } else if peak.abs() >= 1.0 {
        format!("{peak:.1}")
    } else {
        format!("{peak:.3}")
    }
}

/// Format an elapsed recorded duration as a compact `MM:SS` or `H:MM:SS`
/// clock for replay playback readouts. Sub-second precision is deliberately
/// omitted: recorded samples are observed at whole milliseconds and the
/// cursor's position is displayed, not rounded into a measurement claim.
#[must_use]
pub fn replay_clock_text(elapsed_ms: u64) -> String {
    let total_seconds = elapsed_ms / 1_000;
    let hours = total_seconds / 3_600;
    let minutes = (total_seconds % 3_600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/history_replay_tests.rs"]
mod tests;
