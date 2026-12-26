// test-intent: behavior
//! Drive the real desktop Process Properties inspector through its mounted
//! custom-label inputs, toggle, and Save/Clear controls.

use super::Desktop;
use nsh_core::EventKind;
use nsh_core::EventPayload;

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
fn desktop_custom_label_editor_edits_saves_highlights_and_clears() {
    let mut app = Desktop::new(1150.0, 760.0);
    app.shortcut("ArrowDown", false);
    app.shortcut("Enter", false);
    assert!(app.has("nsh-process-label-editor"));
    let title = app.mount.texts[&app.id("nsh-properties-title")].clone();
    assert_eq!(title, "zed");
    for name in [
        "nsh-process-label-alias",
        "nsh-process-label-category",
        "nsh-process-label-highlight",
        "nsh-process-label-save",
        "nsh-process-label-clear",
    ] {
        app.visible(name, 1150.0, 760.0);
    }
    assert!(app.disabled("nsh-process-label-save"));
    assert!(app.disabled("nsh-process-label-clear"));
    assert!(!app.selected("nsh-process-label-highlight"));

    type_into(&mut app, "nsh-process-label-alias", "Work editor", 1);
    type_into(&mut app, "nsh-process-label-category", "Focus", 2);
    app.click("nsh-process-label-highlight");
    assert!(app.selected("nsh-process-label-highlight"));
    assert!(!app.disabled("nsh-process-label-save"));
    assert!(!app.disabled("nsh-process-label-clear"));
    assert_eq!(
        app.mount.texts[&app.id("nsh-properties-title")],
        "zed",
        "draft does not change the saved title"
    );

    app.composition("nsh-process-label-alias", true);
    app.composition("nsh-process-label-alias", false);
    app.click("nsh-process-label-save");
    assert_eq!(
        app.mount.texts[&app.id("nsh-properties-title")],
        "Work editor"
    );
    assert!(app.mount.texts[&app.id("nsh-process-label-notice")].is_empty());
    app.click("nsh-properties-close");
    assert!(app.has("nsh-process-list"));
    assert!(
        app.mount
            .texts
            .values()
            .any(|text| text.contains("Work editor") && text.contains("Focus")),
        "saved label is visible on the process row"
    );

    app.shortcut("Enter", false);
    assert_eq!(
        app.mount.texts[&app.id("nsh-properties-title")],
        "Work editor"
    );
    assert!(app.selected("nsh-process-label-highlight"));
    app.click("nsh-process-label-highlight");
    assert!(!app.selected("nsh-process-label-highlight"));
    app.click("nsh-process-label-highlight");
    assert!(app.selected("nsh-process-label-highlight"));

    app.click("nsh-process-label-clear");
    assert_eq!(app.mount.texts[&app.id("nsh-properties-title")], "zed");
    assert!(app.disabled("nsh-process-label-save"));
    assert!(app.disabled("nsh-process-label-clear"));
    assert!(!app.selected("nsh-process-label-highlight"));
    assert!(app.has("nsh-process-label-editor"));
    app.click("nsh-properties-close");
    assert!(app.has("nsh-process-list"));
}

#[test]
fn desktop_custom_label_editor_fits_the_narrow_inspector() {
    let mut app = Desktop::new(720.0, 480.0);
    app.shortcut("ArrowDown", false);
    app.shortcut("Enter", false);
    for name in [
        "nsh-process-label-editor",
        "nsh-process-label-alias",
        "nsh-process-label-category",
        "nsh-process-label-highlight",
        "nsh-process-label-save",
        "nsh-process-label-clear",
        "nsh-properties-close",
    ] {
        app.visible(name, 720.0, 480.0);
    }
    type_into(&mut app, "nsh-process-label-alias", "Narrow", 1);
    app.click("nsh-process-label-save");
    assert_eq!(app.mount.texts[&app.id("nsh-properties-title")], "Narrow");
    app.visible("nsh-inspector", 720.0, 480.0);
}
