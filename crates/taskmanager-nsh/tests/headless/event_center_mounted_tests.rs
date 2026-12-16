//! test-intent: behavior
//! Drive the event center through the production desktop System entry.

use super::settings_mounted::reveal;
use super::{Desktop, px, size, t};

#[test]
fn event_center_filters_and_reads_and_reviews_a_local_clear_in_the_desktop_root() {
    let mut app = Desktop::new(1180.0, 780.0);
    app.shortcut("alt+4", false);
    app.visible("nsh-system-summary-events", 1180.0, 780.0);
    assert!(
        app.mount
            .texts
            .values()
            .any(|label| label.contains(&t("events.unread").replace("{count}", "2")))
    );
    app.click("nsh-system-summary-events");
    assert!(!app.has("nsh-system"));
    assert_eq!(
        app.mount.texts[&app.id("nsh-events-title")],
        t("events.title")
    );
    assert!(app.selected("nsh-events-filter-all"));
    assert!(app.has("nsh-event-1") && app.has("nsh-event-2"));

    app.core.set_viewport(size(px(640.0), px(440.0)));
    app.flush();
    app.visible("nsh-panel-close", 640.0, 440.0);
    app.click("nsh-events-filter-cleared");
    assert!(app.selected("nsh-events-filter-cleared"));
    assert!(!app.has("nsh-event-1") && app.has("nsh-event-2"));
    let cleared = app.id("nsh-event-2");
    reveal(&mut app, "nsh-events-mark-read");
    app.click("nsh-events-mark-read");
    assert_eq!(
        app.mount.texts[&app.id("nsh-events-unread")],
        t("events.unread").replace("{count}", "0")
    );
    assert_eq!(
        app.id("nsh-event-2"),
        cleared,
        "read-state updates do not remount a retained event"
    );

    app.click("nsh-events-clear");
    assert!(!app.has("nsh-events"));
    assert_eq!(
        app.mount.texts[&app.id("nsh-confirm-title")],
        t("events.clear_title")
    );
    assert!(!app.lookup("alt+2", false).consumed());
    assert!(!app.lookup("f2", false).consumed());
    app.shortcut("escape", false);
    assert!(app.has("nsh-events") && app.has("nsh-event-2"));
    assert!(app.selected("nsh-events-filter-cleared"));

    app.click("nsh-events-filter-all");
    assert!(app.has("nsh-event-1"));
    app.click("nsh-events-clear");
    app.visible("nsh-confirm", 640.0, 440.0);
    app.click("nsh-confirm");
    assert!(app.has("nsh-events-empty"));
    assert!(!app.has("nsh-events-clear"));
    assert!(!app.has("nsh-event-1") && !app.has("nsh-event-2"));
    app.click("nsh-panel-close");
    assert!(app.selected("command.show_system.label"));
}
