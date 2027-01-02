//! test-intent: behavior
use taskmanager_application::i18n::t;
use taskmanager_application::{AppAction, AppPage};
use taskmanager_shell::fixture::demo_app;

use super::{EventCenterIntent, EventFilter, Session};
use crate::bridge::event_fixture::seed_event_history;
use crate::bridge::{PageKind, ViewModel};

fn events(model: &ViewModel) -> &super::EventCenterDocument {
    model.event_center.as_deref().expect("opened Events")
}

#[test]
fn event_center_filters_the_owner_rows_and_marks_without_mutating_recorded_history() {
    let mut session = Session::demo();
    assert_eq!(session.view_model().alert_events_unread, 2);
    session.open_alert_events();
    let initial = session.view_model();
    let doc = events(&initial);
    let batch = doc.batch.expect("nonempty corpus");
    assert_eq!(doc.unread, 2);
    assert_eq!(doc.alerts.len(), 2);
    assert_eq!(doc.alerts[0].stamp, "3595000 ms");
    assert!(doc.alerts[0].heading.starts_with(t("events.cleared")));
    assert!(doc.alerts[1].heading.starts_with(t("events.activated")));
    assert!(doc.alerts.iter().all(|row| row.unread));
    session.event_center_action(EventCenterIntent::Filter(EventFilter::Active));
    let filtered = session.view_model();
    assert_eq!(events(&filtered).alerts.len(), 1);
    assert_eq!(events(&filtered).unread, 2);
    session.event_center_action(EventCenterIntent::MarkRead(batch));
    let read = session.view_model();
    assert_eq!(read.alert_events_unread, 0);
    assert!(!events(&read).alerts[0].unread);
    assert_eq!(
        session
            .shell
            .projection()
            .alert_center
            .event_history()
            .len(),
        2
    );
    session.close_alert_events();
    assert!(!session.view_model().has_panel());
    session.event_center_action(EventCenterIntent::AskClear(batch));
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn event_center_clear_rechecks_the_rendered_batch_and_the_specific_review() {
    let mut session = Session::demo();
    session.open_alert_events();
    let batch = events(&session.view_model()).batch.expect("fixture corpus");
    session.event_center_action(EventCenterIntent::AskClear(batch));
    let review = events(&session.view_model()).review.expect("clear armed");
    assert!(session.view_model().overlay.is_some());
    session.act(AppAction::SelectPage(AppPage::Services));
    session.open_settings();
    session.dismiss_panel();
    assert_eq!(session.view_model().page, PageKind::Applications);
    assert!(session.view_model().settings.is_none());
    assert!(session.view_model().overlay.is_some());
    session.confirm_overlay(); // generic/late callbacks from other confirmations cannot clear
    assert!(session.view_model().overlay.is_some());
    session.dismiss_overlay();
    session.event_center_action(EventCenterIntent::AskClear(batch));
    let reopened = events(&session.view_model()).review.expect("second review");
    assert_ne!(reopened, review);
    session.event_center_action(EventCenterIntent::ConfirmClear(review));
    assert!(session.view_model().overlay.is_some());

    seed_event_history(&mut session.shell); // same count and text, different owner identities
    session.event_center_action(EventCenterIntent::ConfirmClear(reopened));
    let preserved = session.view_model();
    assert!(preserved.overlay.is_none());
    assert!(events(&preserved).changed);
    assert_eq!(events(&preserved).unread, 2);
    let fresh = events(&preserved).batch.expect("history still retained");
    assert_ne!(fresh, batch);

    session.event_center_action(EventCenterIntent::AskClear(fresh));
    let final_review = events(&session.view_model()).review.expect("fresh review");
    session.event_center_action(EventCenterIntent::ConfirmClear(final_review));
    assert!(events(&session.view_model()).alerts.is_empty());
    assert_eq!(session.view_model().alert_events_unread, 0);
}

#[test]
fn event_center_unseeded_session_preserves_the_honest_empty_state() {
    let mut session = Session::with_defaults(demo_app(), None, true, None);
    session.open_alert_events();
    let model = session.view_model();
    let doc = events(&model);
    assert!(doc.alerts.is_empty() && doc.trace.is_empty());
    assert_eq!(doc.filter, EventFilter::All);
    assert!(doc.review.is_none() && doc.batch.is_none());
    assert_eq!(model.alert_events_unread, 0);
    session.event_center_action(EventCenterIntent::Filter(EventFilter::Cleared));
    let filtered = session.view_model();
    assert_eq!(events(&filtered).filter, EventFilter::Cleared);
    assert!(events(&filtered).alerts.is_empty());
    session.close_alert_events();
    assert!(session.view_model().event_center.is_none());
}

#[test]
fn event_center_read_and_clear_do_not_change_active_alerts_or_acknowledge_unseen_events() {
    use taskmanager_shell::fixture::alerts::seed_shell_active_alert;

    let mut session = Session::demo();
    session.open_alert_events();
    let rendered = events(&session.view_model()).batch.expect("fixture corpus");
    assert!(
        seed_shell_active_alert(&mut session.shell),
        "in-memory fixture crossing"
    );
    assert_eq!(
        session.view_model().alert_events_unread,
        3,
        "the normal evaluator appends a newly observed event after the render"
    );
    session.event_center_action(EventCenterIntent::MarkRead(rendered));
    assert_eq!(session.view_model().alert_events_unread, 1);
    session.event_center_action(EventCenterIntent::AskClear(rendered));
    assert!(session.view_model().overlay.is_none());
    let ready = session.view_model();
    assert!(events(&ready).changed);
    let fresh = events(&ready).batch.expect("current corpus");
    session.event_center_action(EventCenterIntent::AskClear(fresh));
    let reviewed = events(&session.view_model()).review.expect("review");
    session.event_center_action(EventCenterIntent::ConfirmClear(reviewed));
    assert!(events(&session.view_model()).alerts.is_empty());
    assert_eq!(
        session
            .shell
            .projection()
            .alert_center
            .active_alerts()
            .len(),
        1
    );
}

#[test]
fn capture_scene_overrides_select_the_real_empty_and_event_center_states() {
    let mut empty = Session::demo();
    empty.act(AppAction::SelectPage(AppPage::Applications));
    empty.apply_capture_scene("apps-empty");
    let model = empty.view_model();
    assert_eq!(model.page, PageKind::Applications);
    assert!(model.rows.is_empty());
    assert!(model.search_query.is_empty());
    assert!(model.proc_status_filter == "all");

    let mut events_session = Session::demo();
    events_session.act(AppAction::SelectPage(AppPage::Performance));
    events_session.apply_capture_scene("health-review-events");
    let model = events_session.view_model();
    let doc = events(&model);
    assert_eq!(doc.alerts.len(), 2);
    assert_eq!(doc.unread, 2);
    assert!(model.overlay.is_none());
    assert!(model.event_center.is_some());
}
