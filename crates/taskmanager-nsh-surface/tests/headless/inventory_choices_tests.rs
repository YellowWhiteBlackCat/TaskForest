//! test-intent: behavior
//! Both host adapters obtain frozen choices without borrowing visible labels.

use taskmanager_application::{AppAction, AppPage};

use crate::bridge::{ServiceColumn, Session};

use super::{InventoryChoice, inventory_choices};

fn action(session: &Session, id: &str) -> InventoryChoice {
    inventory_choices(&session.view_model())
        .into_iter()
        .find(|candidate| candidate.id() == id)
        .expect("action in common inventory catalog")
}

#[test]
fn stale_service_choices_cannot_operate_or_inspect_after_order_changes() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    let start = action(&session, "svc.start");
    let details = action(&session, "dialog.service_details");
    assert!(start.can_invoke() && details.can_invoke());
    assert!(
        inventory_choices(&session.view_model())
            .iter()
            .any(|item| item.id() == "svc.reload_daemon")
    );
    session.sort_services(ServiceColumn::Name);
    start.invoke(&mut session);
    details.invoke(&mut session);
    let idle = session.view_model();
    assert!(idle.overlay.is_none() && idle.service_details.is_none());

    action(&session, "dialog.service_details").invoke(&mut session);
    let inspected = session.view_model();
    assert!(inspected.overlay.is_none() && inspected.service_details.is_some());
    assert!(inventory_choices(&inspected).is_empty());
}

#[test]
fn disabled_shared_user_buttons_are_viewable_but_never_invocable() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Users));
    session.select_list_row(0);
    let lock = action(&session, "users.lock");
    assert!(!lock.can_invoke());
    lock.invoke(&mut session);
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn service_action_slots_remain_visible_but_disabled_without_a_row() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    // Force the owner selection into its explicit Lost state. The shared
    // catalog still mirrors the old GPUI action bar's disabled slots.
    session.select_list_row(usize::MAX);
    let choices = inventory_choices(&session.view_model());
    assert_eq!(choices.len(), 7, "six lifecycle actions plus Details");
    assert!(choices.iter().any(|item| item.id() == "svc.start"));
    assert!(
        choices
            .iter()
            .any(|item| item.id() == "dialog.service_details")
    );
    assert!(choices.iter().all(|item| !item.can_invoke()));
}

#[test]
fn inventory_action_slots_remain_visible_when_the_list_is_empty() {
    let mut session = Session::demo();
    for (page, first, second) in [
        (
            AppPage::Startup,
            "nsh-startup-enable",
            "nsh-startup-disable",
        ),
        (AppPage::Users, "users.disconnect", "users.lock"),
    ] {
        session.act(AppAction::SelectPage(page));
        let mut model = session.view_model();
        model.inventory_empty = Some("empty".to_owned());
        model.inventory_controls.target = None;
        let choices = inventory_choices(&model);
        assert_eq!(choices.len(), 2);
        assert!(choices.iter().any(|item| item.id() == first));
        assert!(choices.iter().any(|item| item.id() == second));
        assert!(choices.iter().all(|item| !item.can_invoke()));
    }
}
