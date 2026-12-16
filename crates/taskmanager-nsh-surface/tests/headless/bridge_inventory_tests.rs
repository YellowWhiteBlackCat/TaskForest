//! test-intent: behavior
//! Reproduce hosts' page + frame + delayed hit sequence. The display
//! position never authorizes an action on the canonical neighbor.

use super::{PageKind, ServiceFilter, Session};
use taskforest_core::core::services::ServiceAction;
use taskforest_core::core::session::{SessionControlAction, SessionIncarnation};
use taskmanager_application::{AppAction, AppPage, PendingConfirmation};
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
use taskmanager_shell::{InfoSortCol, InfoTable, StartupStatusFilter};

fn services() -> Session {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    session
}

fn pending_service(session: &Session) -> &str {
    session
        .shell
        .pending_service_control()
        .expect("service confirmation")
        .service_id
        .as_str()
}

#[test]
fn filtered_service_control_details_and_stream_match_the_painted_row() {
    let mut session = services();
    let before = session.view_model();
    let filter = if before.services[0].title == "demo-failed.service" {
        ServiceFilter::Active
    } else {
        ServiceFilter::Failed
    };
    session.set_service_filter(filter);
    let filtered = session.view_model();
    let target = &filtered.services[0];
    assert_ne!(
        target.key, before.services[0].key,
        "exercise a shifted index"
    );
    assert!(!session.select_list_item(before.page, 0, &before.services[0]));
    assert_eq!(filtered.list_cursor, 0);
    assert!(session.select_list_item(filtered.page, 0, target));
    session.request_service_control(ServiceAction::Stop);
    assert_eq!(pending_service(&session), target.key);
    assert!(session.inventory_confirmation_current());
    session.set_service_filter(ServiceFilter::All);
    assert_eq!(session.view_model().service_filter, filtered.service_filter);
    assert_eq!(pending_service(&session), target.key);
    session.dismiss_overlay();

    session.open_service_details();
    let details = session
        .view_model()
        .service_details
        .expect("service panel")
        .text();
    assert!(details.contains(&target.title));
    assert_eq!(
        session
            .shell
            .service_log
            .as_ref()
            .and_then(|s| s.service_id())
            .expect("same stream")
            .as_str(),
        target.key
    );
    session.set_service_filter(ServiceFilter::All);
    assert!(!session.view_model().has_panel());
    assert!(session.shell.service_log.is_none());
    session.open_service_details();
    assert!(session.shell.service_log.is_some());
    session.dismiss_panel();
    session.set_search("demo-failed.service");
    assert!(session.shell.service_log.is_none());
    let result = session.view_model();
    assert_eq!(result.services.len(), 1);
    session.request_service_control(ServiceAction::Start);
    assert_eq!(pending_service(&session), result.services[0].key);
}

#[test]
fn service_selection_follows_identity_through_sort_and_refresh_not_row_geometry() {
    let mut session = services();
    let frame = session.view_model();
    let row = &frame.services[1];
    assert!(session.select_list_item(frame.page, 1, row));
    session
        .shell
        .set_info_sort(InfoTable::Services, InfoSortCol::Name);
    let sorted = session.view_model();
    assert_eq!(sorted.services[sorted.list_cursor].key, row.key);
    assert!(!session.select_list_item(frame.page, 1, row));
    let keep = session
        .selected_service()
        .expect("identity retained")
        .clone();
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(vec![keep.clone()])),
    );
    session.drain();
    assert_eq!(session.list_cursor(), 0);
    session.request_service_control(ServiceAction::Restart);
    assert_eq!(pending_service(&session), row.key);
    session.dismiss_overlay();
    let current = session.view_model();
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(vec![keep])),
    );
    let refreshed = session.view_model();
    assert_eq!(current.services[0].key, refreshed.services[0].key);
    assert!(
        !session.select_list_item(current.page, 0, &current.services[0]),
        "even a same-key hit is stale"
    );
    assert!(session.select_list_item(refreshed.page, 0, &refreshed.services[0]));
    session.act(AppAction::SelectPage(AppPage::Startup));
    assert!(!session.select_list_item(PageKind::Services, 0, &refreshed.services[0]));
    session.request_service_control(ServiceAction::Stop);
    session.open_service_details();
    assert!(!session.view_model().has_panel());
    assert!(session.shell.pending_confirmation().is_none());
}

#[test]
fn missing_or_duplicated_service_does_not_retarget_a_log_or_confirmation() {
    let mut session = services();
    let services = session
        .shell
        .projection()
        .services
        .clone()
        .expect("demo services");
    let first = session.selected_service().expect("first service").clone();
    session.open_service_details();
    session.request_service_control(ServiceAction::Stop);
    assert_eq!(pending_service(&session), first.id.as_str());
    let others = services
        .iter()
        .filter(|service| service.id != first.id)
        .cloned()
        .collect();
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(others)),
    );
    assert!(!session.inventory_confirmation_current());
    assert!(session.service_log_copy_text(0).is_none());
    session.drain();
    assert!(session.shell.service_log.is_none());
    assert_eq!(session.view_model().list_cursor, usize::MAX);
    session.handle_key("y", false, false, false, false);
    assert!(session.shell.pending_confirmation().is_none());
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(services)),
    );
    session.drain();
    assert_eq!(
        session.list_cursor(),
        usize::MAX,
        "returning IDs do not revive a lost selection"
    );
    session.request_service_control(ServiceAction::Stop);
    assert!(session.shell.pending_confirmation().is_none());
    session.handle_key("ArrowDown", false, false, false, false);
    assert_eq!(session.list_cursor(), 0);
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(vec![first.clone(), first])),
    );
    let duplicate = session.view_model();
    assert_eq!(duplicate.list_cursor, usize::MAX);
    assert!(!session.select_list_item(duplicate.page, 0, &duplicate.services[0]));
    session.request_service_control(ServiceAction::Stop);
    assert!(session.shell.pending_confirmation().is_none());
}

#[test]
fn startup_query_and_confirmation_bind_the_exact_current_entry() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Startup));
    let initial = session.view_model();
    let target = &initial.startup[1];
    session.set_search(&target.title);
    let narrowed = session.view_model();
    assert_eq!(narrowed.startup.len(), 1);
    assert_eq!(narrowed.list_cursor, 0);
    assert_eq!(narrowed.startup[0].key, target.key);
    assert!(!session.select_list_item(initial.page, 0, &initial.startup[0]));
    session.request_startup_toggle();
    let Some(PendingConfirmation::StartupControl(request)) = session.shell.pending_confirmation()
    else {
        panic!("expected gated startup toggle");
    };
    assert_eq!(request.entry.name, target.title);
    assert_ne!(request.enabled, target.enabled);
    assert!(session.inventory_confirmation_current());
    let mut changed = request.entry.clone();
    changed.exec.push_str(" --changed");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupEntries(Some(vec![changed])),
    );
    assert!(
        !session.inventory_confirmation_current(),
        "same ID with changed command must fail closed"
    );
    session.confirm_overlay();
    assert!(session.shell.pending_confirmation().is_none());
    assert!(!session.select_list_item(narrowed.page, 0, &narrowed.startup[0]));
    session.set_startup_filter(StartupStatusFilter::Disabled);
    assert!(session.view_model().startup.is_empty());
    session.request_startup_toggle();
    assert!(session.shell.pending_confirmation().is_none());
    session.set_startup_filter(StartupStatusFilter::All);
    session.request_startup_toggle();
    assert!(session.inventory_confirmation_current());
    assert!(session.shell.pending_confirmation().is_some());
}

#[test]
fn same_user_and_id_but_new_login_requires_an_explicit_new_selection() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Users));
    let legacy = session.view_model();
    assert!(session.select_list_item(legacy.page, 0, &legacy.sessions[0]));
    session.request_session_control(SessionControlAction::Lock);
    assert!(session.shell.pending_confirmation().is_none());
    let mut user = session
        .shell
        .sorted_session_at(0)
        .expect("demo session")
        .clone();
    let incarnation = |created_monotonic_usec| {
        Some(SessionIncarnation::LinuxLogind {
            boot_id: "boot-1".to_owned(),
            created_monotonic_usec,
        })
    };
    user.incarnation = incarnation(123);
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Sessions(Some(vec![user.clone()])),
    );
    let original = session.view_model();
    assert!(session.select_list_item(original.page, 0, &original.sessions[0]));
    session.request_session_control(SessionControlAction::Disconnect);
    assert!(session.shell.pending_confirmation().is_some());
    assert!(session.inventory_confirmation_current());
    user.incarnation = incarnation(456);
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Sessions(Some(vec![user])),
    );
    assert!(!session.inventory_confirmation_current());
    session.confirm_overlay();
    let replacement = session.view_model();
    assert_eq!(
        replacement.sessions[0].key, original.sessions[0].key,
        "same presentation"
    );
    assert_eq!(replacement.list_cursor, usize::MAX);
    assert!(!session.select_list_item(original.page, 0, &original.sessions[0]));
    session.request_session_control(SessionControlAction::Lock);
    assert!(session.shell.pending_confirmation().is_none());
    assert!(session.select_list_item(replacement.page, 0, &replacement.sessions[0]));
    session.request_session_control(SessionControlAction::Lock);
    assert!(session.shell.pending_confirmation().is_some());
}

#[test]
fn sixtieth_and_sixty_first_services_are_distinct_targets_across_a_filtered_page() {
    use super::MAX_ROWS;
    use crate::snapshot::frame_rows;
    use taskforest_core::core::services::{ServiceItem, ServiceStatus};
    let mut session = services();
    let mut rows: Vec<_> = (0..=MAX_ROWS + 1)
        .map(|i| {
            let id = format!("job-{i}");
            let status = if i == 0 {
                ServiceStatus::Failed
            } else {
                ServiceStatus::Active
            };
            ServiceItem::from_inventory(id.clone(), id, status, "", "", "", "")
        })
        .collect();
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(rows.clone())),
    );
    session.set_service_filter(ServiceFilter::Active);
    let first = session.view_model();
    assert_eq!(first.services.len(), MAX_ROWS);
    assert_eq!(first.list_page.total, MAX_ROWS + 1);
    assert_eq!(first.list_page.end(), MAX_ROWS);
    assert!(first.list_page.has_next());
    assert!(session.select_list_item(first.page, MAX_ROWS - 1, &first.services[MAX_ROWS - 1]));
    session.request_service_control(ServiceAction::Stop);
    assert_eq!(pending_service(&session), "job-60");
    session.dismiss_overlay();
    session.handle_key("ArrowDown", false, false, false, false);
    let last = session.view_model();
    assert_eq!(last.list_page.start, MAX_ROWS);
    assert_eq!(last.list_cursor, 0);
    assert!(last.list_page.has_previous());
    assert!(!last.list_page.has_next());
    assert_eq!(last.services.len(), 1);
    assert_eq!(last.services[0].key, "job-61");
    let viewport = frame_rows(&last, 40, 10);
    assert!(viewport.iter().any(|line| line.text.contains("61–61/61")));
    assert!(viewport.iter().any(|line| line.target == Some(0)
        && line.text.starts_with('▸')
        && line.text.contains("job-61")));
    assert!(
        !session.select_list_item(first.page, 0, &first.services[0]),
        "stale click from previous page"
    );
    assert!(session.select_list_item(last.page, 0, &last.services[0]));
    session.open_service_details();
    assert!(
        session
            .view_model()
            .service_details
            .expect("details")
            .text()
            .contains("job-61")
    );
    rows.reverse();
    seed_projection_fact(&mut session.shell, ProjectionSeedFact::Services(Some(rows)));
    session.drain();
    let reordered = session.view_model();
    assert_eq!(reordered.list_page.start, 0);
    assert_eq!(reordered.services[reordered.list_cursor].key, "job-61");
    assert!(
        reordered
            .service_details
            .expect("same panel")
            .text()
            .contains("job-61")
    );
    session.close_service_details();
    session.request_service_control(ServiceAction::Restart);
    assert_eq!(pending_service(&session), "job-61");
    session.dismiss_overlay();
    session.navigate_inventory("PageDown", MAX_ROWS);
    assert_eq!(session.view_model().services[0].key, "job-1");
    session.navigate_inventory("PageUp", 5);
    let back = session.view_model();
    assert_eq!(back.list_cursor, MAX_ROWS - 5);
    assert_eq!(back.list_page.start, 0);
    session.navigate_inventory("End", 1);
    session.set_search("job-61");
    let narrowed = session.view_model();
    assert_eq!(narrowed.list_page.start, 0);
    assert_eq!(narrowed.list_page.total, 1);
    assert_eq!(narrowed.services[0].key, "job-61");
}

#[test]
fn startup_toggle_and_session_lock_use_the_global_target_of_a_local_first_row() {
    use super::MAX_ROWS;
    use taskforest_core::core::target::SessionId;
    let mut session = Session::demo();
    let seed = session
        .shell
        .sorted_startup_entry_at(0)
        .expect("demo startup")
        .clone();
    let startup = (0..=MAX_ROWS)
        .map(|index| {
            let mut row = seed.clone();
            row.id = format!("entry-{index}").into();
            row.locator = format!("location-{index}").into();
            row.name = format!("Startup {index}");
            row
        })
        .collect();
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupEntries(Some(startup)),
    );
    session.act(AppAction::SelectPage(AppPage::Startup));
    session.navigate_inventory("End", 8);
    let startup = session.view_model();
    assert_eq!(startup.list_page.start, MAX_ROWS);
    assert_eq!(startup.startup[0].title, "Startup 60");
    assert!(session.select_list_item(startup.page, 0, &startup.startup[0]));
    session.request_startup_toggle();
    let Some(PendingConfirmation::StartupControl(request)) = session.shell.pending_confirmation()
    else {
        panic!("expected gated startup toggle");
    };
    assert_eq!(request.entry.id.as_str(), "entry-60");
    assert_eq!(request.entry.locator.as_str(), "location-60");
    session.dismiss_overlay();

    let seed = session
        .shell
        .sorted_session_at(0)
        .expect("demo session")
        .clone();
    let users = (0..=MAX_ROWS)
        .map(|index| {
            let mut row = seed.clone();
            row.id = SessionId::new(format!("login-{index}"));
            row.incarnation = Some(SessionIncarnation::LinuxLogind {
                boot_id: "boot-1".to_owned(),
                created_monotonic_usec: 90 + index as u64,
            });
            row
        })
        .collect();
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Sessions(Some(users)),
    );
    session.act(AppAction::SelectPage(AppPage::Users));
    session.navigate_inventory("PageDown", MAX_ROWS);
    let second = session.view_model();
    assert_eq!(second.list_cursor, 0);
    assert_eq!(second.list_page.start, MAX_ROWS);
    assert_eq!(second.sessions.len(), 1);
    assert!(second.session_status_line.contains("login-60"));
    session.request_session_control(SessionControlAction::Lock);
    let Some(PendingConfirmation::SessionControl(intent)) = session.shell.pending_confirmation()
    else {
        panic!("expected session confirmation");
    };
    assert_eq!(intent.session.id.as_str(), "login-60");
    session.dismiss_overlay();
    session.navigate_inventory("ArrowUp", 1);
    let previous = session.view_model();
    assert_eq!(previous.list_page.start, 0);
    assert_eq!(previous.list_cursor, MAX_ROWS - 1);
    assert!(previous.session_status_line.contains("login-59"));
}
