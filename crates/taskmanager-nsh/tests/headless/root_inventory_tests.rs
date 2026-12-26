//! test-intent: behavior
//! Exercise real NSH desktop cells, controls and explicit review.

use super::Desktop;
use taskmanager_application::i18n::t;

#[test]
fn startup_and_users_render_their_real_table_cells_and_owner_actions() {
    let mut app = Desktop::new(1020.0, 700.0);
    app.click("command.show_startup.label");
    app.visible("nsh-inventory-header", 1020.0, 700.0);
    for expected in [
        t("startup.impact"),
        t("startup.command"),
        t("startup.source"),
        "ssh-agent.service",
    ] {
        assert!(
            app.mount.texts.values().any(|value| value == expected),
            "{expected}"
        );
    }
    app.click("nsh-inventory-sort-common.name");
    app.click("nsh-item-0");
    app.click("nsh-startup-disable");
    app.visible("nsh-confirmation", 1020.0, 700.0);
    assert!(
        app.mount
            .texts
            .values()
            .any(|value| value.contains("Clipboard Sync"))
    );
    app.click("nsh-cancel");
    assert!(app.selected("nsh-item-0"));
    app.click("nsh-startup-filter-disabled");
    // The demo fixture has no disabled startup entry, so the filtered list is
    // empty: the action bar keeps its slots mounted (GPUI parity) but every
    // one of them is inert because no row is painted to act on.
    assert!(app.has("nsh-startup-disable"));
    assert!(app.disabled("nsh-startup-disable"));

    app.click("command.show_users.label");
    app.visible("nsh-inventory-header", 1020.0, 700.0);
    app.click("nsh-item-0");
    for expected in [
        t("users.seat"),
        t("users.family"),
        t("users.logon"),
        "devuser",
        t("health.read_only"),
    ] {
        assert!(
            app.mount.texts.values().any(|value| value == expected),
            "{expected}"
        );
    }
    assert!(app.has("users.lock"));
    assert!(!app.has("nsh-confirmation"));
}
