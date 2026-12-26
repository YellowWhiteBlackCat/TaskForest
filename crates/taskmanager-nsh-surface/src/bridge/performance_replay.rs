//! Read-only Performance replay projected from the shared history owner.
//! Navigation does not close App history's controller or issue a live refresh.

use std::cell::RefCell;
use std::sync::Arc;

use taskforest_core::core::history::{
    HistoryMetric, HistoryReplayPlayback, HistoryReplayPlaybackStatus, HistoryReplaySpeed,
    HistorySeriesKey, HistoryWindow,
};
use taskforest_core::core::time::LocalTimeRulesObservation;
use taskmanager_application::i18n::{history_window_label, t};
use taskmanager_application::{
    AppPage, ApplicationHistoryCapability, HistoryReplayErrorKind, HistoryReplayRequestId,
    HistoryReplayRow, PerformanceHistoryProjection,
};
use taskmanager_shell::presentation::history_replay::row_heading;
use taskmanager_shell::presentation::{
    format_peak, local_timestamp, missing_value, replay_clock_text,
};

use super::history_bookmarks::HistoryBookmarkRow;
use super::{ChartKind, LocalBar, Session};
use crate::text::one_line;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PerformanceReplayAction {
    Toggle,
    TogglePlayback,
    SetPlaybackSpeed(HistoryReplaySpeed),
    SelectWindow(HistoryWindow),
    CycleWindow,
    Refresh,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PerformanceScene {
    #[default]
    Live,
    Replay,
}

#[derive(Debug, Default)]
pub(super) struct PerformancePresentation {
    scene: PerformanceScene,
    accepted: RefCell<ReplayCards>,
    pub(super) bookmark_draft: String,
    pub(super) bookmark_notice: Option<String>,
}

/// Samples are derived once per applied replay generation. Keeping their
/// allocation also lets both host renderers update only on genuine changes.
#[derive(Debug, Default)]
struct ReplayCards {
    source: Option<HistoryReplayRequestId>,
    cards: Arc<[Arc<ReplaySeries>]>,
}

impl ReplayCards {
    fn projected(&mut self, history: &PerformanceHistoryProjection) -> Arc<[Arc<ReplaySeries>]> {
        if self.source != history.source_request {
            self.source = history.source_request;
            self.cards = history
                .rows
                .iter()
                .map(|row| Arc::new(ReplaySeries::project(row)))
                .collect();
        }
        self.cards.clone()
    }
}

#[derive(Debug)]
pub struct ReplaySeries {
    pub key: HistorySeriesKey,
    pub samples: Arc<[f32]>,
    pub sample_times_ms: Arc<[u64]>,
    pub axis: [f32; 2],
    pub peak: Option<f64>,
    pub observed: usize,
    pub gaps: usize,
    pub clock_jumps: u32,
}

impl ReplaySeries {
    fn project(row: &HistoryReplayRow) -> Self {
        let (samples, sample_times_ms) = row.gap_aware_timeline();
        let axis = samples
            .iter()
            .copied()
            .filter(|sample| sample.is_finite())
            .fold([0.0_f32, 1.0_f32], |[low, high], sample| {
                [low.min(sample), high.max(sample)]
            });
        Self {
            key: row.key.clone(),
            samples,
            sample_times_ms,
            axis,
            peak: row.peak_value.filter(|n| n.is_finite()),
            observed: row.observed,
            gaps: row.gaps,
            clock_jumps: row.clock_jumps,
        }
    }

    /// Number of aligned samples observed at or before the playback cursor.
    /// An unbound playback cursor shows the complete recorded series.
    #[must_use]
    pub fn visible_len_at(&self, playback: HistoryReplayPlayback) -> usize {
        if !playback.has_span() {
            return self.samples.len();
        }
        self.sample_times_ms
            .partition_point(|&stamp| stamp <= playback.current_ms())
            .min(self.samples.len())
    }

    /// The last measured value at or before the playback cursor. Break
    /// markers and unobserved prefixes remain typed `None`.
    #[must_use]
    pub fn playback_value(&self, playback: HistoryReplayPlayback) -> Option<f32> {
        if !playback.has_span() {
            return None;
        }
        let end = self.visible_len_at(playback);
        let value = self.samples.get(end.checked_sub(1)?).copied()?;
        value.is_finite().then_some(value)
    }

    /// Peak summary plus the current playback readout once a span is bound.
    #[must_use]
    pub fn readout(&self, playback: HistoryReplayPlayback) -> String {
        let summary = self.summary();
        if !playback.has_span() {
            return summary;
        }
        let value = self
            .playback_value(playback)
            .map_or_else(missing_value, |value| format_peak(f64::from(value)));
        let current = t("perf.replay.current_value").replace("{value}", &value);
        format!("{summary} · {current}")
    }

    #[must_use]
    pub fn heading(&self) -> String {
        one_line(&row_heading(&self.key)).into_owned()
    }

    #[must_use]
    pub fn summary(&self) -> String {
        let result = self.peak.map_or_else(
            || t("perf.replay.no_measured").to_owned(),
            |peak| format!("{} {}", t("perf.replay.peak"), format_peak(peak)),
        );
        let mut summary = format!(
            "{result} · {} {} · {} {}",
            self.observed,
            t("perf.replay.observed"),
            self.gaps,
            t("perf.replay.gaps"),
        );
        if self.clock_jumps != 0 {
            use std::fmt::Write;
            let _ = write!(
                summary,
                " · {} {}",
                self.clock_jumps,
                t("perf.replay.clock_jumps")
            );
        }
        summary
    }

    #[must_use]
    pub const fn accent(&self) -> ChartKind {
        match self.key.metric() {
            HistoryMetric::MemoryUsedPct | HistoryMetric::SwapUsedPct => ChartKind::Memory,
            HistoryMetric::GpuUsagePct
            | HistoryMetric::GpuPowerW
            | HistoryMetric::GpuTemperatureC
            | HistoryMetric::GpuFrequencyMhz => ChartKind::Gpu,
            HistoryMetric::NetworkRateBps => ChartKind::Network,
            HistoryMetric::StorageActivityPct => ChartKind::Disk,
            _ => ChartKind::Cpu,
        }
    }
}

impl PartialEq for ReplaySeries {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
            && Arc::ptr_eq(&self.samples, &other.samples)
            && Arc::ptr_eq(&self.sample_times_ms, &other.sample_times_ms)
            && self.peak == other.peak
            && self.observed == other.observed
            && self.gaps == other.gaps
            && self.clock_jumps == other.clock_jumps
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ReplayLoad {
    #[default]
    Idle,
    Reading,
    Failed(HistoryReplayErrorKind),
    Empty,
    Ready,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PerformanceReplayView {
    scene: PerformanceScene,
    pub capability: ApplicationHistoryCapability,
    pub window: HistoryWindow,
    pub rows_window: Option<HistoryWindow>,
    pub cards: Arc<[Arc<ReplaySeries>]>,
    pub playback: HistoryReplayPlayback,
    pub bookmarks: Arc<[HistoryBookmarkRow]>,
    pub bookmark_draft: String,
    pub bookmark_can_add: bool,
    pub bookmark_notice: Option<String>,
    load: ReplayLoad,
    loaded_at: Option<String>,
}

impl Default for PerformanceReplayView {
    fn default() -> Self {
        Self::live(
            ApplicationHistoryCapability::Disabled,
            HistoryWindow::OneHour,
        )
    }
}

impl PerformanceReplayView {
    fn live(capability: ApplicationHistoryCapability, window: HistoryWindow) -> Self {
        Self {
            scene: PerformanceScene::Live,
            capability,
            window,
            rows_window: None,
            cards: Arc::from([]),
            playback: HistoryReplayPlayback::new(),
            bookmarks: Arc::from([]),
            bookmark_draft: String::new(),
            bookmark_can_add: false,
            bookmark_notice: None,
            load: ReplayLoad::Idle,
            loaded_at: None,
        }
    }

    fn project(
        history: PerformanceHistoryProjection,
        local_time: &LocalTimeRulesObservation,
        accepted: &mut ReplayCards,
    ) -> Self {
        let load = if let Some(error) = &history.failure {
            ReplayLoad::Failed(error.kind())
        } else if history.refreshing {
            ReplayLoad::Reading
        } else if history.source_request.is_none() {
            ReplayLoad::Idle
        } else if history.rows.is_empty() {
            ReplayLoad::Empty
        } else {
            ReplayLoad::Ready
        };
        Self {
            scene: PerformanceScene::Replay,
            capability: ApplicationHistoryCapability::Available,
            window: history.selected_window,
            rows_window: history.rows_window,
            cards: accepted.projected(&history),
            playback: history.playback,
            bookmarks: Arc::from([]),
            bookmark_draft: String::new(),
            bookmark_can_add: false,
            bookmark_notice: None,
            load,
            loaded_at: history
                .loaded_at_ms
                .map(|ms| local_timestamp(ms, local_time)),
        }
    }

    #[must_use]
    pub fn can_open(&self) -> bool {
        self.capability == ApplicationHistoryCapability::Available
    }

    #[must_use]
    pub const fn is_replay(&self) -> bool {
        matches!(self.scene, PerformanceScene::Replay)
    }

    /// Whether a loaded replay span can be driven by playback controls.
    #[must_use]
    pub fn playback_enabled(&self) -> bool {
        self.is_replay() && self.playback.has_span() && !self.cards.is_empty()
    }

    /// The localized play/pause action label key for the current cursor state.
    #[must_use]
    pub const fn playback_toggle_key(&self) -> &'static str {
        match self.playback.status() {
            HistoryReplayPlaybackStatus::Playing => "perf.replay.pause",
            HistoryReplayPlaybackStatus::Ended => "perf.replay.play_again",
            HistoryReplayPlaybackStatus::Paused => "perf.replay.play",
        }
    }

    /// Position, selected rate and playback state in one bounded line.
    #[must_use]
    pub fn playback_status_text(&self) -> Option<String> {
        if !self.playback_enabled() {
            return None;
        }
        let state = t(match self.playback.status() {
            HistoryReplayPlaybackStatus::Playing => "perf.replay.playing",
            HistoryReplayPlaybackStatus::Paused => "perf.replay.paused",
            HistoryReplayPlaybackStatus::Ended => "perf.replay.ended",
        });
        Some(
            t("perf.replay.playback_status")
                .replace(
                    "{position}",
                    &replay_clock_text(self.playback.position_ms()),
                )
                .replace(
                    "{duration}",
                    &replay_clock_text(self.playback.duration_ms()),
                )
                .replace("{speed}", t(self.playback.speed().i18n_key()))
                .replace("{state}", state),
        )
    }

    #[must_use]
    pub fn startup_notice(&self) -> Option<String> {
        match self.capability {
            ApplicationHistoryCapability::Disabled | ApplicationHistoryCapability::Available => {
                None
            }
            ApplicationHistoryCapability::Connecting => {
                Some(t("history.application.connecting").to_owned())
            }
            ApplicationHistoryCapability::Unavailable(reason) => Some(
                t("perf.replay.startup_failure_notice").replace("{kind}", reason.stable_code()),
            ),
        }
    }

    #[must_use]
    pub fn loaded_at(&self) -> Option<String> {
        self.loaded_at
            .as_ref()
            .map(|value| format!("{} {value}", t("perf.replay.loaded_at")))
    }

    #[must_use]
    pub fn status(&self) -> Option<String> {
        match self.load {
            ReplayLoad::Reading => Some(t("perf.replay.loading").to_owned()),
            ReplayLoad::Failed(reason) => {
                Some(t("perf.replay.load_failed").replace("{kind}", reason.stable_code()))
            }
            ReplayLoad::Empty => Some(t("perf.replay.empty").to_owned()),
            ReplayLoad::Idle | ReplayLoad::Ready => None,
        }
    }

    #[must_use]
    pub const fn read_failed(&self) -> bool {
        matches!(self.load, ReplayLoad::Failed(_))
    }

    #[must_use]
    pub fn retained_window(&self) -> Option<HistoryWindow> {
        // A successful empty window still owns its load time. Do not let
        // an in-flight or failed range claim that previous observation.
        self.rows_window.filter(|&window| {
            window != self.window
                || matches!(self.load, ReplayLoad::Reading | ReplayLoad::Failed(_))
        })
    }

    #[must_use]
    pub fn retained_notice(&self) -> Option<String> {
        self.retained_window().map(|window| {
            format!(
                "{}: {}",
                t("perf.replay.last_good_window"),
                history_window_label(window)
            )
        })
    }
}

impl Session {
    pub(super) fn performance_replay(&self) -> Arc<PerformanceReplayView> {
        let capability = self.history.capability();
        if self.shell.page() != AppPage::Performance {
            return Arc::default();
        }
        if self.replay_is_presented() {
            let mut view = PerformanceReplayView::project(
                self.history.performance_history_projection(),
                &self.local_time_rules,
                &mut self.performance_presentation.accepted.borrow_mut(),
            );
            self.fill_history_bookmarks(&mut view);
            Arc::new(view)
        } else {
            Arc::new(PerformanceReplayView::live(
                capability,
                self.history.window(),
            ))
        }
    }

    pub(super) fn replay_is_presented(&self) -> bool {
        self.performance_presentation.scene == PerformanceScene::Replay && self.history.is_active()
    }

    /// Advance the playback cursor by real elapsed milliseconds while the
    /// Performance replay scene is visible and backed by an active session.
    pub(super) fn advance_replay_playback(&mut self, elapsed_ms: u64) -> bool {
        if self.performance_presentation.scene != PerformanceScene::Replay
            || self.shell.page() != AppPage::Performance
            || !self.history.is_active()
        {
            return false;
        }
        self.history.controller_mut().advance_playback(elapsed_ms)
    }

    pub fn performance_replay_action(&mut self, action: PerformanceReplayAction) {
        if self.shell.page() != AppPage::Performance
            || !self.history.is_active()
            || self.failed.is_some()
            || self.signal_review.is_some()
            || self.shell.interaction_surface().is_some()
            || self.shell.help_open()
            || self.shell.suggestions_open()
            || self.local_bar != LocalBar::None
        {
            return;
        }
        match (self.performance_presentation.scene, action) {
            (PerformanceScene::Replay, PerformanceReplayAction::Toggle) => {
                // The result remains available to App history. Back changes
                // the presentation only, not the session's query state.
                self.history.controller_mut().pause_playback();
                self.performance_presentation.scene = PerformanceScene::Live;
            }
            (PerformanceScene::Live, PerformanceReplayAction::Toggle) => {
                self.performance_presentation.scene = PerformanceScene::Replay;
                if !self.history.controller().is_open() {
                    self.history.open_replay();
                } else if !self.history.controller().is_loading() {
                    self.history.refresh_replay();
                }
            }
            (PerformanceScene::Replay, PerformanceReplayAction::TogglePlayback) => {
                self.history.controller_mut().toggle_playback();
            }
            (PerformanceScene::Replay, PerformanceReplayAction::SetPlaybackSpeed(speed)) => {
                self.history.controller_mut().set_playback_speed(speed);
            }
            (PerformanceScene::Replay, PerformanceReplayAction::SelectWindow(window)) => {
                if window != self.history.window() {
                    self.history.select_window(window);
                }
            }
            (PerformanceScene::Replay, PerformanceReplayAction::CycleWindow) => {
                let at = HistoryWindow::ALL
                    .iter()
                    .position(|&item| item == self.history.window())
                    .unwrap_or_default();
                if let Some(&next) = HistoryWindow::ALL.get((at + 1) % HistoryWindow::ALL.len()) {
                    self.history.select_window(next);
                }
            }
            (PerformanceScene::Replay, PerformanceReplayAction::Refresh) => {
                if !self.history.controller().is_loading() {
                    self.history.refresh_replay();
                }
            }
            (PerformanceScene::Live, _) => {}
        }
    }

    /// Populate a deterministic multi-series Performance replay fixture and
    /// leave its playback cursor mid-span at 5x for the desktop capture.
    pub fn seed_demo_performance_replay(&mut self) {
        if !self.demo {
            return;
        }
        self.history
            .adopt_fixture_rows(demo_performance_history_rows());
        self.performance_presentation.scene = PerformanceScene::Replay;
        self.performance_presentation.bookmark_draft.clear();
        self.performance_presentation.bookmark_notice = None;
        let controller = self.history.controller_mut();
        controller.set_playback_speed(HistoryReplaySpeed::Fast);
        controller.toggle_playback();
        controller.advance_playback(120_000);
    }
}

fn demo_performance_history_rows() -> Arc<[HistoryReplayRow]> {
    const START_MS: u64 = 1_700_000_000_000;
    const STEP_MS: u64 = 60_000;
    const COUNT: usize = 61;
    let cpu: Vec<f32> = (0..COUNT)
        .map(|index| 18.0 + ((index * 11) % 37) as f32)
        .collect();
    let temperature: Vec<f32> = (0..COUNT)
        .map(|index| 46.0 + ((index * 5) % 15) as f32)
        .collect();
    let mut rows = Vec::new();
    for (key, samples) in [
        (HistorySeriesKey::system(HistoryMetric::CpuUsagePct), cpu),
        (
            HistorySeriesKey::system(HistoryMetric::CpuTemperatureC),
            temperature,
        ),
    ] {
        let count = samples.len();
        let peak = samples.iter().copied().reduce(f32::max).map(f64::from);
        let sample_times_ms: Arc<[u64]> = (0..count)
            .map(|index| START_MS + index as u64 * STEP_MS)
            .collect();
        let peak_measured_at_ms = sample_times_ms
            .iter()
            .zip(samples.iter())
            .max_by(|(_, left), (_, right)| left.total_cmp(right))
            .map(|(&stamp, _)| stamp);
        rows.push(HistoryReplayRow {
            key,
            samples: Arc::from(samples),
            sample_times_ms,
            peak_value: peak,
            peak_measured_at_ms,
            observed: count,
            gaps: 0,
            clock_jumps: 0,
        });
    }
    Arc::from(rows)
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_performance_replay_tests.rs"]
mod tests;
