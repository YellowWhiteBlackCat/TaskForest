// test-intent: behavior
use std::time::{Duration, Instant};

use taskmanager_application::i18n::t;
use taskmanager_application::{AppAction, AppPage, RefreshRequest};
use taskmanager_shell::ShellApp;
use taskmanager_shell::fixture::edit_snapshot;

use super::{Phase, Session};
use crate::bridge::SessionStatus;

#[test]
fn first_frame_thresholds_are_presentation_only() {
    assert_eq!(Phase::after(Duration::from_millis(4999)), Phase::Initial);
    assert_eq!(Phase::after(Duration::from_secs(5)), Phase::Slow);
    assert_eq!(Phase::after(Duration::from_millis(14999)), Phase::Slow);
    assert_eq!(Phase::after(Duration::from_secs(15)), Phase::Retryable);
    assert!(Session::demo().view_model().warmup_hint().is_empty());
    assert!(
        Session::failed(String::new())
            .view_model()
            .warmup_hint()
            .is_empty()
    );
}

#[test]
fn retry_uses_dashboard_without_publishing_a_partial_frame_or_overriding_inventory_refresh() {
    let mut session = Session::with_defaults(ShellApp::new(), None, false, None);
    session.act(AppAction::SelectPage(AppPage::Services));
    session.warmup_started = Instant::now()
        .checked_sub(Duration::from_secs(16))
        .expect("test clock");
    assert_eq!(
        session.view_model().refresh_request(),
        RefreshRequest::Services
    );
    session.act(AppAction::SelectPage(AppPage::Performance));
    let stalled = session.view_model();
    assert_eq!(stalled.status, SessionStatus::Waiting);
    assert_eq!(
        stalled.warmup_hint(),
        t("common.telemetry_warming_up_retry")
    );
    assert_eq!(stalled.refresh_request(), RefreshRequest::Dashboard);
    session.request_refresh(stalled.refresh_request());
    let retried = session.view_model();
    assert_eq!(retried.warmup_hint(), t("status.waiting_for_snapshot"));
    assert!(retried.cpu_percent.is_none() && retried.mem_used_percent.is_none());
    assert!(session.shell.telemetry_frame_state().is_collecting());
    let fixture = Session::demo();
    edit_snapshot(&mut session.shell, |snapshot| {
        *snapshot = fixture.shell.projection().snapshot.clone()
    });
    let ready = session.view_model();
    assert_eq!(ready.status, SessionStatus::Ready);
    assert!(ready.warmup_hint().is_empty());
    assert_eq!(ready.refresh_request(), RefreshRequest::Telemetry);
}
