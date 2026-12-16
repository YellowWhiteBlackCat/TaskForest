// test-intent: behavior
//! End-to-end shell actions from rendered Applications rows. These tests
//! intentionally use the demo session: no provider or configuration I/O.

use super::{MAX_ROWS, ProcessPick, ProcessView, Session};
use crate::bridge::ProcCopyField;
use crate::bridge::columns::{COLUMN_GAP, CPU_TOKEN, TREND_WIDTH};
use taskforest_core::core::metrics::{MemoryMetrics, MemoryScalarObservations, ScalarObservation};
use taskforest_core::core::process::{ProcessItem, ProcessScalarObservations};
use taskmanager_application::{AppAction, AppPage, PendingConfirmation};
use taskmanager_shell::fixture::{edit_processes, edit_snapshot};
use taskmanager_shell::{ProcessStatusFilter, SortCol, SortDir};

impl Session {
    /// Tests that examine old flat coordinates explicitly choose the
    /// ungrouped table and select its first process as the user would.
    pub(crate) fn focused_flat_demo() -> Self {
        let mut session = Self::demo();
        session.set_process_view(ProcessView::Flat);
        session.select_row(0);
        session
    }

    /// Geometry-independent detail and action tests select the same
    /// painted fixture PID, not any process at a positional cursor.
    pub(crate) fn focus_demo_leaf(&mut self, pid: u32) {
        let row = self
            .view_model()
            .rows
            .into_iter()
            .find(|row| row.pid == pid && row.anchor.is_some())
            .expect("fixture presents the requested process");
        assert!(self.select_process_row(&row));
    }
}

fn process(pid: u32, token: u64) -> ProcessItem {
    let mut item = ProcessItem::new(pid, format!("worker-{pid:03}"));
    item.status = "Running".to_owned();
    item.apply_scalar_observations(ProcessScalarObservations {
        start_token: ScalarObservation::available(token, 1),
        ..Default::default()
    });
    item
}

fn table(count: u32) -> Session {
    let mut session = Session::focused_flat_demo();
    edit_processes(&mut session.shell, |rows| {
        *rows = Some(
            (1..=count)
                .map(|pid| process(pid, u64::from(pid)))
                .collect(),
        );
    });
    session.sort_by_column(SortCol::Pid);
    assert_eq!(session.shell.process_sort, (SortCol::Pid, SortDir::Asc));
    session
}

fn key(session: &mut Session, key: &str) {
    session.handle_key(key, false, false, false, false);
}

#[test]
fn keyboard_and_clicks_reach_pages_beyond_the_frame_budget() {
    let mut session = table(123);
    let first = session.view_model();
    assert_eq!(first.rows.len(), MAX_ROWS);
    assert_eq!(first.process_page.total, 123);
    assert!(!first.process_page.has_previous());
    assert!(first.process_page.has_next());
    assert!(session.select_process_row(&first.rows[MAX_ROWS - 1]));
    key(&mut session, "ArrowDown");
    let next = session.view_model();
    assert_eq!(next.process_page.start, MAX_ROWS);
    assert_eq!(next.rows[0].index, MAX_ROWS);
    assert!(next.rows[0].focused);
    assert!(!session.select_process_row(&first.rows[0]), "stale page");
    let seventh = &next.rows[6];
    assert!(session.select_process_row(seventh));
    assert_eq!(session.view_model().selected_pid, Some(seventh.pid));
    assert_eq!(
        session.selected_process_copy_text(ProcCopyField::Pid),
        Some(seventh.pid.to_string()),
    );
    key(&mut session, "End");
    let end = session.view_model();
    assert_eq!(end.process_page.start, 2 * MAX_ROWS);
    assert_eq!(end.process_page.end(), 123);
    assert!(!end.process_page.has_next());
    assert_eq!(end.selected_pid, Some(123));
    session.page_processes(false);
    assert_eq!(session.view_model().selected_pid, Some(61));
    session.page_processes(true);
    assert_eq!(session.view_model().selected_pid, Some(121));
    session.page_processes_by(false, 17);
    assert_eq!(session.view_model().selected_pid, Some(104));
    session.page_processes_by(true, usize::MAX);
    assert_eq!(session.view_model().selected_pid, Some(123));
    key(&mut session, "Home");
    assert_eq!(session.view_model().selected_pid, Some(1));
    assert!(!session.live_enabled());
}

#[test]
fn keyboard_range_crosses_the_frame_boundary_while_marking_only_exact_rows() {
    let mut session = table(64);
    let first = session.view_model().rows[MAX_ROWS - 1].clone();
    edit_processes(&mut session.shell, |rows| {
        rows.as_mut().expect("fixture")[MAX_ROWS] = ProcessItem::new(61, "unverified");
    });
    assert!(
        !session.select_process_row(&first),
        "new provider generation"
    );
    let row = session.view_model().rows[MAX_ROWS - 1].clone();
    assert!(session.select_process_row(&row));
    session.handle_key("ArrowDown", false, false, true, false);
    let after = session.view_model();
    assert_eq!(after.process_page.start, MAX_ROWS);
    assert_eq!(after.process_page.selected_count, 2);
    assert_eq!(after.selected_pid, Some(62));
    assert!(!after.rows[0].marked, "unverified row was skipped");
    session.toggle_focused_process_mark();
    assert_eq!(session.view_model().selected_pid, Some(60));
    session.toggle_focused_process_mark();
    let unmarked = session.view_model();
    assert_eq!(
        unmarked.selected_pid,
        Some(60),
        "last keyboard mark preserves focus"
    );
    assert_eq!(unmarked.process_page.selected_count, 0);
}

#[test]
fn rendered_anchor_rejects_reordered_or_refreshed_slots_and_reused_pids() {
    let mut session = table(4);
    let stale = session.view_model().rows[1].clone();
    session.sort_by_column(SortCol::Pid);
    assert!(
        !session.select_process_row(&stale),
        "wrong row after sorting"
    );
    assert_eq!(session.view_model().selected_pid, Some(4));
    session.sort_by_column(SortCol::Pid);
    assert!(session.select_process_row(&stale));
    edit_processes(&mut session.shell, |_| {});
    assert!(
        !session.select_process_row(&stale),
        "old provider generation"
    );
    assert_eq!(session.view_model().selected_pid, Some(2));
    edit_processes(&mut session.shell, |rows| {
        rows.as_mut().expect("fixture")[1] = process(2, 999);
    });
    session.reconcile_process_selection();
    let fresh = session.view_model();
    assert_eq!(fresh.selected_pid, None);
    assert!(fresh.selected_summary.is_none());
    assert!(!session.select_process_row(&stale));
    assert!(
        session
            .selected_process_copy_text(ProcCopyField::Name)
            .is_none()
    );
    key(&mut session, "Delete");
    key(&mut session, "Enter");
    assert!(session.view_model().overlay.is_none());
    assert!(session.view_model().properties.is_none());
    assert!(session.select_process_row(&fresh.rows[1]));
    assert_eq!(session.view_model().selected_pid, Some(2));
}

#[test]
fn missing_tokens_never_arm_an_adjacent_row_or_block_navigation() {
    let mut session = table(62);
    edit_processes(&mut session.shell, |rows| {
        rows.as_mut().expect("fixture")[MAX_ROWS] = ProcessItem::new(61, "unverified");
    });
    session.page_processes(true);
    let vm = session.view_model();
    assert_eq!(vm.process_page.start, MAX_ROWS);
    assert!(vm.rows[0].anchor.is_none());
    assert!(vm.selected_pid.is_none());
    assert!(!session.select_process_row(&vm.rows[0]));
    key(&mut session, "ArrowDown");
    assert_eq!(session.view_model().selected_pid, Some(62));
    key(&mut session, "ArrowUp");
    key(&mut session, "Delete");
    assert!(session.view_model().overlay.is_none());
    assert!(session.view_model().selected_pid.is_none());
    session.page_processes(false);
    assert_eq!(session.view_model().selected_pid, Some(1));
}

#[test]
fn range_and_toggle_are_exact_and_delete_freezes_the_batch() {
    let mut session = table(6);
    let rows = session.view_model().rows;
    assert!(session.select_process_row(&rows[1]));
    assert!(session.pick_process_row(&rows[4], ProcessPick::Extend));
    assert_eq!(session.view_model().process_page.selected_count, 4);
    assert!(session.pick_process_row(&rows[3], ProcessPick::Context));
    assert_eq!(session.view_model().selected_pid, Some(4));
    assert_eq!(session.view_model().process_page.selected_count, 4);
    assert!(session.pick_process_row(&rows[2], ProcessPick::Toggle));
    let vm = session.view_model();
    assert_eq!(vm.process_page.selected_count, 3);
    assert!(vm.rows.iter().any(|row| row.focused && row.marked));
    key(&mut session, "Delete");
    let Some(PendingConfirmation::ProcessBatch(intent)) = session.shell.pending_confirmation()
    else {
        panic!("multi-selection must never submit a single-target effect");
    };
    let mut pids: Vec<_> = intent.targets.iter().map(|target| target.pid).collect();
    pids.sort_unstable();
    assert_eq!(pids, [2, 4, 5]);
    let preview = session.view_model().overlay.expect("batch gate").body;
    assert!(preview.contains("worker-004"));
    assert!(!preview.contains("worker-003"));
    assert!(!session.select_process_row(&rows[0]), "blocked behind gate");
    key(&mut session, "Enter");
    assert!(
        session.view_model().overlay.is_some(),
        "Enter is not confirm"
    );
    key(&mut session, "Escape");
    session.clear_process_selection();
    assert_eq!(session.view_model().process_page.selected_count, 0);
    assert!(session.view_model().selected_pid.is_none());
    assert!(session.pick_process_row(&rows[1], ProcessPick::Toggle));
    assert!(session.pick_process_row(&rows[1], ProcessPick::Toggle));
    assert!(session.view_model().selected_pid.is_none());
}

#[test]
fn tree_preview_uses_the_frozen_hierarchy_even_when_live_rows_change() {
    let mut session = table(4);
    edit_processes(&mut session.shell, |rows| {
        let rows = rows.as_mut().expect("fixture");
        rows[1].parent_pid = Some(1);
        rows[2].parent_pid = Some(2);
    });
    session.select_row(0);
    session.request_process_tree_end();
    let before = session.view_model().overlay.expect("tree gate");
    let lines: Vec<_> = before.body.lines().skip(1).collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[0].contains("worker-001"));
    assert!(lines[1].starts_with("  ") && lines[1].contains("worker-002"));
    assert!(lines[2].starts_with("    ") && lines[2].contains("worker-003"));
    edit_processes(&mut session.shell, |rows| {
        *rows = Some(vec![process(2, 999)]);
    });
    session.reconcile_process_selection();
    assert_eq!(session.view_model().overlay, Some(before));
    session.dismiss_overlay();
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn a_live_status_change_disarms_hidden_batch_members() {
    let mut session = table(3);
    session.set_process_status_filter(ProcessStatusFilter::Running);
    let rows = session.view_model().rows;
    assert!(session.pick_process_row(&rows[1], ProcessPick::Toggle));
    edit_processes(&mut session.shell, |rows| {
        rows.as_mut().expect("fixture")[0].status = "Sleeping".to_owned();
    });
    session.reconcile_process_selection();
    let vm = session.view_model();
    assert_eq!(vm.process_page.total, 2);
    assert_eq!(vm.process_page.selected_count, 0);
    assert!(vm.selected_pid.is_none());
    session.request_end_task();
    assert!(session.view_model().overlay.is_none());
    session.set_process_status_filter(ProcessStatusFilter::Sleeping);
    assert_eq!(session.view_model().selected_pid, Some(1));
}

#[test]
fn page_queries_do_not_leak_or_drive_row_actions_while_editing() {
    let mut session = table(123);
    key(&mut session, "End");
    session.set_search("pid:123");
    let filtered = session.view_model();
    assert_eq!(filtered.process_page.start, 0);
    assert_eq!(filtered.process_page.total, 1);
    assert_eq!(filtered.selected_pid, Some(123));
    key(&mut session, "ArrowLeft");
    key(&mut session, "Delete");
    assert_eq!(session.view_model().search_query, "pid:12");
    assert!(session.view_model().overlay.is_none());
    session.finish_search();
    session.act(AppAction::SelectPage(AppPage::Services));
    assert!(session.view_model().rows.is_empty());
    session.set_search("daemon");
    session.act(AppAction::SelectPage(AppPage::Startup));
    assert!(!session.shell.search_active());
    session.set_search("clipboard");
    assert_eq!(session.view_model().search_query, "clipboard");
    session.act(AppAction::SelectPage(AppPage::Performance));
    session.set_search("ignored");
    assert_eq!(session.view_model().search_query, "");
    session.handle_key("f", true, false, false, false);
    assert!(session.shell.search_active());
    assert_eq!(session.shell.page(), AppPage::Applications);
    session.finish_search();
    session.act(AppAction::SelectPage(AppPage::Services));
    assert_eq!(session.view_model().search_query, "daemon");
    session.act(AppAction::SelectPage(AppPage::Applications));
    assert_eq!(session.view_model().search_query, "pid:12");
    session.set_search("");
    assert_eq!(session.view_model().process_page.total, 123);
}

#[test]
fn names_cannot_forge_prompt_rows_or_override_frozen_ids() {
    let mut session = table(3);
    let raw = "pid={pid}\nforged\u{202e}\trow";
    edit_processes(&mut session.shell, |rows| {
        rows.as_mut().expect("fixture")[0].name = raw.to_owned();
    });
    let vm = session.view_model();
    let safe = "pid={pid} forged  row";
    assert_eq!(vm.rows[0].name, safe);
    assert!(vm.selected_summary.expect("summary").contains(safe));
    assert_eq!(
        session
            .selected_process_copy_text(ProcCopyField::Name)
            .as_deref(),
        Some(raw)
    );
    session.request_end_task();
    let body = session.view_model().overlay.expect("end prompt").body;
    assert!(
        body.contains(safe),
        "provider placeholders are not template fields"
    );
    assert!(body.contains('1'));
    session.dismiss_overlay();
    session.open_columns();
    assert!(!session.select_process_row(&vm.rows[2]), "covered table");
    session.close_columns();
    assert!(session.pick_process_row(&vm.rows[1], ProcessPick::Toggle));
    session.request_end_task();
    let body = session.view_model().overlay.expect("batch prompt").body;
    assert!(body.contains(safe));
    assert_eq!(body.lines().count(), 3, "one heading plus two targets");
}

#[test]
fn column_geometry_and_drag_cancellation_follow_the_visible_contract() {
    let mut session = table(3);
    let before = session.view_model();
    session.sort_by_column(SortCol::Cpu);
    assert_eq!(session.shell.process_sort, (SortCol::Cpu, SortDir::Desc));
    session.sort_by_column(SortCol::Name);
    assert_eq!(session.shell.process_sort, (SortCol::Name, SortDir::Asc));
    session.sort_by_column(SortCol::Name);
    assert_eq!(session.shell.process_sort, (SortCol::Name, SortDir::Desc));
    let cpu = session.col_width(CPU_TOKEN);
    assert!(
        before
            .columns
            .iter()
            .any(|column| column.sorted && column.token == "PID")
    );
    session.begin_col_drag(CPU_TOKEN);
    session.drag_col_to(80.0);
    session.drag_col_to(120.0);
    assert!(session.col_width(CPU_TOKEN) > cpu);
    session.drag_col_to(f32::NAN);
    session.cancel_col_drag();
    assert!((session.col_width(CPU_TOKEN) - cpu).abs() < f32::EPSILON);
    session.toggle_column(CPU_TOKEN);
    let after = session.view_model();
    let removed = cpu + TREND_WIDTH + 2.0 * COLUMN_GAP;
    assert!((before.table_width - after.table_width - removed).abs() < 0.01);
    session.begin_col_drag(CPU_TOKEN);
    assert!(!session.column_drag_active(), "hidden header cannot resize");
    edit_snapshot(&mut session.shell, |snapshot| {
        snapshot.as_mut().expect("demo snapshot").memory = MemoryMetrics::from_observations(
            MemoryScalarObservations {
                swap_total_bytes: ScalarObservation::available(0, 1),
                ..Default::default()
            },
            Default::default(),
        );
    });
    session.toggle_column("Swap");
    assert!(
        session
            .columns()
            .iter()
            .all(|column| column.token != "Swap")
    );
    edit_snapshot(&mut session.shell, |snapshot| *snapshot = None);
    assert!(
        session
            .columns()
            .iter()
            .any(|column| column.token == "Swap"),
        "unknown ≠ zero"
    );
}
