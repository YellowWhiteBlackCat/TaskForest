//! Timeline bookmark editor state and configuration persistence.
//!
//! Bookmarks are application annotations over the recorded replay span. The
//! bridge owns draft text and bounded actions; core owns validation, ordering
//! and span membership, and every write goes through the shared configuration
//! mutation seam so a real session persists the same records a cold restart
//! observes.

use std::sync::Arc;

use taskforest_core::core::history::{
    HistoryBookmarkConfig, MAX_HISTORY_BOOKMARK_LABEL_CHARS, history_bookmark_offset_ms,
    remove_history_bookmark, sanitize_history_bookmark, set_history_bookmark,
    sorted_history_bookmarks,
};
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::{
    history_bookmark_error_text, history_bookmark_outside_text, history_bookmark_row_text,
};

use super::performance_replay::PerformanceReplayView;
use super::{AppPage, LocalBar, Session};

/// One resolved bookmark row presented beside the replay timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryBookmarkRow {
    pub timestamp_ms: u64,
    pub label: String,
    pub time_text: String,
    pub in_window: bool,
    pub current: bool,
}

/// User actions accepted by the timeline bookmark editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PerformanceBookmarkAction {
    EditDraft(String),
    AddAtCursor,
    Jump(u64),
    Remove(u64),
}

fn clamp_label_input(text: &str) -> String {
    text.chars()
        .take(MAX_HISTORY_BOOKMARK_LABEL_CHARS)
        .collect()
}

impl Session {
    fn bookmark_actions_allowed(&self) -> bool {
        self.shell.page() == AppPage::Performance
            && self.replay_is_presented()
            && self.failed.is_none()
            && self.signal_review.is_none()
            && self.shell.interaction_surface().is_none()
            && !self.shell.help_open()
            && !self.shell.suggestions_open()
            && self.local_bar == LocalBar::None
    }

    /// Fold the persisted bookmark configuration and editor draft into the
    /// replay view for the active recorded span.
    pub(super) fn fill_history_bookmarks(&self, view: &mut PerformanceReplayView) {
        let playback = view.playback;
        let rows: Vec<HistoryBookmarkRow> =
            sorted_history_bookmarks(&self.config_snapshot.history_timeline_bookmarks)
                .into_iter()
                .map(|bookmark| {
                    let offset = history_bookmark_offset_ms(
                        bookmark.timestamp_ms,
                        playback.start_ms(),
                        playback.end_ms(),
                    );
                    HistoryBookmarkRow {
                        timestamp_ms: bookmark.timestamp_ms,
                        time_text: offset.map_or_else(
                            || history_bookmark_outside_text(&bookmark.label),
                            |offset| history_bookmark_row_text(offset, &bookmark.label),
                        ),
                        in_window: offset.is_some(),
                        current: offset.is_some() && bookmark.timestamp_ms == playback.current_ms(),
                        label: bookmark.label,
                    }
                })
                .collect();
        view.bookmarks = Arc::from(rows);
        view.bookmark_draft = self.performance_presentation.bookmark_draft.clone();
        view.bookmark_notice = self.performance_presentation.bookmark_notice.clone();
        let candidate = HistoryBookmarkConfig {
            timestamp_ms: playback.current_ms(),
            label: view.bookmark_draft.clone(),
        };
        view.bookmark_can_add =
            view.playback_enabled() && sanitize_history_bookmark(&candidate).is_ok();
    }

    /// Apply one timeline bookmark editor action to the active replay.
    pub fn performance_bookmark_action(&mut self, action: PerformanceBookmarkAction) -> bool {
        if !self.bookmark_actions_allowed() {
            return false;
        }
        match action {
            PerformanceBookmarkAction::EditDraft(text) => {
                self.performance_presentation.bookmark_draft = clamp_label_input(&text);
                self.performance_presentation.bookmark_notice = None;
                true
            }
            PerformanceBookmarkAction::AddAtCursor => self.add_bookmark_at_cursor(),
            PerformanceBookmarkAction::Jump(timestamp_ms) => self.jump_to_bookmark(timestamp_ms),
            PerformanceBookmarkAction::Remove(timestamp_ms) => self.remove_bookmark(timestamp_ms),
        }
    }

    fn add_bookmark_at_cursor(&mut self) -> bool {
        let playback = self.history.controller().playback();
        let config = HistoryBookmarkConfig {
            timestamp_ms: playback.current_ms(),
            label: self.performance_presentation.bookmark_draft.clone(),
        };
        let mut labels = self.config_snapshot.history_timeline_bookmarks.clone();
        let bookmark = match set_history_bookmark(&mut labels, &config) {
            Ok(bookmark) => bookmark,
            Err(error) => {
                self.performance_presentation.bookmark_notice =
                    Some(history_bookmark_error_text(error));
                return true;
            }
        };
        if self
            .try_mutate_config(move |next| next.history_timeline_bookmarks = labels)
            .is_err()
        {
            self.performance_presentation.bookmark_notice =
                Some(t("history.bookmark.save_failed").to_owned());
            return true;
        }
        self.performance_presentation.bookmark_draft.clear();
        self.performance_presentation.bookmark_notice = Some(format!(
            "{} · {}",
            t("history.bookmark.title"),
            bookmark.label
        ));
        true
    }

    fn jump_to_bookmark(&mut self, timestamp_ms: u64) -> bool {
        let playback = self.history.controller().playback();
        match history_bookmark_offset_ms(timestamp_ms, playback.start_ms(), playback.end_ms()) {
            Some(offset) => {
                self.history.controller_mut().seek_playback(offset);
                self.performance_presentation.bookmark_notice = None;
            }
            None => {
                self.performance_presentation.bookmark_notice =
                    Some(t("history.bookmark.outside_window").to_owned());
            }
        }
        true
    }

    fn remove_bookmark(&mut self, timestamp_ms: u64) -> bool {
        let mut labels = self.config_snapshot.history_timeline_bookmarks.clone();
        if !remove_history_bookmark(&mut labels, timestamp_ms) {
            return false;
        }
        if self
            .try_mutate_config(move |next| next.history_timeline_bookmarks = labels)
            .is_err()
        {
            self.performance_presentation.bookmark_notice =
                Some(t("history.bookmark.save_failed").to_owned());
            return true;
        }
        self.performance_presentation.bookmark_notice = None;
        true
    }

    /// Seed two deterministic timeline bookmarks for the demo replay capture.
    pub fn seed_demo_history_bookmarks(&mut self) {
        if !self.demo || self.platform.is_some() {
            return;
        }
        let mut labels = self.config_snapshot.history_timeline_bookmarks.clone();
        for (minute, label) in [(10_u64, "Baseline"), (30_u64, "Thermal spike")] {
            let config = HistoryBookmarkConfig {
                timestamp_ms: 1_700_000_000_000 + minute * 60_000,
                label: label.to_owned(),
            };
            if set_history_bookmark(&mut labels, &config).is_err() {
                return;
            }
        }
        self.mutate_config(move |next| next.history_timeline_bookmarks = labels);
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_history_bookmarks_tests.rs"]
mod tests;
