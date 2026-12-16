//! Read-only Performance replay projected from the shared history owner.
//! Navigation does not close App history's controller or issue a live refresh.

use std::cell::RefCell;
use std::sync::Arc;

use taskforest_core::core::history::{HistoryMetric, HistorySeriesKey, HistoryWindow};
use taskforest_core::core::time::LocalTimeRulesObservation;
use taskmanager_application::i18n::{history_window_label, t};
use taskmanager_application::{
    AppPage, ApplicationHistoryCapability, HistoryReplayErrorKind, HistoryReplayRequestId,
    HistoryReplayRow, PerformanceHistoryProjection,
};
use taskmanager_shell::presentation::history_replay::row_heading;
use taskmanager_shell::presentation::{format_peak, local_timestamp};

use super::{ChartKind, LocalBar, Session};
use crate::text::one_line;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PerformanceReplayAction {
    Toggle,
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
    pub axis: [f32; 2],
    pub peak: Option<f64>,
    pub observed: usize,
    pub gaps: usize,
    pub clock_jumps: u32,
}

impl ReplaySeries {
    fn project(row: &HistoryReplayRow) -> Self {
        let samples = row.gap_aware_samples();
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
            axis,
            peak: row.peak_value.filter(|n| n.is_finite()),
            observed: row.observed,
            gaps: row.gaps,
            clock_jumps: row.clock_jumps,
        }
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
            Arc::new(PerformanceReplayView::project(
                self.history.performance_history_projection(),
                &self.local_time_rules,
                &mut self.performance_presentation.accepted.borrow_mut(),
            ))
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
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_performance_replay_tests.rs"]
mod tests;
