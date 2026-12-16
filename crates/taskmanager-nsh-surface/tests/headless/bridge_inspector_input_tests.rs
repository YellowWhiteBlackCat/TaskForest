//! test-intent: behavior
//! Exercise the shared page/inspector authority without a host.

use taskmanager_application::{AppAction, AppPage, FocusDirection, SelectionDirection};

use super::{GlobalAction, PageKind, Session};
use crate::bridge::SavedViewsAction;

#[test]
fn inspector_blocks_direct_page_navigation_without_changing_remembered_page() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::System));
    let remembered = session.config_snapshot.last_page.clone();
    session.global_action(GlobalAction::Settings);
    session.global_action(GlobalAction::Page(AppPage::Services));
    session.handle_key("3", false, true, false, false);
    assert_eq!(session.view_model().page, PageKind::System);
    session.act(AppAction::SelectPage(AppPage::Services));
    let still_covered = session.view_model();
    assert_eq!(still_covered.page, PageKind::System);
    assert!(still_covered.settings.is_some());
    assert_eq!(session.config_snapshot.last_page, remembered);

    session.dismiss_panel();
    session.act(AppAction::SelectPage(AppPage::Services));
    assert_eq!(session.view_model().page, PageKind::Services);
    assert_ne!(session.config_snapshot.last_page, remembered);
}

#[test]
fn inspector_blocks_focus_search_on_the_inactive_base_page() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::System));
    session.open_settings();
    session.act(AppAction::FocusSearch);
    assert_eq!(session.view_model().page, PageKind::System);
    assert!(!session.shell.search_active());
    assert!(session.view_model().settings.is_some());

    session.dismiss_panel();
    session.act(AppAction::FocusSearch);
    assert_eq!(session.view_model().page, PageKind::Applications);
    assert!(session.shell.search_active());
}

#[test]
fn inspector_keeps_focus_movement_out_of_the_inactive_search_editor() {
    let mut session = Session::demo();
    session.open_settings();
    session.act(AppAction::MoveFocus(FocusDirection::Next));
    assert!(!session.shell.search_active());
    assert!(session.view_model().settings.is_some());

    session.dismiss_panel();
    session.act(AppAction::MoveFocus(FocusDirection::Next));
    assert!(session.shell.search_active());
}

#[test]
fn inspector_keeps_the_process_selection_in_the_inactive_page() {
    let mut session = Session::focused_flat_demo();
    let before = session.view_model().selected_pid.expect("selected process");
    session.open_settings();
    session.act(AppAction::MoveSelection(SelectionDirection::Next));
    assert_eq!(session.view_model().selected_pid, Some(before));
    assert!(session.view_model().settings.is_some());

    session.dismiss_panel();
    session.act(AppAction::MoveSelection(SelectionDirection::Next));
    assert_ne!(session.view_model().selected_pid, Some(before));
}

#[test]
fn covered_process_commands_cannot_arm_confirmation_or_open_hidden_properties() {
    let mut session = Session::focused_flat_demo();
    session.open_settings();

    session.request_end_task();
    assert!(session.shell.pending_end().is_none());
    assert!(session.view_model().overlay.is_none());
    session.request_process_tree_end();
    assert!(session.shell.pending_confirmation().is_none());
    session.act(AppAction::OpenProperties);
    assert!(session.view_model().properties.is_none());
    assert!(session.view_model().settings.is_some());

    session.dismiss_panel();
    session.request_end_task();
    assert!(session.shell.pending_end().is_some());
    session.dismiss_overlay();
    session.act(AppAction::OpenProperties);
    assert!(session.view_model().properties.is_some());
}

#[test]
fn late_page_text_cannot_change_a_query_or_release_the_service_inspector() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    session.set_search("demo-failed.service");
    session.finish_search();
    let before = session.view_model();
    assert_eq!(before.services.len(), 1);
    session.open_service_details();
    let opened = session
        .view_model()
        .service_details
        .expect("owned inspector");
    assert_eq!(
        session
            .shell
            .service_log
            .as_ref()
            .and_then(|log| log.service_id()),
        Some(opened.id()),
    );
    let lease = opened.lease;
    session.set_search("definitely-no-matching-demo-service-from-an-old-input");
    let still_covered = session.view_model();
    assert_eq!(still_covered.search_query, before.search_query);
    assert_eq!(still_covered.list_cursor, before.list_cursor);
    let current = still_covered.service_details.expect("inspector persists");
    assert_eq!(current.lease, lease);
    assert_eq!(
        session
            .shell
            .service_log
            .as_ref()
            .and_then(|log| log.service_id()),
        Some(current.id()),
    );
    assert!(!session.shell.search_active());

    session.dismiss_panel();
    assert!(session.shell.service_log.is_none());
    session.set_search("definitely-no-matching-demo-service-from-an-old-input");
    assert!(session.view_model().services.is_empty());
}

#[test]
fn opening_an_inspector_releases_old_search_focus_but_preserves_its_query() {
    let mut session = Session::demo();
    session.set_search("zed");
    assert!(session.shell.search_active());
    session.open_settings();
    assert!(session.view_model().settings.is_some());
    assert!(!session.shell.search_active());
    assert_eq!(session.view_model().search_query, "zed");
    session.dismiss_panel();
    assert_eq!(session.view_model().search_query, "zed");
}

#[test]
fn saved_view_apply_explicitly_returns_from_its_inspector_to_applications() {
    let mut session = Session::demo();
    session.set_search("zed");
    session.finish_search();
    session.act(AppAction::SelectPage(AppPage::Services));
    session.open_saved_views();
    let preset = session
        .view_model()
        .saved_views
        .expect("saved views are open")
        .rows
        .iter()
        .find(|view| view.built_in)
        .expect("built-in preset")
        .id;
    assert_eq!(session.view_model().page, PageKind::Services);

    session.saved_views_action(SavedViewsAction::Apply(preset));
    let result = session.view_model();
    assert_eq!(result.page, PageKind::Applications);
    assert!(!result.has_panel());
    assert_eq!(result.search_query, "zed");
    assert!(session.config_snapshot.process_hidden_columns_configured);
}
