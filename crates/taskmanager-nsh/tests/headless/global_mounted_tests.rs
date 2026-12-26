// test-intent: behavior
//! Interact with the production desktop root's shared Global documents.

use taskmanager_assets::product::{LICENSE_SPDX, REPOSITORY_URL};

use super::settings_mounted::reveal;
use super::{Desktop, EventKind, EventPayload, px, size, t};

#[test]
fn global_help_owns_input_and_real_page_navigation_across_resize() {
    let mut app = Desktop::new(720.0, 480.0);
    app.shortcut("ctrl+f", false);
    app.event("nsh-search", EventKind::Focus, EventPayload::None);
    assert!(
        !app.lookup("shift+/", true).consumed(),
        "input keeps the question mark"
    );
    app.composition("nsh-search", true);
    assert!(
        !app.lookup("f1", true).consumed(),
        "the IME keeps the focused input"
    );
    app.composition("nsh-search", false);
    app.edit("zed", 3);
    app.shortcut("f1", true);
    assert_eq!(
        app.mount.texts[&app.id("nsh-document-title")],
        t("settings.keyboard")
    );
    assert!(!app.has("nsh-process-list"));
    app.shortcut("f1", false);
    assert!(app.has("nsh-process-list"));
    assert!(!app.has("nsh-help"));

    app.shortcut("shift+/", false);
    app.core.set_viewport(size(px(520.0), px(310.0)));
    app.flush();
    app.visible("nsh-panel-close", 520.0, 310.0);
    reveal(&mut app, "nsh-help-run-unavailable");
    assert_eq!(
        app.mount.texts[&app.id("nsh-help-run-unavailable")],
        t("help.run_task_demo")
    );
    assert!(!app.has("nsh-help-run"));
    app.shortcut("alt+3", false);
    assert!(app.selected("command.show_services.label"));
    assert!(!app.has("nsh-help"));
    app.shortcut("f1", false);
    reveal(&mut app, "nsh-help-command.show_applications.label");
    app.click("nsh-help-command.show_applications.label");
    assert!(app.selected("command.show_applications.label"));
    assert!(app.has("nsh-process-list"));
}

#[test]
fn global_about_uses_the_same_inspector_and_preserves_the_confirm_gate() {
    let mut app = Desktop::new(950.0, 720.0);
    app.shortcut("f2", false);
    assert!(app.has("nsh-settings"));
    reveal(&mut app, "nsh-settings-shortcuts");
    app.click("nsh-settings-shortcuts");
    assert!(app.has("nsh-help"));
    app.click("nsh-help-about");
    assert_eq!(
        app.mount.texts[&app.id("nsh-document-title")],
        t("about.title")
    );
    let license = &app.mount.texts[&app.id("about.license")];
    assert!(license.contains(LICENSE_SPDX));
    let repository = &app.mount.texts[&app.id("about.repository")];
    assert!(repository.contains(REPOSITORY_URL) && !app.has("nsh-about-repository"));
    app.visible("nsh-about-copy", 950.0, 720.0);
    app.click("nsh-about-system");
    assert!(app.selected("nsh-system-hardware"));
    assert!(!app.has("nsh-about"));

    app.shortcut("alt+2", false);
    app.shortcut("ArrowDown", false);
    app.shortcut("delete", false);
    assert!(app.has("nsh-confirmation"));
    for stroke in ["f1", "shift+/", "f2", "ctrl+a", "alt+3"] {
        assert!(
            !app.lookup(stroke, false).consumed(),
            "{stroke} is behind the confirmation"
        );
    }
    app.raw_key("?");
    assert!(app.has("nsh-confirmation") && !app.has("nsh-help"));
    app.shortcut("escape", false);
    assert!(app.has("nsh-process-list"));
    app.shortcut("ctrl+a", false);
    assert!(app.selected("nsh-system-hardware"));
}
