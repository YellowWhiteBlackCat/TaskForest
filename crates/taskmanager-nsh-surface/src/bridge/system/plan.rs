//! Shared System page vocabulary. A row is a fact, a typed control
//! group or a plot slot; cell viewports and graphical cards spend the
//! same ordered groups, not separately authored reports.
use taskforest_core::core::smart::SmartSelfTestKind;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::{
    SystemHistoryWindow, SystemPageSection, TimelineMetric, TimelineSelection, TimelineStatistic,
};
use taskmanager_application::{AppAction, AppPage};
use taskmanager_ui_contract::presentation::dashboard::MetricPaging;

use super::{
    DashboardDestination, DashboardView, SYSTEM_SECTIONS, section_label_key, section_token,
};
use crate::bridge::alert_events::unread_text;
use crate::bridge::{Session, SessionStatus, ViewModel};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemHardwareAction {
    Diagnostics,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SystemIntent {
    Section(SystemPageSection),
    Window(SystemHistoryWindow),
    Readout(TimelineSelection),
    MetricPage(MetricPaging),
    DashboardDestination(DashboardDestination),
    HardwareAction(SystemHardwareAction),
    SmartSelfTest {
        lease: crate::bridge::SmartLease,
        kind: SmartSelfTestKind,
    },
}

impl Session {
    /// Shared System controls dispatch through the same owner as the
    /// existing keyboard routes. Detached/stale controls do not act on
    /// another page or escalate a hardware operation.
    pub fn system_intent(&mut self, intent: SystemIntent) {
        if self.shell.page() != AppPage::System || !self.base_page_owns_input() {
            return;
        }
        match intent {
            SystemIntent::Section(section) => self.set_system_section(section),
            SystemIntent::SmartSelfTest { lease, kind } => {
                if self.system_section == SystemPageSection::Health {
                    self.arm_system_smart_test(lease, kind);
                }
            }
            SystemIntent::HardwareAction(SystemHardwareAction::Diagnostics) => {
                if self.system_section == SystemPageSection::Hardware {
                    self.open_diagnostic();
                }
            }
            _ if self.system_section != SystemPageSection::Dashboard => {}
            SystemIntent::Window(window) => self.set_dashboard_window(window),
            SystemIntent::Readout(selection) => {
                if self
                    .dashboard_metric_window()
                    .metrics()
                    .any(|metric| metric == selection.metric)
                {
                    self.set_dashboard_selection(selection);
                }
            }
            SystemIntent::MetricPage(step) => self.page_dashboard_metrics(step),
            SystemIntent::DashboardDestination(destination) => match destination {
                DashboardDestination::Cpu | DashboardDestination::Memory => {
                    self.select_device(if destination == DashboardDestination::Cpu {
                        "cpu"
                    } else {
                        "memory"
                    });
                    self.act(AppAction::SelectPage(AppPage::Performance));
                }
                DashboardDestination::Processes => {
                    self.act(AppAction::SelectPage(AppPage::Applications))
                }
                DashboardDestination::Events => self.open_alert_events(),
                DashboardDestination::AlertRules => self.open_alert_rules(),
                DashboardDestination::SavedViews => self.open_saved_views(),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SystemTone {
    #[default]
    Normal,
    Quiet,
    Warning,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemChoice {
    pub id: String,
    pub label: String,
    pub value: Option<String>,
    pub selected: bool,
    pub enabled: bool,
    pub tone: SystemTone,
    pub intent: SystemIntent,
}

impl SystemChoice {
    pub(in crate::bridge) fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        intent: SystemIntent,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: None,
            selected: false,
            enabled: true,
            tone: SystemTone::Normal,
            intent,
        }
    }

    #[must_use]
    pub fn text(&self) -> String {
        let prefix = if self.selected { "▸ " } else { "" };
        self.value.as_ref().map_or_else(
            || format!("{prefix}{}", self.label),
            |value| format!("{prefix}{} {value}", self.label),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SystemRow {
    Note {
        text: String,
        tone: SystemTone,
    },
    Fact {
        label: String,
        value: String,
        tone: SystemTone,
    },
    Choices(Vec<SystemChoice>),
    Plot(TimelineMetric),
}

impl Default for SystemRow {
    fn default() -> Self {
        Self::note(String::new(), SystemTone::Quiet)
    }
}

impl SystemRow {
    /// Identity excludes live values. Cell hosts add the document index
    /// so a repeated fact label cannot take another row's pointer binding.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::Note { .. } => "note".to_owned(),
            Self::Fact { label, .. } => label.clone(),
            Self::Choices(choices) => choices
                .iter()
                .map(|choice| choice.id.as_str())
                .collect::<Vec<_>>()
                .join("/"),
            Self::Plot(metric) => format!("plot-{}", metric.id()),
        }
    }

    pub(in crate::bridge) fn note(text: impl Into<String>, tone: SystemTone) -> Self {
        Self::Note {
            text: text.into(),
            tone,
        }
    }

    pub(in crate::bridge) fn fact(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self::Fact {
            label: label.into(),
            value: value.into(),
            tone: SystemTone::Normal,
        }
    }

    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Note { text, .. } => text.clone(),
            Self::Fact { label, value, .. } => format!("{label}: {value}"),
            Self::Choices(choices) => choices
                .iter()
                .map(SystemChoice::text)
                .collect::<Vec<_>>()
                .join("  "),
            Self::Plot(_) => String::new(),
        }
    }
}

/// Group headings and facts remain ordered when the viewport turns the
/// card into cell rows. A heading never carries a synthetic metric.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemGroup {
    pub title: Option<String>,
    pub rows: Vec<SystemRow>,
    pub metric: Option<TimelineMetric>,
}

impl SystemGroup {
    pub(in crate::bridge) fn report(title: impl Into<String>, rows: Vec<SystemRow>) -> Self {
        Self {
            title: Some(title.into()),
            rows,
            metric: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemPlan {
    pub section: SystemPageSection,
    pub navigation: SystemRow,
    pub groups: Vec<SystemGroup>,
}

impl SystemPlan {
    #[must_use]
    pub fn build(vm: &ViewModel) -> Self {
        let section = SYSTEM_SECTIONS
            .into_iter()
            .find(|section| section_token(*section) == vm.system_section)
            .unwrap_or_default();
        let navigation = SystemRow::Choices(
            SYSTEM_SECTIONS
                .into_iter()
                .map(|next| {
                    let mut choice = SystemChoice::new(
                        section_token(next),
                        t(section_label_key(next)),
                        SystemIntent::Section(next),
                    );
                    choice.selected = section == next;
                    choice
                })
                .collect(),
        );
        let groups = match section {
            SystemPageSection::Dashboard => vm
                .dashboard
                .as_ref()
                .map(|model| dashboard_groups(model, vm.alert_events_unread)),
            SystemPageSection::Hardware => vm.hardware_view.as_ref().map(|hw| {
                let mut hero = vec![SystemRow::note(&hw.hero_subtitle, SystemTone::Quiet)];
                if let Some(badge) = &hw.hero_badge {
                    hero.push(SystemRow::note(badge, SystemTone::Normal));
                }
                let mut groups = vec![SystemGroup {
                    rows: vec![SystemRow::Choices(vec![SystemChoice::new(
                        "system-diagnostics",
                        t("diagnostics.action"),
                        SystemIntent::HardwareAction(SystemHardwareAction::Diagnostics),
                    )])],
                    ..SystemGroup::default()
                }];
                groups.push(SystemGroup::report(&hw.hero_title, hero));
                if !hw.tiles.is_empty() {
                    groups.push(SystemGroup::report(
                        t("system.title"),
                        hw.tiles
                            .iter()
                            .map(|(label, value)| SystemRow::fact(label, value))
                            .collect(),
                    ));
                }
                groups.extend(hw.groups.iter().map(|group| {
                    SystemGroup::report(
                        &group.title,
                        group
                            .rows
                            .iter()
                            .map(|(label, value)| SystemRow::fact(label, value))
                            .collect(),
                    )
                }));
                groups
            }),
            SystemPageSection::Health => Some(vm.system_health.clone()),
        }
        .unwrap_or_else(|| {
            vec![SystemGroup {
                rows: vec![SystemRow::note(
                    if vm.status == SessionStatus::Waiting {
                        vm.warmup_hint()
                    } else {
                        t("empty.unavailable_title")
                    },
                    SystemTone::Quiet,
                )],
                ..SystemGroup::default()
            }]
        });
        Self {
            section,
            navigation,
            groups,
        }
    }

    /// Return the ordered interactive choices shared by cell and desktop hosts.
    /// Navigation choices come first, followed by choices in their rendered
    /// group order; facts and plots do not create synthetic focus targets.
    #[must_use]
    pub fn choices(&self) -> Vec<SystemChoice> {
        let mut choices = Vec::new();
        let mut append = |row: &SystemRow| {
            if let SystemRow::Choices(items) = row {
                choices.extend(items.iter().cloned());
            }
        };
        append(&self.navigation);
        for group in &self.groups {
            for row in &group.rows {
                append(row);
            }
        }
        choices
    }
}

fn dashboard_groups(model: &DashboardView, unread: usize) -> Vec<SystemGroup> {
    let destinations = [
        (
            DashboardDestination::Cpu,
            "summary-cpu",
            "common.cpu",
            model.cpu_summary.clone(),
        ),
        (
            DashboardDestination::Memory,
            "summary-memory",
            "common.memory",
            model.memory_summary.clone(),
        ),
        (
            DashboardDestination::Processes,
            "summary-apps",
            "dashboard.processes",
            model.process_text(),
        ),
        (
            DashboardDestination::Events,
            "summary-events",
            "dashboard.active_alerts",
            if unread == 0 {
                model.active_alerts.to_string()
            } else {
                format!("{} · {}", model.active_alerts, unread_text(unread))
            },
        ),
    ];
    let summaries = destinations
        .into_iter()
        .map(|(destination, id, label, value)| {
            let mut choice = SystemChoice::new(id, t(label), destination.intent());
            choice.value = Some(value);
            if destination == DashboardDestination::Events && model.active_alerts > 0 {
                choice.tone = SystemTone::Warning;
            }
            choice
        })
        .collect();
    // Keep the three legacy GPUI Dashboard header actions on the shared
    // System tree. The summary Events card remains a navigation card; this
    // action row is the direct Alert Rules / Event Center / Saved Views
    // surface both hosts can render with their own point/cell geometry.
    let actions = [
        (
            DashboardDestination::AlertRules,
            "dashboard-alert-rules",
            "alerts.manage",
        ),
        (
            DashboardDestination::Events,
            "dashboard-event-center",
            "events.title",
        ),
        (
            DashboardDestination::SavedViews,
            "dashboard-saved-views",
            "saved_views.title",
        ),
    ]
    .into_iter()
    .map(|(destination, id, label)| {
        let mut choice = SystemChoice::new(id, t(label), destination.intent());
        if destination == DashboardDestination::Events {
            choice.value = Some(format!("({unread})"));
            if model.active_alerts > 0 {
                choice.tone = SystemTone::Warning;
            }
        }
        choice
    })
    .collect();
    let windows = SystemHistoryWindow::ALL
        .into_iter()
        .map(|window| {
            let mut choice =
                SystemChoice::new(window.id(), window.label(), SystemIntent::Window(window));
            choice.selected = model.window == window;
            choice
        })
        .collect();
    let paging = [
        (
            MetricPaging::Previous,
            "dashboard.previous_metrics",
            model.visible.can_page_previous(),
        ),
        (
            MetricPaging::Next,
            "dashboard.next_metrics",
            model.visible.can_page_next(),
        ),
    ]
    .into_iter()
    .map(|(paging, label, available)| {
        let mut choice = SystemChoice::new(label, t(label), SystemIntent::MetricPage(paging));
        choice.enabled = available;
        choice
    })
    .collect();
    // The legacy GPUI renders this chrome action row before the summary
    // cards. The action row and the summary row are ONE band: the actions
    // are destinations, the summaries are destinations too, so they share a
    // row instead of spending two rows of the dashboard.
    let mut groups = vec![
        SystemGroup {
            rows: vec![SystemRow::Choices(actions), SystemRow::Choices(summaries)],
            ..SystemGroup::default()
        },
        SystemGroup::report(
            t("dashboard.history"),
            vec![
                SystemRow::Choices(windows),
                SystemRow::note(&model.coverage, SystemTone::Quiet),
                SystemRow::Choices(paging),
            ],
        ),
    ];
    groups.extend(model.cards.iter().map(|card| {
        let choices = [
            (TimelineStatistic::Latest, "dashboard.latest"),
            (TimelineStatistic::Peak, "dashboard.peak"),
        ]
        .into_iter()
        .map(|(stat, label)| {
            let selection = TimelineSelection::new(card.metric, stat);
            let mut choice = SystemChoice::new(
                format!("{}-{label}", card.metric.id()),
                t(label),
                SystemIntent::Readout(selection),
            );
            choice.value = Some(card.statistic(stat));
            choice.selected = selection == model.selection;
            choice
        })
        .collect();
        let mut rows = vec![SystemRow::Choices(choices), SystemRow::Plot(card.metric)];
        rows.extend(
            card.percentile_lines()
                .map(|(label, value)| SystemRow::fact(t(label), value)),
        );
        SystemGroup {
            title: Some(t(card.label_key()).to_owned()),
            rows,
            metric: Some(card.metric),
        }
    }));
    groups
}
