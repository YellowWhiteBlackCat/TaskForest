//! test-intent: behavior
use taskmanager_application::{AppAction, AppPage};

use crate::bridge::{GlobalAction, PageKind, Session};

use super::{CPU_TOKEN, ColumnPickerAction, NAME_TOKEN};

#[test]
fn column_picker_admits_desired_state_only_from_its_applications_inspector() {
    let mut session = Session::demo();
    let hide_cpu = ColumnPickerAction::SetVisible {
        token: CPU_TOKEN,
        visible: false,
    };
    let hide_name = ColumnPickerAction::SetVisible {
        token: NAME_TOKEN,
        visible: false,
    };
    let visible = |s: &Session, token| s.columns().iter().any(|column| column.token == token);
    assert!(visible(&session, CPU_TOKEN));
    session.column_picker_action(hide_cpu);
    assert!(visible(&session, CPU_TOKEN));
    session.global_action(GlobalAction::Columns);
    assert!(session.view_model().column_toggles.is_some());
    session.column_picker_action(hide_name);
    session.column_picker_action(hide_cpu);
    session.column_picker_action(hide_cpu);
    assert!(visible(&session, NAME_TOKEN));
    assert!(!visible(&session, CPU_TOKEN));

    session.global_action(GlobalAction::Columns);
    assert!(session.view_model().column_toggles.is_none());
    session.act(AppAction::SelectPage(AppPage::Services));
    assert_eq!(session.view_model().page, PageKind::Services);
    assert!(!session.view_model().shortcut_allowed(GlobalAction::Columns));
    session.global_action(GlobalAction::Columns);
    assert!(session.view_model().column_toggles.is_none());
}
