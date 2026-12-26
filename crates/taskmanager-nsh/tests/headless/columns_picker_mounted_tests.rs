//! test-intent: behavior
//! Exercise the unchanged GPUI point-host mount of the common picker.

use super::{Desktop, EventKind, EventPayload, KeyEvent};

#[test]
fn desktop_columns_shortcut_and_button_share_the_live_owner() {
    let mut app = Desktop::new(880.0, 620.0);
    app.shortcut("shift+c", false);
    app.visible("nsh-column-picker", 880.0, 620.0);
    assert!(!app.has("nsh-process-list"));
    assert!(app.selected("nsh-column-CPU"));
    app.click("nsh-column-CPU");
    assert!(!app.selected("nsh-column-CPU"));
    app.shortcut("shift+c", false);
    assert!(app.has("nsh-process-list") && !app.has("nsh-column-picker"));
    app.shortcut("shift+c", false);
    assert!(!app.selected("nsh-column-CPU"));
    app.click("nsh-close-columns");
    assert!(app.has("nsh-process-list"));
}

#[test]
fn mounted_column_picker_arrow_changes_the_real_desktop_header_order() {
    let mut app = Desktop::new(1140.0, 760.0);
    let x = |app: &Desktop, name| app.measure(name).page.x.0;
    assert!(x(&app, "nsh-sort-User") < x(&app, "nsh-sort-Threads"));
    app.shortcut("shift+c", false);
    let mut move_right = KeyEvent::default();
    move_right.key = "ArrowRight".into();
    app.event(
        "nsh-column-keys-User",
        EventKind::KeyDown,
        EventPayload::Key(move_right),
    );
    app.click("nsh-close-columns");
    assert!(x(&app, "nsh-sort-Threads") < x(&app, "nsh-sort-User"));
    assert!(x(&app, "nsh-sort-Name") < x(&app, "nsh-sort-Threads"));
}
