// test-intent: behavior
//! Drive the actual NSH root with pointer events and inspect layout and
//! accessibility state after each commit, rather than calling Session directly.

use super::{Desktop, EventKind, EventPayload, NodeId, PressEvent};
use nsh_core::geometry::px;
use nsh_core::{ContextMenuEvent, MouseButton, MouseEvent};

fn mounted_rows(app: &Desktop) -> Vec<(NodeId, bool)> {
    let mut rows: Vec<_> = app
        .mount
        .ids
        .iter()
        .filter(|(_, (name, _))| name == "nsh-process-row")
        .map(|(id, (_, selected))| (*id, *selected))
        .collect();
    let top = |id| app.core.measure(id).expect("rendered row").page.y.0;
    rows.sort_by(|a, b| top(a.0).total_cmp(&top(b.0)));
    rows
}

fn press_row(app: &mut Desktop, index: usize, click: PressEvent) {
    let id = mounted_rows(app)[index].0;
    for kind in [EventKind::PressDown, EventKind::Press] {
        assert!(
            app.core
                .component_event(id, kind, &EventPayload::Press(click))
        );
        app.flush();
    }
}

#[test]
fn mounted_process_table_tracks_pointer_selection_and_confirmation() {
    let mut app = Desktop::new(1150.0, 760.0);
    let rows = mounted_rows(&app);
    assert!(rows.len() >= 3, "the NSH list did not mount its first rows");
    let click = PressEvent {
        clicks: 1,
        ..PressEvent::default()
    };
    press_row(&mut app, 0, click);
    let mut shift = click;
    shift.modifiers.shift = true;
    press_row(&mut app, 2, shift);
    assert_eq!(
        mounted_rows(&app)
            .iter()
            .filter(|(_, selected)| *selected)
            .count(),
        3
    );
    assert!(app.has("nsh-process-clear"));
    let context = EventPayload::ContextMenu(ContextMenuEvent::default());
    let target = mounted_rows(&app)[1].0;
    assert!(
        app.core
            .component_event(target, EventKind::ContextMenu, &context)
    );
    app.flush();
    assert!(app.has("nsh-process-details"));
    assert!(
        app.has("nsh-process-clear"),
        "secondary click kept selection"
    );
    app.shortcut("escape", false);
    let mut toggle = click;
    toggle.modifiers.ctrl = true;
    press_row(&mut app, 1, toggle);
    assert_eq!(
        mounted_rows(&app)
            .iter()
            .filter(|(_, selected)| *selected)
            .count(),
        2
    );
    app.raw_key("Delete");
    assert!(app.has("nsh-confirmation"));
    app.click("nsh-cancel");
    app.click("nsh-process-clear");
    assert!(mounted_rows(&app).iter().all(|(_, selected)| !selected));
    app.raw_key("Delete");
    assert!(!app.has("nsh-confirmation"));
    press_row(&mut app, 1, click);
    press_row(&mut app, 1, PressEvent { clicks: 2, ..click });
    assert!(app.has("nsh-inspector"));
    app.click("nsh-panel-close");
    assert!(app.has("nsh-process-list"));
}

#[test]
fn mounted_process_headers_stay_aligned_while_resizing_and_hiding_columns() {
    let mut app = Desktop::new(980.0, 720.0);
    app.click("nsh-sort-PID");
    assert!(app.selected("nsh-sort-PID"));
    app.click("nsh-sort-CPU");
    assert!(app.selected("nsh-sort-CPU"));
    assert!(!app.selected("nsh-sort-PID"));
    let width = |app: &Desktop, id| app.measure(id).frame.size.width.0;
    let before = width(&app, "nsh-process-header");
    let start = width(&app, "nsh-sort-CPU");
    app.event(
        "nsh-resize-CPU",
        EventKind::PressDown,
        EventPayload::Press(PressEvent::default()),
    );
    for x in [200.0, 232.0] {
        let mut movement = MouseEvent::default();
        movement.pressed_button = Some(MouseButton::Left);
        movement.page_position.x = px(x);
        app.event(
            "nsh-process-table",
            EventKind::MouseMove,
            EventPayload::Mouse(movement),
        );
    }
    assert!((width(&app, "nsh-sort-CPU") - start - 32.0).abs() < 1.0);
    app.event(
        "nsh-process-table",
        EventKind::MouseUp,
        EventPayload::Mouse(MouseEvent::default()),
    );
    let after = width(&app, "nsh-process-header");
    assert!((after - before - 32.0).abs() < 1.0);
    assert!((width(&app, "nsh-process-rows") - after).abs() < 1.0);
    app.click("proc.choose_columns");
    assert!(app.selected("nsh-column-CPU"));
    app.click("nsh-column-CPU");
    app.click("nsh-panel-close");
    assert!(!app.has("nsh-sort-CPU"));
    assert!(app.has("nsh-sort-Name"));
    assert!(width(&app, "nsh-process-header") < before);
    assert!((width(&app, "nsh-process-rows") - width(&app, "nsh-process-header")).abs() < 1.0);
    app.click("nsh-process-status-running");
    assert!(app.selected("nsh-process-status-running"));
    app.click("nsh-process-status-all");
    assert!(app.selected("nsh-process-status-all"));
}

#[test]
fn mounted_menu_does_not_retarget_when_the_selection_changes() {
    let mut app = Desktop::new(1150.0, 760.0);
    let first = PressEvent {
        clicks: 1,
        ..PressEvent::default()
    };
    press_row(&mut app, 0, first);
    app.click("proc.actions");
    let end = "nsh-process-menu-proc.end_task";
    let opening = app.id(end);
    app.raw_key("ArrowDown");
    assert!(
        app.has("nsh-process-details"),
        "keyboard navigation doesn't repurpose an open menu"
    );
    let _ = app.core.component_event(
        opening,
        EventKind::Press,
        &EventPayload::Press(PressEvent::default()),
    );
    app.flush();
    assert!(
        !app.has("nsh-confirmation"),
        "a stale menu cannot request an action on the new row"
    );

    let selected = mounted_rows(&app)[2].0;
    assert!(app.core.component_event(
        selected,
        EventKind::ContextMenu,
        &EventPayload::ContextMenu(ContextMenuEvent::default()),
    ));
    app.flush();
    assert_ne!(
        opening,
        app.id(end),
        "an explicit new context owns a new menu"
    );
    app.click(end);
    assert!(app.has("nsh-confirmation"));
    app.click("nsh-cancel");
    app.click("nsh-process-action-dialog.properties");
    app.click("prop.command");
    assert!(app.selected("prop.command"));
    app.click("nsh-properties-refresh");
    assert!(app.selected("prop.command"));
    app.click("nsh-panel-close");
    assert!(app.has("nsh-process-list"));
}

#[test]
fn mounted_process_tree_uses_disclosure_and_keyboard_on_the_same_rows() {
    let mut app = Desktop::new(930.0, 680.0);
    app.visible("nsh-process-tree-switch", 930.0, 680.0);
    let flat = mounted_rows(&app).len();
    assert!(flat > 1);
    app.click("nsh-process-tree-switch");
    assert!(app.selected("nsh-process-tree-switch"));
    app.raw_key("Home");
    let tree = mounted_rows(&app).len();
    assert!(tree > 1);
    let branch = "nsh-process-tree-disclosure";
    app.visible(branch, 930.0, 680.0);
    app.click(branch);
    assert_eq!(
        mounted_rows(&app).len(),
        1,
        "the branch is actually collapsed"
    );
    app.raw_key("Delete");
    assert!(!app.has("nsh-confirmation"), "a category is not a process");
    app.shortcut("right", false);
    assert!(
        mounted_rows(&app).len() > 1,
        "keyboard expands the same branch"
    );
    assert!(app.mount.texts.values().any(|text| text == "zed"));
    app.raw_key("ArrowDown");
    app.shortcut("enter", false);
    assert!(app.has("nsh-inspector"), "a real process opens Properties");
    app.click("nsh-panel-close");
    app.click("nsh-process-tree-switch");
    assert!(!app.selected("nsh-process-tree-switch"));
    assert!(!app.has(branch));
    assert!(mounted_rows(&app).len() > 1);
}
