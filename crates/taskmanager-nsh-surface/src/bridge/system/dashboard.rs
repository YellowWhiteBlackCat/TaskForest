//! Owner-window Dashboard graph cards and destinations. The layout and
//! chart primitive are host policy; metric order and values are not.
use std::sync::Arc;

use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::{
    SystemHistoryWindow, TimelineMetric, TimelineReadout, TimelineSelection, TimelineSeries,
    TimelineStatistic,
};
use taskmanager_shell::presentation::system_timeline::coverage;
use taskmanager_shell::presentation::{finite_max_floored, missing_value};
use taskmanager_ui_contract::presentation::dashboard::DashboardMetricWindow;

use super::SystemIntent;
use crate::bridge::{ChartKind, Session};

#[derive(Clone, Debug, PartialEq)]
pub struct DashboardCard {
    pub metric: TimelineMetric,
    pub samples: Arc<[f32]>,
    latest: Option<TimelineReadout>,
    peak: Option<TimelineReadout>,
    percentiles: [Option<f32>; 3],
}

impl DashboardCard {
    pub(super) fn from_series(series: &TimelineSeries, metric: TimelineMetric) -> Self {
        let samples = series.samples(metric);
        let mut measured = samples
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .collect::<Vec<_>>();
        measured.sort_by(f32::total_cmp);
        let percentiles = [50_usize, 90, 99].map(|p| {
            let rank = measured.len().saturating_mul(p).div_ceil(100);
            measured.get(rank.saturating_sub(1)).copied()
        });
        Self {
            metric,
            samples,
            percentiles,
            latest: series.readout(TimelineSelection::new(metric, TimelineStatistic::Latest)),
            peak: series.readout(TimelineSelection::new(metric, TimelineStatistic::Peak)),
        }
    }

    #[must_use]
    pub const fn label_key(&self) -> &'static str {
        match self.metric {
            TimelineMetric::Cpu => "common.cpu",
            TimelineMetric::Memory => "common.memory",
            TimelineMetric::Disk => "dashboard.disk_io",
            TimelineMetric::Network => "dashboard.network_io",
        }
    }

    #[must_use]
    pub const fn ink(&self) -> ChartKind {
        match self.metric {
            TimelineMetric::Cpu => ChartKind::Cpu,
            TimelineMetric::Memory => ChartKind::Memory,
            TimelineMetric::Disk => ChartKind::Disk,
            TimelineMetric::Network => ChartKind::Network,
        }
    }

    #[must_use]
    pub fn y_ceiling(&self) -> f32 {
        match self.metric {
            TimelineMetric::Cpu | TimelineMetric::Memory => 100.0,
            TimelineMetric::Disk | TimelineMetric::Network => {
                finite_max_floored(1.0, &self.samples)
            }
        }
    }

    #[must_use]
    pub fn readout(&self, statistic: TimelineStatistic) -> Option<TimelineReadout> {
        match statistic {
            TimelineStatistic::Latest => self.latest,
            TimelineStatistic::Peak => self.peak,
        }
    }

    #[must_use]
    pub fn format_value(&self, value: Option<f32>) -> String {
        value.filter(|v| v.is_finite()).map_or_else(
            || t("dashboard.unavailable").to_owned(),
            |v| format!("{v:.1} {}", self.metric.unit()),
        )
    }

    #[must_use]
    pub fn statistic(&self, statistic: TimelineStatistic) -> String {
        self.format_value(self.readout(statistic).map(|r| r.value))
    }

    pub(super) fn percentile_lines(&self) -> impl Iterator<Item = (&'static str, String)> + '_ {
        ["dashboard.p50", "dashboard.p90", "dashboard.p99"]
            .into_iter()
            .zip(self.percentiles.map(|value| self.format_value(value)))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DashboardView {
    pub window: SystemHistoryWindow,
    pub visible: DashboardMetricWindow,
    pub selection: TimelineSelection,
    pub coverage: String,
    pub processes: Option<usize>,
    pub active_alerts: usize,
    pub cards: Vec<DashboardCard>,
    pub cpu_summary: String,
    pub memory_summary: String,
}

impl DashboardView {
    pub(in crate::bridge) fn build(
        series: &TimelineSeries,
        window: SystemHistoryWindow,
        visible: DashboardMetricWindow,
        selection: TimelineSelection,
        processes: Option<usize>,
        active_alerts: usize,
    ) -> Self {
        let summary = |metric| {
            series
                .readout(TimelineSelection::new(metric, TimelineStatistic::Latest))
                .map_or_else(missing_value, |r| {
                    format!("{:.1} {}", r.value, metric.unit())
                })
        };
        Self {
            window,
            visible,
            selection,
            processes,
            active_alerts,
            coverage: coverage(series, selection.metric),
            cards: visible
                .metrics()
                .map(|metric| DashboardCard::from_series(series, metric))
                .collect(),
            cpu_summary: summary(TimelineMetric::Cpu),
            memory_summary: summary(TimelineMetric::Memory),
        }
    }

    #[must_use]
    pub fn card(&self, metric: TimelineMetric) -> Option<&DashboardCard> {
        self.cards.iter().find(|card| card.metric == metric)
    }

    #[must_use]
    pub fn process_text(&self) -> String {
        self.processes
            .map_or_else(missing_value, |count| count.to_string())
    }

    /// Compatibility/export text derives from precisely the same cards.
    #[must_use]
    pub fn text(&self) -> String {
        use std::fmt::Write;
        let mut out = format!(
            "{} {} · {} {}",
            t("dashboard.processes"),
            self.process_text(),
            t("dashboard.active_alerts"),
            self.active_alerts
        );
        for card in &self.cards {
            let _ = write!(
                out,
                "\n{}: {} {} · {} {}",
                t(card.label_key()),
                t("dashboard.latest"),
                card.statistic(TimelineStatistic::Latest),
                t("dashboard.peak"),
                card.statistic(TimelineStatistic::Peak)
            );
            for (key, value) in card.percentile_lines() {
                let _ = write!(out, " · {} {value}", t(key));
            }
        }
        out
    }
}

impl Session {
    pub(in crate::bridge) fn dashboard_view(&self) -> DashboardView {
        let series = self.shell.system_timeline_series(self.dashboard_window);
        let store = self.shell.projection();
        DashboardView::build(
            &series,
            self.dashboard_window,
            self.dashboard_metric_window(),
            self.dashboard_selection,
            store.processes.as_ref().map(|rows| rows.len()),
            store.alert_center.active_alerts().len(),
        )
    }

    /// Keep the selected readout in the metric window the user can see.
    pub(super) fn reconcile_dashboard_selection(&mut self) {
        let window = self.dashboard_metric_window();
        if let Some(metric) = window.metrics().next()
            && !window
                .metrics()
                .any(|metric| metric == self.dashboard_selection.metric)
        {
            self.dashboard_selection.metric = metric;
        }
    }
}

/// The original summary cards link inward, never spawn a second owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DashboardDestination {
    Cpu,
    Memory,
    Processes,
    Events,
    /// Open the same alert-rules manager that the legacy Dashboard header
    /// exposed as a first-class action.
    AlertRules,
    /// Open the shared Saved Views document from the Dashboard action row.
    SavedViews,
}

impl DashboardDestination {
    #[must_use]
    pub const fn intent(self) -> SystemIntent {
        SystemIntent::DashboardDestination(self)
    }
}
