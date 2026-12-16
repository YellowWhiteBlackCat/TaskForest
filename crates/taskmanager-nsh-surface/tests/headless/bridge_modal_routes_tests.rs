//! test-intent: behavior
//! Pure NSH ingress parity. No collector, command or platform port is used.

use taskmanager_application::{AppAction, AppPage, PendingConfirmation, SelectionDirection};
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

use super::{GlobalAction, PageKind, Session};

fn armed_process() -> Session {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Applications));
    session.set_search("zed");
    session.finish_search();
    session.focus_demo_leaf(4201);
    session.request_end_task();
    assert!(session.shell.pending_end().is_some());
    session
}

#[test]
fn shell_review_rejects_navigation_equally_at_global_key_and_application_ingress() {
    let mut session = armed_process();
    let rendered = session.shell.pending_end().expect("frozen owner").clone();
    let last_page = session.config_snapshot.last_page.clone();
    session.global_action(GlobalAction::Page(AppPage::Services));
    assert_eq!(session.shell.pending_end(), Some(&rendered));
    session.handle_key("3", false, true, false, false);
    assert_eq!(session.shell.pending_end(), Some(&rendered));
    session.act(AppAction::SelectPage(AppPage::Services));
    assert_eq!(session.view_model().page, PageKind::Applications);
    assert_eq!(session.config_snapshot.last_page, last_page);
    assert_eq!(session.shell.pending_end(), Some(&rendered));
    assert_eq!(session.view_model().search_query, "zed");

    session.act(AppAction::DismissOverlay);
    assert!(session.view_model().overlay.is_none());
    session.act(AppAction::SelectPage(AppPage::Services));
    assert_eq!(session.view_model().page, PageKind::Services);
    assert_ne!(session.config_snapshot.last_page, last_page);
}

#[test]
fn shell_review_keeps_focus_query_and_pause_state_untouched() {
    let mut session = armed_process();
    let rendered = session.shell.pending_end().expect("frozen owner").clone();
    let selected = session.view_model().selected_pid;
    let paused = session.shell.paused();
    session.act(AppAction::FocusSearch);
    session.act(AppAction::MoveSelection(SelectionDirection::Next));
    session.act(AppAction::TogglePause);
    assert!(!session.shell.search_active());
    assert_eq!(session.view_model().selected_pid, selected);
    assert_eq!(session.shell.paused(), paused);
    assert_eq!(session.shell.pending_end(), Some(&rendered));

    session.act(AppAction::DismissOverlay);
    session.act(AppAction::FocusSearch);
    assert!(session.shell.search_active());
    assert_eq!(session.view_model().search_query, "zed");
}

#[test]
fn shell_review_keeps_modifiers_and_explicit_yes_no_cancel() {
    let mut session = armed_process();
    let rendered = session.shell.pending_end().expect("frozen owner").clone();
    for (key, ctrl, alt, shift, platform) in [
        ("Escape", true, false, false, false),
        ("Escape", false, true, false, false),
        ("Escape", false, false, true, false),
        ("Escape", false, false, false, true),
        ("Enter", false, false, false, false),
        ("y", true, false, false, false),
    ] {
        session.handle_key(key, ctrl, alt, shift, platform);
        assert_eq!(session.shell.pending_end(), Some(&rendered), "{key}");
    }
    session.handle_key("Escape", false, false, false, false);
    assert!(session.view_model().overlay.is_none());
    session.request_end_task();
    assert!(session.view_model().overlay.is_some());
    session.handle_key("N", false, false, true, false);
    assert!(
        session.view_model().overlay.is_none(),
        "the legacy explicit No remains valid"
    );
    session.request_end_task();
    assert!(session.view_model().overlay.is_some());
    session.handle_key("Y", false, false, true, false);
    assert!(
        session.view_model().overlay.is_none(),
        "the owner still accepts the explicit shifted Yes path"
    );
}

#[test]
fn wrong_confirmation_kind_cannot_reject_an_updated_startup_review() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Startup));
    let initial = session.view_model();
    assert!(session.select_list_item(initial.page, 1, &initial.startup[1]));
    session.request_startup_toggle();
    let Some(PendingConfirmation::StartupControl(owner)) = session.shell.pending_confirmation()
    else {
        panic!("frozen startup review");
    };
    let frozen = owner.clone();
    let mut changed = owner.entry.clone();
    changed.exec.push_str(" --fixture-replaced");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupEntries(Some(vec![changed])),
    );
    assert!(
        !session.inventory_confirmation_current(),
        "owner update reached the frozen gate"
    );

    session.act(AppAction::ConfirmServiceControl);
    assert_eq!(session.shell.pending_startup(), Some(&frozen));
    session.act(AppAction::ConfirmEndTask);
    assert_eq!(session.shell.pending_startup(), Some(&frozen));

    session.confirm_overlay();
    assert!(
        session.shell.pending_confirmation().is_none(),
        "the matching review revalidates and declines the obsolete row"
    );
}
