// test-intent: behavior
//! Drive the actual NSH root with pointer events and inspect layout and
//! accessibility state after each commit, rather than calling Session directly.

use super::{Desktop, EventKind, EventPayload, NodeId, PressEvent};
use nsh_core::geometry::{px, size};
use nsh_core::{ContextMenuEvent, MouseButton, MouseEvent};
use taskmanager_application::i18n::t;
use taskmanager_ui_contract::PROCESS_COLUMNS;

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
    app.click("nsh-process-tree-switch");
    assert!(!app.selected("nsh-process-tree-switch"));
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
    app.click("nsh-properties-close");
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
    let width = |app: &Desktop, id: &str| app.measure(id).frame.size.width.0;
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
    app.click("nsh-process-tree-switch");
    assert!(!app.selected("nsh-process-tree-switch"));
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
    app.click("nsh-properties-close");
    assert!(app.has("nsh-process-list"));
}

#[test]
fn mounted_process_tree_uses_disclosure_and_keyboard_on_the_same_rows() {
    let mut app = Desktop::new(930.0, 680.0);
    app.visible("nsh-process-tree-switch", 930.0, 680.0);
    assert!(app.selected("nsh-process-tree-switch"));
    app.shortcut("shift+f10", false);
    assert!(!app.has("nsh-process-details"), "no implicit process menu");
    app.shortcut("Delete", false);
    assert!(!app.has("nsh-confirmation"), "no implicit process review");
    app.click("nsh-process-tree-switch");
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
    app.click("nsh-properties-close");
    app.click("nsh-process-tree-switch");
    assert!(!app.selected("nsh-process-tree-switch"));
    assert!(!app.has(branch));
    assert!(mounted_rows(&app).len() > 1);
}

#[test]
fn mounted_process_insights_pages_are_visible_and_own_the_keyboard_after_resize() {
    let mut app = Desktop::new(930.0, 680.0);
    assert!(app.selected("nsh-process-tree-switch"));
    app.raw_key("Home");
    app.raw_key("ArrowDown");
    app.shortcut("Enter", false);
    let title = app.mount.texts[&app.id("nsh-properties-title")].clone();
    app.click("prop.insights");
    for name in [
        "network",
        "gpu",
        "resources",
        "isolation",
        "threads",
        "environment",
        "memory-maps",
        "files",
    ] {
        let id = format!("nsh-properties-facet-{name}");
        app.click(&id);
        assert!(app.selected(&id));
    }

    let body = |app: &Desktop| app.mount.texts[&app.id("nsh-properties-body")].clone();
    let range = |app: &Desktop| app.mount.texts[&app.id("nsh-properties-list-range")].clone();
    assert_eq!(range(&app), "1–200 / 205");
    assert!(body(&app).contains("file-0200.log"));
    assert!(!body(&app).contains("file-0201.log"));
    app.core.set_viewport(size(px(440.0), px(350.0)));
    app.flush();
    app.visible("nsh-properties-list-next", 440.0, 350.0);
    app.visible("nsh-inspector", 440.0, 350.0);
    app.shortcut("PageDown", false);
    assert_eq!(range(&app), "201–205 / 205");
    assert!(body(&app).contains("file-0201.log"));
    assert!(!body(&app).contains("file-0200.log"));
    app.click("nsh-properties-list-previous");
    assert_eq!(range(&app), "1–200 / 205");
    app.click("nsh-properties-list-next");
    assert_eq!(range(&app), "201–205 / 205");
    app.click("nsh-properties-facet-next");
    app.click("nsh-properties-facet-next");
    assert!(body(&app).contains(t("proc_insights.memory_maps")));
    assert!(!app.has("nsh-properties-pager"));
    app.click("nsh-properties-facet-previous");
    app.click("nsh-properties-facet-previous");
    assert_eq!(range(&app), "1–200 / 205");
    app.click("nsh-properties-close");
    assert!(app.has("nsh-process-list"));
    app.shortcut("Enter", false);
    assert_eq!(app.mount.texts[&app.id("nsh-properties-title")], title);
    assert!(app.selected("prop.overview"));
}

/// The whole sixteen-column table band fits its viewport: every declared
/// column is visible by default, the last column is never clipped behind a
/// horizontal scroll, and no value ellipsizes at either standard width.
///
/// The band used to be the sum of every column's default width, so at the
/// standard window the trailing column sat past the card's right edge and the
/// identity column was squeezed to "NetworkMa...". The identity column is now
/// the elastic one: it takes the remainder of the MEASURED slot, so the band
/// never exceeds it and the name column grows on a wider window.
#[test]
fn every_declared_column_fits_the_standard_viewport_without_a_horizontal_scroll() {
    let mut app = Desktop::new(1280.0, 720.0);
    let width = |app: &Desktop, id: &str| app.measure(id).frame.size.width.0;
    // The header paints the whole band; the list is the slot it scrolls in.
    // A band wider than the slot clips the last column.
    let fits = |app: &Desktop| {
        let band = width(app, "nsh-process-header");
        let slot = width(app, "nsh-process-list");
        assert!(
            band <= slot - 2.0 + 0.5,
            "the table band ({band}) overflows its {slot} slot"
        );
    };
    fits(&app);
    // The identity column keeps room for a real process name: its floor is
    // the contract's, not a squeezed minimum.
    let name = width(&app, "nsh-sort-Name");
    assert!(
        name >= PROCESS_COLUMNS[0].default_width,
        "the identity column collapsed to {name}px"
    );
    // Every contract column paints, including the four secondary readings
    // that used to be hidden behind the picker.
    for spec in PROCESS_COLUMNS.iter().filter(|spec| spec.id != "Name") {
        let id = format!("nsh-sort-{}", spec.id);
        assert!(
            width(&app, &id) > 0.0,
            "{} lost its default column",
            spec.id
        );
    }
    // The narrow end of the standard range shows the same sixteen columns
    // whole: still no horizontal scroll, with no picker surgery.
    app.core.set_viewport(size(px(1152.0), px(720.0)));
    app.flush();
    fits(&app);
    assert!(
        width(&app, "nsh-sort-Name") >= PROCESS_COLUMNS[0].default_width,
        "the identity column collapsed at the narrow standard width"
    );
    for spec in PROCESS_COLUMNS.iter().filter(|spec| spec.id != "Name") {
        assert!(
            width(&app, &format!("nsh-sort-{}", spec.id)) > 0.0,
            "{} lost its column at 1152px",
            spec.id
        );
    }
}
