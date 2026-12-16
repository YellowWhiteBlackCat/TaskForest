//! test-intent: behavior
//! Exercise the unchanged GPUI point-host mount of the common picker.

use super::Desktop;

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
