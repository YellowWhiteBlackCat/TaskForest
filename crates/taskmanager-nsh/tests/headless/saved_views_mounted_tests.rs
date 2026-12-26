// test-intent: behavior
//! The production NSH desktop opens the same typed Saved Views controls
//! through its Alerts toolbar, without launching a native window.

use super::Desktop;
use super::settings_mounted::reveal;

#[test]
fn desktop_saved_views_real_toolbar_reviews_saves_removes_and_applies() {
    let mut app = Desktop::new(960.0, 680.0);
    app.shortcut("alt+3", false);
    assert!(app.selected("command.show_services.label"));
    app.click("tab.alerts");
    reveal(&mut app, "nsh-open-saved-views");
    app.click("nsh-open-saved-views");
    app.visible("nsh-saved-views-save", 960.0, 680.0);
    assert!(app.has("nsh-saved-views-import"));
    assert!(app.has("nsh-saved-views-export"));
    for id in 1..=3 {
        assert!(app.has(&format!("nsh-saved-view-card-{id}")));
        assert!(!app.has(&format!("nsh-saved-view-remove-{id}")));
    }
    app.click("nsh-saved-views-save");
    assert!(app.selected("nsh-saved-view-4"));
    reveal(&mut app, "nsh-saved-view-remove-4");
    app.click("nsh-saved-view-remove-4");
    assert!(!app.has("nsh-saved-view-card-4"));
    reveal(&mut app, "nsh-saved-view-apply-2");
    app.click("nsh-saved-view-apply-2");
    assert!(!app.has("nsh-saved-views"));
    assert!(app.has("nsh-process-list"));
    assert!(app.selected("command.show_applications.label"));
    assert!(!app.has("nsh-confirmation"));
}

#[test]
fn desktop_saved_views_opens_from_the_direct_f4_shortcut() {
    let mut app = Desktop::new(960.0, 680.0);
    app.shortcut("f4", false);
    app.visible("nsh-saved-views-save", 960.0, 680.0);
    assert!(app.has("nsh-saved-views-import"));
    assert!(app.has("nsh-saved-views-export"));
}
