//! Root page text projections: users summary rows and empty-state copy.

use super::*;
use taskmanager_application::i18n::t;
use taskmanager_application::{AppAction, AppPage};
use taskmanager_nsh_surface::bridge::Session;

#[test]
fn users_summary_keeps_gpui_count_for_rows_and_empty_state() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Users));
    let model = session.view_model();
    assert_eq!(
        page_body(&model),
        format!("{} {}", model.list_page.total, t("users.sessions"))
    );

    let mut empty = model.clone();
    empty.sessions.clear();
    empty.list_page.total = 0;
    empty.list_cursor = usize::MAX;
    empty.inventory_empty = Some(t("users.no_sessions").to_owned());
    empty.sessions_source_notice = None;
    let body = page_body(&empty);
    assert!(body.starts_with(&format!("0 {}", t("users.sessions"))));
    assert!(body.contains(t("users.no_sessions")));

    empty.sessions_source_notice = Some("session provider unavailable".to_owned());
    assert_eq!(page_body(&empty), format!("0 {}", t("users.sessions")));
}
