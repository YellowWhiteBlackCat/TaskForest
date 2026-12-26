// test-intent: behavior
use std::sync::Arc;

use taskforest_core::core::history::{
    ApplicationHistoryIdentity, HistoryMetric, HistorySeriesKey, HistoryWindow,
};
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::{history_window_label, t};
use taskmanager_application::{
    AppAction, AppPage, ApplicationHistoryCapability, ApplicationHistoryMetricSeries,
    ApplicationHistoryProjection, ApplicationHistoryRow, ApplicationHistoryStatus,
    HistoryReplayCompletion, HistoryReplayCompletionDisposition, HistoryReplayCompletionOutcome,
    HistoryReplayController, HistoryReplayError, HistoryReplayErrorKind, HistoryReplayRequest,
    HistoryReplayRow,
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
fn seeded_demo_history_renders_rows_through_the_replay_controller() {
    let mut session = Session::demo();
    session.seed_demo_app_history();
    session.act(AppAction::SelectPage(AppPage::AppHistory));
    let view = session.view_model().history;
    assert!(view.replay_enabled);
    assert!(view.notice.is_none());
    assert_eq!(view.rows.len(), 5);
    assert_eq!(view.rows[0].name, "code-indexer");
    assert_eq!(view.rows[0].peak_cpu, "42.5%");
    assert_eq!(view.rows[0].peak_memory, "1.2 GiB");
    assert_eq!(view.rows[0].peak_processes, "12");
    assert!(view.rows.iter().all(|row| row.name != missing_value()));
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

fn completed_app_read(value: f32) -> HistoryReplayCompletionOutcome {
    let identity = ApplicationHistoryIdentity::verified_launcher("fixture.example.Editor")
        .expect("fixture launcher");
    HistoryReplayCompletionOutcome::Loaded(Arc::from([HistoryReplayRow {
        key: HistorySeriesKey::for_application(HistoryMetric::ApplicationCpuUsagePct, identity),
        samples: Arc::from([value]),
        sample_times_ms: Arc::from([1_000]),
        peak_value: Some(f64::from(value)),
        peak_measured_at_ms: Some(900),
        observed: 1,
        gaps: 0,
        clock_jumps: 0,
    }]))
}

fn complete(
    owner: &mut HistoryReplayController,
    request: HistoryReplayRequest,
    outcome: HistoryReplayCompletionOutcome,
) {
    assert_eq!(
        owner.complete(HistoryReplayCompletion {
            request,
            loaded_at_ms: request.id().get() * 1_000,
            outcome,
        }),
        HistoryReplayCompletionDisposition::Applied,
    );
}

fn read_view(owner: &HistoryReplayController) -> Arc<HistoryView> {
    HistoryView::project(
        owner.application_history_projection(ApplicationHistoryCapability::Available),
        UnitPreferences::default(),
        true,
        0,
    )
}

fn fixture_reader() -> HistoryReplayController {
    let mut owner = HistoryReplayController::default();
    let initial = owner.open().expect("request the first hour");
    complete(&mut owner, initial, completed_app_read(42.0));
    owner
}

fn assert_retained_failure(view: &HistoryView, kind: HistoryReplayErrorKind, scope: HistoryWindow) {
    let notice = view.notice.as_deref().expect("failed read must be visible");
    let expected = t("perf.replay.load_failed").replace("{kind}", kind.stable_code());
    assert!(notice.contains(&expected), "missing failure in {notice:?}");
    assert!(
        notice.contains(history_window_label(scope)),
        "missing last successful range in {notice:?}",
    );
    assert!(!notice.contains("fixture-private-error-detail"));
}

#[test]
fn app_history_same_window_failure_does_not_pass_off_retained_rows_as_fresh() {
    let mut owner = fixture_reader();
    let good = read_view(&owner);
    assert_eq!(good.rows.len(), 1);
    assert!(good.notice.is_none());

    let reload = owner.refresh().expect("refresh the same hour");
    complete(
        &mut owner,
        reload,
        HistoryReplayCompletionOutcome::Failed(HistoryReplayError::new(
            HistoryReplayErrorKind::Read,
            "fixture-private-error-detail",
        )),
    );
    let projection = owner.application_history_projection(ApplicationHistoryCapability::Available);
    assert_eq!(projection.status, ApplicationHistoryStatus::Ready);
    assert_eq!(projection.rows_window, Some(HistoryWindow::OneHour));
    assert_eq!(
        projection.failure.as_ref().map(HistoryReplayError::kind),
        Some(HistoryReplayErrorKind::Read),
    );
    let retained = read_view(&owner);
    assert_eq!(retained.window, HistoryWindow::OneHour);
    assert_eq!(retained.rows, good.rows);
    assert!(!retained.refreshing);
    assert_retained_failure(
        &retained,
        HistoryReplayErrorKind::Read,
        HistoryWindow::OneHour,
    );
}

#[test]
fn app_history_failed_window_change_preserves_its_old_scope_until_a_successful_retry() {
    let mut owner = fixture_reader();
    let good = read_view(&owner);
    let requested = owner
        .select_window(HistoryWindow::TwentyFourHours)
        .expect("request a wider window");
    complete(
        &mut owner,
        requested,
        HistoryReplayCompletionOutcome::Failed(HistoryReplayError::new(
            HistoryReplayErrorKind::Decode,
            "fixture-private-error-detail",
        )),
    );
    let projection = owner.application_history_projection(ApplicationHistoryCapability::Available);
    assert_eq!(projection.status, ApplicationHistoryStatus::Ready);
    assert_eq!(projection.rows_window, Some(HistoryWindow::OneHour));
    assert_eq!(
        projection.failure.as_ref().map(HistoryReplayError::kind),
        Some(HistoryReplayErrorKind::Decode),
    );
    let retained = read_view(&owner);
    assert_eq!(retained.window, HistoryWindow::TwentyFourHours);
    assert_eq!(retained.rows, good.rows);
    assert_retained_failure(
        &retained,
        HistoryReplayErrorKind::Decode,
        HistoryWindow::OneHour,
    );

    let retry = owner.refresh().expect("retry the wider window");
    let refreshing = read_view(&owner);
    assert!(refreshing.refreshing);
    assert_eq!(refreshing.rows, good.rows);
    assert!(
        refreshing
            .notice
            .as_deref()
            .is_some_and(|notice| notice.contains(history_window_label(HistoryWindow::OneHour))),
    );
    assert_eq!(
        owner.complete(HistoryReplayCompletion {
            request: requested,
            loaded_at_ms: 9_000,
            outcome: completed_app_read(99.0),
        }),
        HistoryReplayCompletionDisposition::StaleIgnored,
    );
    complete(&mut owner, retry, completed_app_read(18.0));
    let current = read_view(&owner);
    assert_eq!(current.window, HistoryWindow::TwentyFourHours);
    assert_ne!(current.rows, good.rows);
    assert!(!current.refreshing);
    assert!(current.notice.is_none());
}

#[test]
fn app_history_empty_last_success_keeps_its_real_scope_after_a_read_failure() {
    let mut owner = HistoryReplayController::default();
    let first = owner.open().expect("request a first empty window");
    complete(
        &mut owner,
        first,
        HistoryReplayCompletionOutcome::Loaded(Arc::from([])),
    );
    let wider = owner
        .select_window(HistoryWindow::TwentyFourHours)
        .expect("try a wider empty window");
    complete(
        &mut owner,
        wider,
        HistoryReplayCompletionOutcome::Failed(HistoryReplayError::new(
            HistoryReplayErrorKind::Read,
            "fixture-private-error-detail",
        )),
    );
    let view = read_view(&owner);
    assert!(view.rows.is_empty());
    assert!(
        view.notice
            .as_deref()
            .is_some_and(|notice| notice.contains(t("perf.replay.last_good_window")))
    );
    assert_eq!(view.window, HistoryWindow::TwentyFourHours);
    assert_retained_failure(&view, HistoryReplayErrorKind::Read, HistoryWindow::OneHour);
}
