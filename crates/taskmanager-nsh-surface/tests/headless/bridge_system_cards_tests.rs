use super::plan::SystemHardwareAction;
use super::{
    DashboardDestination, DashboardView, MetricPaging, Session, SystemIntent, SystemPlan,
    SystemRow, dmi_identity_rows,
};
use crate::bridge::PageKind;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::{
    SystemHistoryWindow, SystemPageSection, TimelineMetric, TimelineSelection, TimelineSeries,
    TimelineStatistic,
};
use taskmanager_application::{AppAction, AppPage};
use taskmanager_ui_contract::presentation::dashboard::DashboardMetricWindow;
use unicode_width::UnicodeWidthStr;

fn system() -> Session {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::System));
    session
}

#[test]
fn system_device_rows_keep_only_present_accepted_dmi_identity() {
    use taskforest_core::core::metrics::DmiIdentityFacts;

    let identity = DmiIdentityFacts {
        system_serial: Some("SYS-42".to_owned()),
        system_uuid: Some("00112233-4455-6677-8899-aabbccddeeff".to_owned()),
        board_asset_tag: Some("BOARD-7".to_owned()),
        system_sku: Some("SKU-9".to_owned()),
        ..DmiIdentityFacts::default()
    };
    let rows = dmi_identity_rows(Some(&identity));
    assert_eq!(rows.len(), 4);
    assert!(
        rows.iter().any(|(label, value)| {
            label == t("system.field.system_serial") && value == "SYS-42"
        })
    );
    assert!(rows.iter().any(|(label, value)| {
        label == t("system.field.product_uuid") && value == "00112233-4455-6677-8899-aabbccddeeff"
    }));
    assert!(
        rows.iter()
            .any(|(label, value)| { label == t("system.field.asset_tag") && value == "BOARD-7" })
    );
    assert!(
        rows.iter()
            .any(|(label, value)| { label == t("system.field.system_sku") && value == "SKU-9" })
    );

    let blank = DmiIdentityFacts {
        system_serial: Some("  ".to_owned()),
        ..DmiIdentityFacts::default()
    };
    assert!(dmi_identity_rows(Some(&blank)).is_empty());
    assert!(dmi_identity_rows(None).is_empty());
}

#[test]
fn dashboard_card_windows_keep_visible_readout_and_directions_on_owner_data() {
    let mut session = system();
    session.system_intent(SystemIntent::Window(SystemHistoryWindow::OneMinute));
    let initial = session.view_model();
    let dashboard = initial.dashboard.expect("dashboard");
    assert_eq!(dashboard.window, SystemHistoryWindow::OneMinute);
    assert_eq!(
        dashboard.cards.iter().map(|c| c.metric).collect::<Vec<_>>(),
        [TimelineMetric::Cpu, TimelineMetric::Memory]
    );
    let series = session
        .shell
        .system_timeline_series(SystemHistoryWindow::OneMinute);
    let cpu = dashboard.card(TimelineMetric::Cpu).expect("cpu");
    assert!(std::sync::Arc::ptr_eq(
        &cpu.samples,
        &series.samples(TimelineMetric::Cpu)
    ));
    assert_eq!(
        cpu.readout(TimelineStatistic::Peak),
        series.readout(TimelineSelection::new(
            TimelineMetric::Cpu,
            TimelineStatistic::Peak
        ))
    );

    session.system_intent(SystemIntent::MetricPage(MetricPaging::Next));
    let use_peak = TimelineSelection::new(TimelineMetric::Network, TimelineStatistic::Peak);
    session.system_intent(SystemIntent::Readout(use_peak));
    let model = session.view_model();
    let data = model.dashboard.as_ref().expect("dashboard");
    assert_eq!(data.selection, use_peak);
    assert_eq!(
        data.cards.iter().map(|c| c.metric).collect::<Vec<_>>(),
        [TimelineMetric::Disk, TimelineMetric::Network]
    );
    let network = data.card(TimelineMetric::Network).expect("network");
    let peak = network.statistic(TimelineStatistic::Peak);
    assert!(
        peak.contains("MiB/s"),
        "observed throughput with unit: {peak}"
    );
    let plan = SystemPlan::build(&model);
    assert!(plan.groups.iter().flat_map(|g| &g.rows).any(|r| {
        matches!(r, SystemRow::Choices(choices) if choices.iter().any(|c| c.selected &&
            c.intent == SystemIntent::Readout(use_peak) && c.value.as_deref() == Some(&peak)))
    }));
    let rows = crate::snapshot::frame_rows(&model, 92, 28);
    assert!(rows.iter().any(
        |r| r.system == Some(SystemRow::Plot(TimelineMetric::Network))
            && r.text.chars().any(|c| matches!(c, '▁'..='█'))
    ));
    assert!(rows.iter().any(|r| r.text.contains(&peak)));
    assert!(
        rows.iter()
            .all(|r| r.text.width() <= 92 && r.target.is_none())
    );

    session.system_intent(SystemIntent::Window(SystemHistoryWindow::SixtyMinutes));
    let final_model = session.view_model().dashboard.expect("dashboard");
    assert_eq!(final_model.window, SystemHistoryWindow::SixtyMinutes);
    assert_eq!(final_model.selection.metric, TimelineMetric::Cpu);
    assert!(!final_model.visible.can_page_previous());
}

#[test]
fn dashboard_header_actions_reuse_shared_panel_owner_routes() {
    let plan = SystemPlan::build(&system().view_model());
    let actions = plan
        .groups
        .iter()
        .flat_map(|group| &group.rows)
        .find_map(|row| match row {
            SystemRow::Choices(choices)
                if choices
                    .iter()
                    .any(|choice| choice.id == "dashboard-alert-rules") =>
            {
                Some(choices)
            }
            _ => None,
        })
        .expect("Dashboard header action choices");

    assert!(actions.iter().any(|choice| {
        choice.id == "dashboard-alert-rules"
            && choice.intent == SystemIntent::DashboardDestination(DashboardDestination::AlertRules)
    }));
    assert!(actions.iter().any(|choice| {
        choice.id == "dashboard-event-center"
            && choice.intent == SystemIntent::DashboardDestination(DashboardDestination::Events)
    }));
    assert!(actions.iter().any(|choice| {
        choice.id == "dashboard-saved-views"
            && choice.intent == SystemIntent::DashboardDestination(DashboardDestination::SavedViews)
    }));
    let first_dashboard_choices = plan
        .groups
        .first()
        .and_then(|group| group.rows.first())
        .and_then(|row| match row {
            SystemRow::Choices(choices) => choices.first(),
            _ => None,
        })
        .expect("header actions precede summary cards");
    assert_eq!(first_dashboard_choices.id, "dashboard-alert-rules");
    // The actions and the summary destinations share ONE band: two rows of
    // destinations would cost a row of charts on every window size.
    let dashboard_rows = &plan.groups.first().expect("dashboard band").rows;
    assert_eq!(
        dashboard_rows.len(),
        2,
        "the dashboard destinations must share one band"
    );
    assert!(matches!(
        dashboard_rows[1],
        SystemRow::Choices(ref choices)
            if choices.iter().any(|choice| choice.id == "summary-cpu")
    ));

    let mut rules = system();
    rules.system_intent(SystemIntent::DashboardDestination(
        DashboardDestination::AlertRules,
    ));
    assert!(rules.view_model().alert_rules.is_some());

    let mut events = system();
    events.system_intent(SystemIntent::DashboardDestination(
        DashboardDestination::Events,
    ));
    assert!(events.view_model().event_center.is_some());

    let mut views = system();
    views.system_intent(SystemIntent::DashboardDestination(
        DashboardDestination::SavedViews,
    ));
    assert!(views.view_model().saved_views.is_some());
}

#[test]
fn hardware_diagnostics_choice_reuses_shared_owner_route() {
    let mut session = system();
    session.system_intent(SystemIntent::Section(SystemPageSection::Hardware));
    let plan = SystemPlan::build(&session.view_model());
    let choice = plan
        .groups
        .iter()
        .flat_map(|group| &group.rows)
        .find_map(|row| match row {
            SystemRow::Choices(choices) => choices
                .iter()
                .find(|choice| choice.id == "system-diagnostics"),
            _ => None,
        })
        .expect("Hardware diagnostics action choice");
    assert_eq!(choice.label, t("diagnostics.action"));
    assert_eq!(
        choice.intent,
        SystemIntent::HardwareAction(SystemHardwareAction::Diagnostics)
    );

    session.system_intent(choice.intent.clone());
    assert!(session.view_model().diagnostic.is_some());
    session.close_diagnostic();
    assert!(session.view_model().diagnostic.is_none());

    let mut dashboard = system();
    dashboard.system_intent(SystemIntent::HardwareAction(
        SystemHardwareAction::Diagnostics,
    ));
    assert!(dashboard.view_model().diagnostic.is_none());
}

#[test]
fn an_empty_card_keeps_its_labels_but_never_paints_a_zero_measurement() {
    let mut model = system().view_model();
    model.dashboard = Some(DashboardView::build(
        &TimelineSeries::default(),
        SystemHistoryWindow::OneMinute,
        DashboardMetricWindow::resolve(0, 2),
        TimelineSelection::default(),
        None,
        0,
    ));
    let rows = crate::snapshot::frame_rows(&model, 64, 32);
    let plot = rows
        .iter()
        .find(|row| row.system == Some(SystemRow::Plot(TimelineMetric::Cpu)))
        .expect("shared empty plot");
    assert_eq!(plot.text, t("common.collecting_telemetry"));
    let readouts = rows
        .iter()
        .filter(|row| {
            matches!(row.system.as_ref(), Some(SystemRow::Choices(pills))
        if pills
            .iter()
            .any(|p| matches!(&p.intent, SystemIntent::Readout(_))))
        })
        .collect::<Vec<_>>();
    assert!(!readouts.is_empty());
    assert!(readouts.iter().all(|row| row.text.contains(t("dashboard.unavailable")) && !row.text.contains("0.0 %")));
}

#[test]
fn hardware_tiles_and_health_states_are_readable_documents_without_repeat() {
    use taskmanager_shell::fixture::health::seed_shell_health;
    let mut session = system();
    session.system_intent(SystemIntent::Section(SystemPageSection::Hardware));
    let model = session.view_model();
    let hw = model.hardware_view.as_ref().expect("hardware");
    let first_tile = hw.tiles.first().expect("parameter tile");
    let plan = SystemPlan::build(&model);
    let tiles = plan.groups.iter().flat_map(|group| &group.rows).filter(|row| {
        matches!(row, SystemRow::Fact {label, value, ..} if label == &first_tile.0 && value == &first_tile.1)
    }).count();
    assert_eq!(tiles, 1);
    assert!(
        model.system_body.contains(&first_tile.1),
        "copy uses the same facts"
    );

    seed_shell_health(&mut session.shell);
    session.system_intent(SystemIntent::Section(SystemPageSection::Health));
    let model = session.view_model();
    let body = crate::snapshot::frame_text(&model, 100, 128);
    for key in [
        "health.storage",
        "health.sensors",
        "health.read_only",
        "health.inodes",
    ] {
        assert!(body.contains(t(key)), "missing {key}:\n{body}");
    }
    assert!(body.contains("/srv/archive"));
    assert!(!body.contains(t("dashboard.active_alerts")));
    assert!(crate::snapshot::frame_rows_at(&model, 40, 8, usize::MAX).1 > 0);
}

#[test]
fn health_smart_choices_freeze_one_disk_lease_for_short_and_extended_tests() {
    use taskforest_core::core::smart::SmartSelfTestKind;
    use taskmanager_shell::fixture::health::seed_smart_self_test_capabilities;

    let mut session = system();
    seed_smart_self_test_capabilities(&mut session.shell);
    session.system_intent(SystemIntent::Section(SystemPageSection::Health));
    let model = session.view_model();
    assert!(SystemPlan::build(&model).groups.iter().any(|group| {
        group.title.as_deref() == Some(t("health.smart_self_test"))
            && group.rows.iter().any(|row| {
                matches!(row, SystemRow::Fact { label, value, tone: _ }
                    if label == t("common.status") && value == t("health.unavailable"))
            })
    }));
    assert!(SystemPlan::build(&model).groups.iter().any(|group| {
        group.title.as_deref() == Some(t("health.smart_self_test"))
            && group.rows.iter().any(|row| {
                matches!(row, SystemRow::Note { text, .. }
                    if text == t("health.confirmation_required"))
            })
    }));
    let choices = SystemPlan::build(&model)
        .groups
        .into_iter()
        .flat_map(|group| group.rows)
        .find_map(|row| match row {
            SystemRow::Choices(choices)
                if choices
                    .iter()
                    .any(|choice| choice.id == "health-short-test") =>
            {
                Some(choices)
            }
            _ => None,
        })
        .expect("health SMART choices");
    assert!(choices.iter().any(|choice| {
        matches!(
            &choice.intent,
            SystemIntent::SmartSelfTest {
                kind: SmartSelfTestKind::Short,
                ..
            }
        )
    }));
    let extended = choices
        .iter()
        .find(|choice| choice.id == "health-extended-test")
        .expect("extended support choice");
    assert!(matches!(
        &extended.intent,
        SystemIntent::SmartSelfTest {
            kind: SmartSelfTestKind::Extended,
            ..
        }
    ));
    session.system_intent(extended.intent.clone());
    assert_eq!(
        session.view_model().overlay.map(|overlay| overlay.title),
        Some(t("health.confirm_title").to_owned())
    );
    session.dismiss_overlay();
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn health_smart_tests_expose_typed_kinds_and_reject_stale_generation() {
    use taskforest_core::core::smart::SmartSelfTestSupport;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = system();
    let mut snapshot = session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .expect("demo snapshot")
        .clone();
    let disk = &mut snapshot.disks[0];
    disk.smart_self_test_capabilities.short = SmartSelfTestSupport::Supported;
    disk.smart_self_test_capabilities.extended = SmartSelfTestSupport::Supported;
    let device_key = format!("disk:{}", disk.device_id);
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Snapshot(Box::new(Some(snapshot))),
    );
    session.select_device(&device_key);
    session.system_intent(SystemIntent::Section(SystemPageSection::Health));
    let choices = SystemPlan::build(&session.view_model())
        .groups
        .iter()
        .flat_map(|group| &group.rows)
        .find_map(|row| {
            let SystemRow::Choices(choices) = row else {
                return None;
            };
            choices
                .iter()
                .any(|choice| choice.id == "health-short-test")
                .then(|| choices.clone())
        })
        .expect("SMART choices");
    assert!(choices.iter().any(|choice| {
        matches!(
            &choice.intent,
            SystemIntent::SmartSelfTest {
                kind: taskforest_core::core::smart::SmartSelfTestKind::Short,
                ..
            }
        )
    }));
    assert!(choices.iter().any(|choice| {
        matches!(
            &choice.intent,
            SystemIntent::SmartSelfTest {
                kind: taskforest_core::core::smart::SmartSelfTestKind::Extended,
                ..
            }
        )
    }));

    let stale = choices
        .iter()
        .find(|choice| choice.id == "health-short-test")
        .expect("short choice")
        .intent
        .clone();
    let mut replaced = session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .expect("snapshot")
        .clone();
    let disk = &mut replaced.disks[0];
    disk.device_generation = disk.device_generation.next();
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Snapshot(Box::new(Some(replaced))),
    );
    session.system_intent(stale);
    assert!(session.shell.pending_smart_self_test().is_none());
}

#[test]
fn late_dashboard_choices_cannot_change_a_device_or_range_behind_an_inspector() {
    let mut session = system();
    session.select_device("cpu");
    let prior = session.view_model();
    let window = prior.dashboard.expect("initial dashboard").window;
    assert_eq!(prior.selected_device.as_deref(), Some("cpu"));

    session.open_settings();
    assert!(session.view_model().settings.is_some());
    session.system_intent(SystemIntent::Window(SystemHistoryWindow::SixtyMinutes));
    session.system_intent(SystemIntent::DashboardDestination(
        DashboardDestination::Memory,
    ));

    let blocked = session.view_model();
    assert_eq!(blocked.selected_device.as_deref(), Some("cpu"));
    assert_eq!(blocked.page, PageKind::System);
    assert!(blocked.settings.is_some());
    assert_eq!(
        blocked.dashboard.expect("unchanged dashboard").window,
        window
    );

    session.dismiss_panel();
    session.system_intent(SystemIntent::DashboardDestination(
        DashboardDestination::Memory,
    ));
    let accepted = session.view_model();
    assert_eq!(accepted.page, PageKind::Performance);
    assert_eq!(accepted.selected_device.as_deref(), Some("memory"));
}

#[test]
fn hardware_copy_uses_the_shared_body_and_is_scoped_to_the_hardware_section() {
    let mut session = system();
    assert!(session.copyable_system_body().is_none());
    session.set_system_section(SystemPageSection::Hardware);
    let body = session.copyable_system_body().expect("hardware body");
    assert!(!body.is_empty());
    assert!(body.contains(t("system.title")));
    session.set_system_section(SystemPageSection::Health);
    assert!(session.copyable_system_body().is_none());
}
