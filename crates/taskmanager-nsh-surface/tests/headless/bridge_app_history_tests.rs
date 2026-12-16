// test-intent: behavior
use std::sync::Arc;

use taskforest_core::core::history::{ApplicationHistoryIdentity, HistoryWindow};
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::{history_window_label, t};
use taskmanager_application::{
    AppAction, AppPage, ApplicationHistoryMetricSeries, ApplicationHistoryProjection,
    ApplicationHistoryRow, ApplicationHistoryStatus,
};
use taskmanager_shell::presentation::missing_value;

use super::{HistoryAction, HistoryView, Session};

fn row(index: usize) -> ApplicationHistoryRow {
    ApplicationHistoryRow {
        identity: ApplicationHistoryIdentity::UnverifiedProcessName(format!("demo-app-{index}")),
        cpu_usage: Some(ApplicationHistoryMetricSeries {
            samples: Arc::from([2.0, f32::NAN, 16.25]),
            sample_times_ms: Arc::from([10, 20, 30]),
            peak_value: Some(16.25),
            peak_measured_at_ms: Some(30),
            observed: 2,
            gaps: 1,
            clock_jumps: 0,
        }),
        memory: None,
        process_count: None,
    }
}

fn replay(count: usize) -> ApplicationHistoryProjection {
    ApplicationHistoryProjection {
        status: ApplicationHistoryStatus::Ready,
        selected_window: HistoryWindow::SevenDays,
        rows_window: Some(HistoryWindow::OneHour),
        rows: (0..count).map(row).collect::<Vec<_>>().into(),
        source_request: None,
        refreshing: true,
        failure: None,
        unavailable_reason: None,
        loaded_at_ms: None,
    }
}

#[test]
fn old_window_stays_identified_and_missing_peaks_remain_missing() {
    let vm = HistoryView::project(replay(61), UnitPreferences::default(), true, 1);
    assert_eq!(vm.window, HistoryWindow::SevenDays);
    assert!(
        vm.notice
            .as_ref()
            .is_some_and(|value| value.contains(history_window_label(HistoryWindow::OneHour)))
    );
    assert_eq!(vm.refreshing_label(), t("history.application.refreshing"));
    assert_eq!((vm.current_page, vm.page_count), (1, 2));
    assert_eq!(vm.rows.len(), 1);
    let row = &vm.rows[0];
    assert_eq!(row.name, "demo-app-60");
    assert_eq!(row.identity_label, t("history.application.unverified"));
    assert_eq!(row.peak_cpu, "16.3%");
    assert_eq!(row.peak_memory, missing_value());
    assert_eq!(row.peak_processes, missing_value());
    assert!(row.trend.contains(' ') && row.trend.ends_with('█'));
}

#[test]
fn disabled_demo_never_invents_a_replay_or_accepts_a_request() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::AppHistory));
    let initial = session.view_model().history;
    session.history_action(HistoryAction::SelectWindow(HistoryWindow::SevenDays));
    session.history_action(HistoryAction::Refresh);
    session.history_action(HistoryAction::NextPage);
    assert_eq!(initial, session.view_model().history);
    assert!(!initial.replay_enabled && initial.rows.is_empty());
    assert!(
        initial
            .notice
            .as_ref()
            .is_some_and(|state| state.contains(t("history.application.disabled")))
    );
}
