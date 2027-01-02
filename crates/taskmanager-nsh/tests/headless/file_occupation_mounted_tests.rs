// test-intent: behavior
//! Drive the real desktop file-occupation workflow from the workbench and the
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
fn file_occupation_panel_mounts_from_workbench_and_tools_and_stays_reachable() {
    let mut app = Desktop::new(1152.0, 720.0);
    app.click("common.actions");
    app.click("workbench.title");
    assert!(app.has("nsh-workbench"));
    app.click("nsh-workbench-capability-file_occupation_audit");
    assert!(app.has("nsh-workbench-open-file-occupation"));
    app.click("nsh-workbench-open-file-occupation");
    assert!(app.has("nsh-file-occupation"));
    assert!(!app.has("nsh-workbench"));

    for (width, height) in [(1152.0, 720.0), (720.0, 480.0), (600.0, 720.0)] {
        app.core.set_viewport(size(px(width), px(height)));
        app.flush();
        for name in [
            "nsh-file-occupation-title",
            "nsh-file-occupation-path",
            "nsh-file-occupation-scope-exact",
            "nsh-file-occupation-scope-directory",
            "nsh-file-occupation-include-ghosts",
            "nsh-file-occupation-scan",
            "nsh-file-occupation-ghost-audit",
            "nsh-file-occupation-close",
            "nsh-file-occupation-status",
        ] {
            app.visible(name, width, height);
        }
        let panel = app.measure("nsh-file-occupation");
        assert!(panel.frame.size.width.0 <= width + 1.0);
    }

    app.click("nsh-file-occupation-scope-directory");
    app.click("nsh-file-occupation-include-ghosts");
    assert!(app.has("nsh-file-occupation"));
    assert!(
        app.mount.texts[&app.id("nsh-file-occupation-status")]
            .contains(t("file_occupation.no_scan"))
    );

    let path = "/tmp/taskforest-demo";
    type_into(&mut app, "nsh-file-occupation-path", path, 1);
    app.click("nsh-file-occupation-scan");
    assert_eq!(
        app.mount.texts[&app.id("nsh-file-occupation-status")],
        t("proc_insights.worker_disconnected"),
        "demo has no platform, so submission must report a typed failure"
    );
    assert!(!app.has("nsh-file-occupation-match"));
    assert!(!app.has("nsh-file-occupation-summary-row"));

    app.click("nsh-file-occupation-ghost-audit");
    assert!(app.has("nsh-file-occupation"));
    assert_eq!(
        app.mount.texts[&app.id("nsh-file-occupation-status")],
        t("proc_insights.worker_disconnected")
    );
    app.click("nsh-file-occupation-close");
    assert!(!app.has("nsh-file-occupation"));
    assert!(app.has("nsh-page"));
    assert!(app.has("nsh-process-list"));

    app.click("common.actions");
    app.click("file_occupation.title");
    assert!(app.has("nsh-file-occupation"));
    app.click("nsh-file-occupation-close");
    assert!(!app.has("nsh-file-occupation"));
}
