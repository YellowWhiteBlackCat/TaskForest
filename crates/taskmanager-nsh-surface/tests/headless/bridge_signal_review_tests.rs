//! test-intent: behavior
//! Inspect the real typed intent rather than letting a fixture signal a process.

use taskforest_core::core::process::ProcessSignal;
use taskmanager_application::i18n::t;
use taskmanager_application::{AppAction, AppPage, PlatformEffect};
use taskmanager_shell::fixture::edit_processes;

use super::Session;

#[test]
fn a_demo_signal_is_armed_without_dispatch_and_consumed_exactly_once() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    let pid = session.view_model().selected_pid.expect("selected process");
    session.request_process_signal(ProcessSignal::Hangup);
    let review = session.view_model().overlay.expect("shared confirmation");
    assert!(review.body.contains(&pid.to_string()));
    assert!(review.body.contains(t("proc.send_sighup")));
    assert_eq!(review.confirm_label, t("proc.send_sighup"));
    assert!(matches!(
        session.confirm_signal_effect(),
        Some(PlatformEffect::ProcessSignal { target, signal: ProcessSignal::Hangup }) if target.pid == pid
    ));
    assert!(session.confirm_signal_effect().is_none());
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn cancellation_lost_identity_and_multi_selection_never_make_a_signal_effect() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.request_process_signal(ProcessSignal::Interrupt);
    session.act(AppAction::SelectPage(AppPage::Services));
    assert_eq!(session.view_model().selected_pid, Some(4201));
    assert!(session.view_model().overlay.is_some());
    session.dismiss_overlay();
    assert!(session.confirm_signal_effect().is_none());

    session.extend_process_selection_by(1);
    session.request_process_signal(ProcessSignal::User1);
    assert!(session.view_model().overlay.is_none());
    session.focus_demo_leaf(4201);
    session.request_process_signal(ProcessSignal::User2);
    assert!(session.view_model().overlay.is_some());
    edit_processes(&mut session.shell, |processes| {
        if let Some(rows) = processes {
            rows.retain(|row| row.pid != 4201);
        }
    });
    assert!(session.confirm_signal_effect().is_none());
    assert_eq!(
        session.view_model().proc_action_feedback.as_deref(),
        Some(t("feedback.target_changed"))
    );
}

#[test]
fn a_signal_outside_the_reviewed_action_catalog_cannot_create_an_intent() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.request_process_signal(ProcessSignal::Kill);
    assert!(session.view_model().overlay.is_none());
    assert!(session.confirm_signal_effect().is_none());
}
