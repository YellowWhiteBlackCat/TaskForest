// test-intent: behavior
//! Drive the real desktop port-browser workflow from the workbench and the
//! Tools menu, keeping controls reachable across host widths and surfacing
//! only typed status in the no-platform demo session.

use super::Desktop;
use nsh_core::EventKind;
use nsh_core::EventPayload;
use nsh_core::geometry::{px, size};
use taskmanager_application::i18n::t;

fn type_into(app: &mut Desktop, name: &str, value: &str, count: u32) {
    app.core.input_changed(app.id(name), value, count);
    app.event(
        name,
        EventKind::ChangeText,
        EventPayload::Text {
            text: value.to_owned(),
            count,
        },
    );
}

#[test]
fn port_browser_panel_mounts_from_workbench_and_tools_and_stays_reachable() {
    let mut app = Desktop::new(1152.0, 720.0);
    app.click("common.actions");
    app.click("workbench.title");
    assert!(app.has("nsh-workbench"));
    app.click("nsh-workbench-capability-port_connection_browser");
    assert!(app.has("nsh-workbench-open-port-browser"));
    app.click("nsh-workbench-open-port-browser");
    assert!(app.has("nsh-port-browser"));
    assert!(!app.has("nsh-workbench"));

    for (width, height) in [(1152.0, 720.0), (720.0, 480.0), (600.0, 720.0)] {
        app.core.set_viewport(size(px(width), px(height)));
        app.flush();
        for name in [
            "nsh-port-browser-title",
            "nsh-port-browser-port",
            "nsh-port-browser-process",
            "nsh-port-browser-address",
            "nsh-port-browser-state",
            "nsh-port-browser-mode-query",
            "nsh-port-browser-mode-listeners",
            "nsh-port-browser-scan",
            "nsh-port-browser-close",
            "nsh-port-browser-status",
        ] {
            app.visible(name, width, height);
        }
        let panel = app.measure("nsh-port-browser");
        assert!(panel.frame.size.width.0 <= width + 1.0);
    }

    app.click("nsh-port-browser-mode-listeners");
    assert!(app.has("nsh-port-browser"));
    assert!(
        app.mount.texts[&app.id("nsh-port-browser-status")].contains(t("port_browser.no_scan"))
    );

    type_into(&mut app, "nsh-port-browser-port", "8080", 1);
    app.click("nsh-port-browser-scan");
    assert_eq!(
        app.mount.texts[&app.id("nsh-port-browser-status")],
        t("proc_insights.worker_disconnected"),
        "demo has no platform, so submission must report a typed failure"
    );
    assert!(!app.has("nsh-port-browser-row"));
    assert!(app.mount.texts[&app.id("nsh-port-browser-summary")].is_empty());

    app.click("nsh-port-browser-close");
    assert!(!app.has("nsh-port-browser"));
    assert!(app.has("nsh-page"));
    assert!(app.has("nsh-process-list"));

    app.click("common.actions");
    app.click("port_browser.title");
    assert!(app.has("nsh-port-browser"));
    app.click("nsh-port-browser-close");
    assert!(!app.has("nsh-port-browser"));
}
