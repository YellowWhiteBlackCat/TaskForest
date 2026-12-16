//! Typed application-history view and actions. The app-host owns replay,
//! request epochs and accepted rows; this presenter only folds actual,
//! correlated evidence into the fields of the 0.6.x page.

use std::sync::Arc;

use taskforest_core::core::history::{ApplicationHistoryIdentity, HistoryWindow};
use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_app_host::{HistoryFrontendConnectOutcome, HistoryFrontendRuntime};
use taskmanager_application::i18n::{history_window_label, t};
use taskmanager_application::{
    AppPage, ApplicationHistoryProjection, ApplicationHistoryRow, ApplicationHistoryStatus,
};
use taskmanager_shell::presentation::missing_value;
use zhuge_ui_core::row_page::{RowPage, clamped_page, page_count};

use super::projections::sparkline;
use super::{MAX_ROWS, Session};
use crate::text::one_line;

/// One request vocabulary for pointer controls and shortcuts on both hosts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryAction {
    SelectWindow(HistoryWindow),
    CycleWindow,
    Refresh,
    PreviousPage,
    NextPage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryRowView {
    pub id: ApplicationHistoryIdentity,
    pub name: String,
    pub identity_label: &'static str,
    pub peak_cpu: String,
    pub peak_memory: String,
    pub peak_processes: String,
    pub trend: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryView {
    pub window: HistoryWindow,
    pub refreshing: bool,
    pub notice: Option<String>,
    pub replay_enabled: bool,
    pub current_page: usize,
    pub page_count: usize,
    pub rows: Vec<HistoryRowView>,
}

impl HistoryView {
    pub(super) fn project(
        model: ApplicationHistoryProjection,
        units: UnitPreferences,
        replay_enabled: bool,
        page: usize,
    ) -> Arc<Self> {
        let status = model.status;
        let previous = model.rows_window.filter(|&window| {
            window != model.selected_window || model.refreshing || model.failure.is_some()
        });
        let source = previous.map(|window| {
            format!(
                "{}: {}",
                t(if model.rows.is_empty() {
                    "perf.replay.last_good_window"
                } else {
                    "history.application.loaded_window"
                }),
                history_window_label(window),
            )
        });
        // Ready means the retained rows can still be read, not that the
        // requested range or refresh succeeded. Keep independent evidence
        // of the failure and the source that actually supplied those rows.
        let status_notice = if let Some(failure) = &model.failure {
            Some(t("perf.replay.load_failed").replace("{kind}", failure.kind().stable_code()))
        } else if status != ApplicationHistoryStatus::Ready {
            let (heading, detail) = status.copy_text();
            Some(model.unavailable_reason.map_or_else(
                || format!("{heading}\n{detail}"),
                |reason| format!("{heading}\n{detail} ({})", reason.stable_code()),
            ))
        } else {
            None
        };
        let notice = match (status_notice, source) {
            (Some(first), Some(second)) => Some(format!("{first}\n{second}")),
            (first, second) => first.or(second),
        };
        let count = model.rows.len();
        let current_page = clamped_page(page, count, MAX_ROWS);
        let rows = RowPage::page(count, MAX_ROWS, current_page)
            .range()
            .filter_map(|index| model.rows.get(index))
            .map(|row| format_row(row, units))
            .collect();
        Arc::new(Self {
            window: model.selected_window,
            refreshing: model.refreshing,
            notice,
            replay_enabled,
            current_page,
            page_count: page_count(count, MAX_ROWS),
            rows,
        })
    }

    #[must_use]
    pub fn refreshing_label(&self) -> &'static str {
        if self.refreshing {
            t("history.application.refreshing")
        } else {
            ""
        }
    }
}

fn format_row(row: &ApplicationHistoryRow, units: UnitPreferences) -> HistoryRowView {
    let identity_label = if row.identity.is_verified() {
        t("history.application.verified")
    } else {
        t("history.application.unverified")
    };
    let nonnegative = |value: &f64| value.is_finite() && *value >= 0.0;
    let peak_cpu = row
        .peak_cpu_usage_pct()
        .filter(nonnegative)
        .map_or_else(missing_value, precise_percent_text);
    let peak_memory =
        row.peak_memory_bytes()
            .filter(nonnegative)
            .map_or_else(missing_value, |bytes| {
                units.format_quantity(
                    bytes.min(u64::MAX as f64) as u64,
                    QuantityFamily::Memory,
                    false,
                )
            });
    let peak_processes = row
        .peak_process_count()
        .filter(nonnegative)
        .map_or_else(missing_value, |count| format!("{:.0}", count.round()));
    let trend = row
        .cpu_usage
        .as_ref()
        .map(|series| sparkline(&series.gap_aware_samples()))
        .filter(|samples| !samples.is_empty())
        .unwrap_or_else(missing_value);
    HistoryRowView {
        id: row.identity.clone(),
        name: one_line(row.display_name()).into_owned(),
        identity_label,
        peak_cpu,
        peak_memory,
        peak_processes,
        trend,
    }
}

impl Session {
    /// Enable or disable continuous history recording (Settings-owned
    /// preference; the shell sink follows the runtime capability).
    pub fn set_history_persistence(&mut self, enabled: bool) {
        if !enabled {
            self.performance_presentation = Default::default();
        }
        self.history.request(enabled);
        let sink = self.history.record_sink();
        self.shell.set_history_persistence_sink(sink);
    }

    pub(super) fn open_history_if_needed(&mut self) {
        if self.shell.page() == AppPage::AppHistory && self.history.is_active() {
            self.history.open_replay();
        }
    }

    /// Activation completes asynchronously. Publish its actual sink to the
    /// shell before any new platform batches can write their history.
    pub(super) fn drain_history_io(&mut self) {
        if self.history.drain_connector() != HistoryFrontendConnectOutcome::Idle {
            self.shell
                .set_history_persistence_sink(self.history.record_sink());
        }
        self.history.drain_replay();
    }

    pub(super) fn application_history(&self, units: UnitPreferences) -> Arc<HistoryView> {
        // Replay can be active while a user is elsewhere; do not format a
        // moving table on every Performance/Apps tick.
        let history = if self.shell.page() == AppPage::AppHistory {
            self.history.application_history_projection()
        } else {
            HistoryFrontendRuntime::default().application_history_projection()
        };
        HistoryView::project(history, units, self.history.is_active(), self.history_page)
    }

    pub fn history_action(&mut self, action: HistoryAction) {
        if self.shell.page() != AppPage::AppHistory
            || self.failed.is_some()
            || self.shell.pending_confirmation().is_some()
            || self.local_bar != super::LocalBar::None
        {
            return;
        }
        match action {
            HistoryAction::PreviousPage => self.history_page = self.history_page.saturating_sub(1),
            HistoryAction::NextPage => {
                let count = self.history.application_history_projection().rows.len();
                self.history_page =
                    clamped_page(self.history_page.saturating_add(1), count, MAX_ROWS);
            }
            _ if !self.history.is_active() => {}
            HistoryAction::Refresh => {
                if self.history.controller().is_open() {
                    self.history.refresh_replay();
                } else {
                    self.history.open_replay();
                }
            }
            HistoryAction::SelectWindow(window) => self.load_history_window(window),
            HistoryAction::CycleWindow => {
                let current = self.history.window();
                let next = HistoryWindow::ALL
                    .iter()
                    .position(|&window| window == current)
                    .map_or(0, |index| (index + 1) % HistoryWindow::ALL.len());
                if let Some(&window) = HistoryWindow::ALL.get(next) {
                    self.load_history_window(window);
                }
            }
        }
    }

    fn load_history_window(&mut self, window: HistoryWindow) {
        self.history.open_replay();
        if self.history.select_window(window) {
            self.history_page = 0;
        }
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_app_history_tests.rs"]
mod tests;
