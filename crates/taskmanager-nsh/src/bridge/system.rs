//! System-page section projections (GPUI System page, text form).
//!
//! The section vocabulary and order mirror GPUI's header pills
//! (Dashboard / Hardware / Health). The Hardware body folds the
//! shared system-information groups — the single cross-frontend owner
//! projection the About surface also binds; GPUI's graphical hero/
//! tile/card rendering, memory-inventory card, and copy affordance
//! stay deferred (NSH-0701). The Health body reuses the system-health
//! builder behind the health bar. The Dashboard body folds the owner
//! timeline readouts (Latest/Peak per metric, GPUI pill spellings)
//! plus the process/alert summary counts; the graphical history grid,
//! window selection, and metric paging stay deferred.

use taskforest_core::core::appearance::DesktopAppearance;
use taskforest_core::core::hardware::HardwareInfo;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::{
    SystemHistoryWindow, SystemPageSection, TimelineMetric, TimelineSelection, TimelineSeries,
    TimelineStatistic,
};
use taskmanager_ui_contract::presentation::dashboard::{DashboardMetricWindow, MetricPaging};

use super::Session;
use taskmanager_shell::presentation::missing_value;
use taskmanager_shell::presentation::system_information::groups;

/// The section pill order GPUI's System header renders.
pub(crate) const SYSTEM_SECTIONS: [SystemPageSection; 3] = [
    SystemPageSection::Dashboard,
    SystemPageSection::Hardware,
    SystemPageSection::Health,
];

/// Stable view-model token for one section (pill identity).
#[must_use]
pub(crate) const fn section_token(section: SystemPageSection) -> &'static str {
    match section {
        SystemPageSection::Dashboard => "dashboard",
        SystemPageSection::Hardware => "hardware",
        SystemPageSection::Health => "health",
    }
}

/// Owner locale key for one section pill label (GPUI pill copy).
#[must_use]
pub(crate) const fn section_label_key(section: SystemPageSection) -> &'static str {
    match section {
        SystemPageSection::Dashboard => "dashboard.title",
        SystemPageSection::Hardware => "dashboard.hardware",
        SystemPageSection::Health => "health.title",
    }
}

/// Hardware section body: grouped owner rows in group order. No
/// hardware fact renders the shared unavailable line, never a
/// fabricated group.
pub(super) fn hardware_text(
    hardware: Option<&HardwareInfo>,
    appearance: DesktopAppearance,
) -> String {
    let Some(hardware) = hardware else {
        return t("empty.unavailable_title").to_owned();
    };
    let mut out = String::new();
    for group in groups(hardware, appearance) {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(t(group.title_key));
        for row in group.rows {
            out.push_str(&format!("\n{}: {}", t(row.label_key), row.value));
        }
    }
    out
}

/// GPUI history-card label/unit vocabulary per metric.
const METRIC_UNITS: [(TimelineMetric, &str, &str); 4] = [
    (TimelineMetric::Cpu, "common.cpu", "%"),
    (TimelineMetric::Memory, "common.memory", "%"),
    (TimelineMetric::Disk, "dashboard.disk_io", "MiB/s"),
    (TimelineMetric::Network, "dashboard.network_io", "MiB/s"),
];

/// Dashboard section body: the summary counts line (GPUI Counts form)
/// followed by one Latest/Peak readout line per visible metric.
/// Missing readouts render the typed unavailable copy, never a zero.
pub(super) fn dashboard_text(
    series: &TimelineSeries,
    process_count: Option<usize>,
    active_alerts: usize,
    visible: &[TimelineMetric],
) -> String {
    let mut out = format!(
        "{} {} · {} {}",
        t("dashboard.processes"),
        process_count.map_or_else(missing_value, |count| count.to_string()),
        t("dashboard.active_alerts"),
        active_alerts,
    );
    for (metric, label_key, unit) in METRIC_UNITS
        .into_iter()
        .filter(|(metric, _, _)| visible.contains(metric))
    {
        out.push_str(&format!(
            "\n{}: {} {} · {} {}",
            t(label_key),
            t("dashboard.latest"),
            format_readout(series, metric, TimelineStatistic::Latest, unit),
            t("dashboard.peak"),
            format_readout(series, metric, TimelineStatistic::Peak, unit),
        ));
    }
    out
}

/// GPUI `format_readout`: one-decimal value with its unit, or the
/// typed unavailable line.
fn format_readout(
    series: &TimelineSeries,
    metric: TimelineMetric,
    statistic: TimelineStatistic,
    unit: &str,
) -> String {
    series
        .readout(TimelineSelection::new(metric, statistic))
        .map_or_else(
            || t("dashboard.unavailable").to_owned(),
            |readout| format!("{:.1} {unit}", readout.value),
        )
}

impl Session {
    /// Set the dashboard history window (frontend-local state, GPUI
    /// `DashboardState.history_window` parity).
    pub fn set_dashboard_window(&mut self, window: SystemHistoryWindow) {
        self.dashboard_window = window;
        self.dashboard_first_metric = 0;
    }

    /// Current dashboard metric window (two visible metrics, the
    /// text-grid page size) resolved through the owner rule.
    pub(crate) fn dashboard_metric_window(&self) -> DashboardMetricWindow {
        DashboardMetricWindow::resolve(self.dashboard_first_metric, 2)
    }

    /// Page the dashboard metric window (GPUI paging pills parity;
    /// owner `paged` clamps at both ends).
    pub fn page_dashboard_metrics(&mut self, step: MetricPaging) {
        self.dashboard_first_metric = self.dashboard_metric_window().paged(step).first;
    }

    /// Select the dashboard readout statistic (GPUI readout pills
    /// parity).
    pub fn set_dashboard_selection(&mut self, selection: TimelineSelection) {
        self.dashboard_selection = selection;
    }
}
