//! Timeline bookmark presentation shared by every frontend.
//!
//! Core owns validation and timestamp membership; this module only folds a
//! resolved bookmark into its bounded label and clock readout.

use taskforest_core::core::history::HistoryBookmarkError;
use taskmanager_application::i18n::{history_bookmark_error_label, t};

use super::history_replay::replay_clock_text;

/// Render one in-window bookmark marker with its elapsed replay clock.
#[must_use]
pub fn history_bookmark_row_text(offset_ms: u64, label: &str) -> String {
    format!("{} · {label}", replay_clock_text(offset_ms))
}

/// Render a persisted bookmark that lies outside the current replay span.
#[must_use]
pub fn history_bookmark_outside_text(label: &str) -> String {
    format!("{label} · {}", t("history.bookmark.outside_window"))
}

/// Resolve one typed bookmark validation failure to localized copy.
#[must_use]
pub fn history_bookmark_error_text(error: HistoryBookmarkError) -> String {
    history_bookmark_error_label(error).to_owned()
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/history_bookmark_tests.rs"]
mod tests;
