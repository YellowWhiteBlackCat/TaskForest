// test-intent: behavior
//! Real owner projection through the bridge consumed by both NSH hosts.

use super::{MAX_ROWS, ProcRow, ProcessPick, ProcessView, Session};
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::metrics::ScalarObservation;
use taskforest_core::core::process::{
    ProcessApplicationIdentity, ProcessItem, ProcessMetadataObservation, ProcessScalarObservations,
};
use taskmanager_application::PendingConfirmation;
use taskmanager_application::i18n::t;
use taskmanager_shell::fixture::edit_processes;
use taskmanager_shell::fixture::process_tree::container_group_processes;
use taskmanager_shell::{ProcessStatusFilter, SortCol};

fn fact(pid: u32, parent: Option<u32>, name: &str) -> ProcessItem {
    let mut process = ProcessItem::new(pid, name);
    process.parent_pid = parent;
    process.status = "Running".to_owned();
    process.apply_scalar_observations(ProcessScalarObservations {
        start_token: ScalarObservation::available(u64::from(pid) + 1000, 1),
        cpu_percentage: ScalarObservation::available(pid as f32 / 10.0, 1),
        memory_bytes: ScalarObservation::available(u64::from(pid) * 1024, 1),
        ..Default::default()
    });
    process
}

fn apps() -> Session {
    let app =
        ProcessApplicationIdentity::new("com.example.fixture", "Fixture App", None).expect("app");
    let mut root = fact(30, None, "root");
    let mut branch = fact(31, Some(30), "branch");
    let mut leaf = fact(32, Some(31), "leaf");
    for item in [&mut root, &mut branch, &mut leaf] {
        item.apply_application_identity(ProcessMetadataObservation::available(app.clone(), 1));
    }
    let mut limited = *leaf.scalar_observations();
    limited.cpu_percentage = ScalarObservation::unavailable(FailureKind::PermissionDenied);
    leaf.apply_scalar_observations(limited);
    let mut session = Session::demo();
    edit_processes(&mut session.shell, |rows| {
        *rows = Some(vec![root, branch, leaf])
    });
    session.set_process_view(ProcessView::Tree);
    session
}

fn by_pid(session: &Session, pid: u32) -> ProcRow {
    session
        .view_model()
        .rows
        .into_iter()
        .find(|row| row.pid == pid)
        .expect("process visible")
}

fn group(session: &Session, name: &str) -> ProcRow {
    session
        .view_model()
        .rows
        .into_iter()
        .find(|row| row.name == name && row.anchor.is_none())
        .expect("group visible")
}

fn expand_app(session: &mut Session) {
    let app = group(session, "Fixture App");
    assert!(session.toggle_process_branch(&app));
}

#[test]
fn category_application_and_process_branches_are_operable_without_a_fake_pid() {
    let mut session = apps();
    let collapsed = session.view_model();
    assert_eq!(collapsed.rows.len(), 2);
    assert_eq!(collapsed.rows[0].name, t("proc.category_apps"));
    assert_eq!(
        collapsed.rows[1].tree.as_ref().expect("tree").expanded,
        Some(false)
    );
    assert!(
        collapsed
            .rows
            .iter()
            .all(|row| row.anchor.is_none() && row.target().is_some())
    );
    assert!(
        collapsed.rows[1]
            .cells
            .iter()
            .any(|(key, v)| *key == "CPU" && v.contains("2/3"))
    );
    session.handle_key("Delete", false, false, false, false);
    assert!(session.view_model().overlay.is_none());
    session.navigate_process_tree("ArrowDown", 0);
    session.navigate_process_branch(true);
    assert!(session.view_model().rows.iter().any(|row| row.pid == 32));
    session.navigate_process_branch(true);
    assert_eq!(session.view_model().selected_pid, Some(30));
    let leaf = by_pid(&session, 32);
    assert!(session.select_process_row(&leaf));
    session.activate_focused_process();
    assert_eq!(
        session
            .view_model()
            .properties
            .expect("leaf properties")
            .title,
        "leaf"
    );
    session.close_properties();
    session.navigate_process_branch(false);
    assert_eq!(
        session.view_model().selected_pid,
        Some(31),
        "Left resolves the owner parent"
    );
    session.navigate_process_branch(false);
    assert!(session.view_model().rows.iter().all(|row| row.pid != 32));
    assert_eq!(session.view_model().selected_pid, Some(31));
    session.navigate_process_branch(false);
    assert_eq!(
        session.view_model().selected_pid,
        Some(30),
        "collapsed child returns to its own parent"
    );
}

#[test]
fn collapse_and_pid_reuse_cannot_turn_an_old_child_click_into_an_operation() {
    let mut session = apps();
    expand_app(&mut session);
    let root = by_pid(&session, 30);
    let leaf = by_pid(&session, 32);
    assert!(session.select_process_row(&leaf));
    assert!(session.toggle_process_branch(&root));
    assert!(!session.select_process_row(&leaf));
    assert!(session.view_model().selected_pid.is_none());
    session.request_end_task();
    assert!(session.view_model().overlay.is_none());
    let collapsed = by_pid(&session, 30);
    assert!(session.toggle_process_branch(&collapsed));
    let fresh_leaf = by_pid(&session, 32);
    assert!(session.select_process_row(&fresh_leaf));
    edit_processes(&mut session.shell, |rows| {
        let leaf = rows
            .as_mut()
            .expect("fixture")
            .iter_mut()
            .find(|item| item.pid == 32)
            .expect("leaf");
        let mut facts = *leaf.scalar_observations();
        facts.start_token = ScalarObservation::available(2000, 2);
        leaf.apply_scalar_observations(facts);
    });
    session.reconcile_process_selection();
    assert!(!session.select_process_row(&fresh_leaf));
    assert!(session.view_model().process_menu.is_none());
    assert!(session.view_model().properties.is_none());
    session.request_end_task();
    assert!(session.view_model().overlay.is_none());
    let root = by_pid(&session, 30);
    assert!(session.select_process_row(&root));
    session.request_process_tree_end();
    let Some(PendingConfirmation::ProcessBatch(intent)) = session.shell.pending_confirmation()
    else {
        panic!("the explicit tree action still uses the owner review");
    };
    assert_eq!(intent.targets.len(), 3);
    assert!(!session.live_enabled());
}

#[test]
fn sorting_and_filtering_revalidate_geometry_and_never_restore_hidden_marks() {
    let mut session = apps();
    expand_app(&mut session);
    let before = by_pid(&session, 32);
    let parent = by_pid(&session, 31);
    assert!(session.select_process_row(&parent));
    assert!(session.pick_process_row(&before, ProcessPick::Extend));
    assert_eq!(session.view_model().process_page.selected_count, 2);
    session.sort_by_column(SortCol::Name);
    assert!(
        !session.select_process_row(&before),
        "changed order even without a new sample"
    );
    assert_eq!(session.view_model().process_page.selected_count, 0);
    let now = by_pid(&session, 32);
    assert!(session.select_process_row(&now));
    session.navigate_process_branch(false);
    assert_eq!(session.view_model().selected_pid, Some(31));
    session.set_search("name:leaf");
    session.finish_search();
    assert!(
        !session.select_process_row(&now),
        "query changed the branch geometry"
    );
    assert!(session.view_model().rows.iter().all(|row| row.pid != 31));
    assert!(session.view_model().selected_pid.is_none());
    session.set_process_status_filter(ProcessStatusFilter::Sleeping);
    assert!(session.view_model().rows.is_empty());
    session.request_end_task();
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn container_alias_and_category_child_never_share_a_widget_hit() {
    let mut session = Session::demo();
    edit_processes(&mut session.shell, |rows| {
        *rows = Some(container_group_processes())
    });
    session.set_process_view(ProcessView::Tree);
    let docker = group(&session, "taskforest-web");
    assert!(session.toggle_process_branch(&docker));
    let vm = session.view_model();
    let copies: Vec<_> = vm
        .rows
        .iter()
        .filter(|row| row.name == "capture-web")
        .cloned()
        .collect();
    assert_eq!(
        copies.len(),
        2,
        "owner retains the container alias and its category row"
    );
    assert_eq!(copies[0].anchor, copies[1].anchor);
    assert_ne!(copies[0].target(), copies[1].target());
    assert!(
        copies[0].mount_key() != copies[1].mount_key(),
        "mount identities differ"
    );
    assert!(session.select_process_row(&copies[0]));
    session.navigate_process_branch(false);
    let now = session.view_model();
    assert!(
        now.rows
            .iter()
            .all(|row| row.focused == (row.name == "taskforest-web"))
    );
    assert!(now.selected_pid.is_none());
    session.navigate_process_branch(false);
    assert!(
        !session.select_process_row(&copies[1]),
        "collapsing an alias advances the geometry lease"
    );
}

#[test]
fn an_expanded_projection_keeps_a_bounded_paint_and_typed_last_target() {
    let mut session = Session::demo();
    edit_processes(&mut session.shell, |rows| {
        *rows = Some(
            (1..=180)
                .map(|pid| fact(pid, None, &format!("worker-{pid}")))
                .collect(),
        );
    });
    session.sort_by_column(SortCol::Pid);
    session.set_process_view(ProcessView::Tree);
    let first = session.view_model();
    assert_eq!(first.rows.len(), MAX_ROWS);
    assert_eq!(first.process_page.total, 181);
    session.navigate_process_tree("End", 0);
    let last = session.view_model();
    assert_eq!(last.process_page.start, 3 * MAX_ROWS);
    assert_eq!(last.rows.len(), 1);
    assert_eq!(last.selected_pid, Some(180));
    assert!(!session.select_process_row(&first.rows[1]));
    session.page_processes(false);
    assert_eq!(session.view_model().process_page.start, 2 * MAX_ROWS);
    session.set_process_view(ProcessView::Flat);
    assert!(
        session
            .view_model()
            .rows
            .iter()
            .all(|row| row.tree.is_none())
    );
}

#[test]
fn hiding_one_batch_member_does_not_silently_narrow_the_action() {
    let mut session = apps();
    expand_app(&mut session);
    let root = by_pid(&session, 30);
    let branch = by_pid(&session, 31);
    assert!(session.select_process_row(&root));
    assert!(session.pick_process_row(&branch, ProcessPick::Toggle));
    assert!(session.pick_process_row(&root, ProcessPick::Context));
    assert_eq!(session.view_model().selected_pid, Some(30));
    assert_eq!(session.view_model().process_page.selected_count, 2);
    assert!(session.toggle_process_branch(&root));
    let collapsed = session.view_model();
    assert_eq!(collapsed.process_page.selected_count, 0);
    assert!(collapsed.process_menu.is_none());
    assert!(
        collapsed
            .rows
            .iter()
            .any(|row| row.pid == 30 && row.focused)
    );
    session.request_end_task();
    assert!(
        session.view_model().overlay.is_none(),
        "visual focus alone cannot start control"
    );
}

#[test]
fn filtering_an_ambiguous_pid_cannot_turn_it_into_a_control_target() {
    let mut session = Session::demo();
    let mut other = fact(10, None, "different-incarnation");
    let mut scalars = *other.scalar_observations();
    scalars.start_token = ScalarObservation::available(444, 1);
    other.apply_scalar_observations(scalars);
    edit_processes(&mut session.shell, |rows| {
        *rows = Some(vec![fact(10, None, "match-only"), other]);
    });
    session.set_process_view(ProcessView::Tree);
    session.set_search("name:match-only");
    session.finish_search();
    let visible = by_pid(&session, 10);
    assert!(visible.anchor.is_none());
    assert!(
        session.select_process_row(&visible),
        "display-only rows are focusable"
    );
    session.activate_focused_process();
    assert!(session.view_model().properties.is_none());
    assert!(session.view_model().process_menu.is_none());
}
