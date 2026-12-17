// test-intent: behavior
//! Drive real Settings components inside the desktop inspector.

use nsh_core::geometry::point;
use taskmanager_application::i18n::Language;
use taskmanager_theme::Skin;

use super::{Desktop, px, size, t};

/// Report a real scroll position to the Core and measure that the control
/// can be reached inside the inspector without moving the modal chrome.
pub(super) fn reveal(app: &mut Desktop, control: &str) {
    let viewport = app.measure("nsh-inspector");
    let scroll = app.id("nsh-inspector");
    let mut offset = 0.0;
    // The platform may defer mounting clipped descendants. Walk the native
    // viewport rather than addressing a control that isn't on screen yet.
    for step in 0..16 {
        if app.has(control) {
            let row = app.measure(control);
            if row.page.y.0 >= viewport.page.y.0 - 1.0
                && row.page.y.0 + row.frame.size.height.0
                    <= viewport.page.y.0 + viewport.frame.size.height.0 + 1.0
            {
                return;
            }
        }
        offset += viewport.frame.size.height.0 / 2.0;
        app.core
            .set_scroll_offset(scroll, point(px(0.0), px(offset)), step);
        app.flush();
    }
    panic!("{control} is not reachable in the shared scroll owner: {viewport:?}");
}

#[test]
fn desktop_settings_apply_real_controls_and_keep_the_inspector_scrollable() {
    let mut app = Desktop::new(1180.0, 780.0);
    app.click("tab.settings");
    app.visible("nsh-settings-title", 1180.0, 780.0);
    assert!(!app.has("nsh-workspace"));
    let lookup = |skin: Skin| format!("settings.skin.{}", skin.config_token());
    let original = Skin::ALL
        .into_iter()
        .find(|&skin| app.selected(&lookup(skin)))
        .expect("owner default skin");
    let alternate = Skin::ALL
        .into_iter()
        .find(|&skin| skin != original)
        .expect("other owner skin");
    app.visible(&lookup(alternate), 1180.0, 780.0);
    app.click(&lookup(alternate));
    assert!(app.selected(&lookup(alternate)));
    assert!(!app.selected(&lookup(original)));

    let toggle = app.id("settings.high_contrast");
    let old = app.mount.checked[&toggle];
    app.click("settings.high_contrast");
    assert_ne!(app.mount.checked[&toggle], old);
    assert_eq!(
        app.id("settings.high_contrast"),
        toggle,
        "changing a preference did not remount its focus target"
    );

    // GPUI's desktop Settings exposes the persisted graph-motion preference as
    // a real control.  The terminal keeps the same row honest as unavailable,
    // but the point host must not regress to that placeholder.
    reveal(&mut app, "settings.sliding_graphs");
    let sliding = app.id("settings.sliding_graphs");
    let sliding_before = app.mount.checked[&sliding];
    app.click("settings.sliding_graphs");
    assert_ne!(
        app.mount.checked[&sliding],
        sliding_before,
        "desktop Settings must bind the shared sliding-graphs owner axis"
    );

    let current_lang = Language::ALL
        .into_iter()
        .find(|lang| app.selected(&format!("settings.language.{}", lang.code())))
        .expect("initial language");
    let other = Language::ALL
        .into_iter()
        .find(|l| *l != current_lang)
        .expect("other locale");
    app.click(&format!("settings.language.{}", other.code()));
    assert_eq!(
        app.mount.texts[&app.id("nsh-settings-title")],
        t("tab.settings")
    );
    assert!(app.selected(&format!("settings.language.{}", other.code())));
    app.click(&format!("settings.language.{}", current_lang.code()));

    app.core.set_viewport(size(px(720.0), px(480.0)));
    app.flush();
    reveal(&mut app, "settings.refresh_interval.500");
    app.click("settings.refresh_interval.500");
    assert!(app.selected("settings.refresh_interval.500"));
    let value = &app.mount.texts[&app.id("nsh-settings-refresh-value")];
    assert!(value.contains("500 ms"), "{value}");
    app.visible("nsh-panel-close", 720.0, 480.0);
    app.shortcut("escape", false);
    assert!(app.has("nsh-navigation"));
    app.click("tab.settings");
    assert!(app.selected(&lookup(alternate)));
    reveal(&mut app, "settings.refresh_interval.500");
    assert!(app.selected("settings.refresh_interval.500"));
    app.click("nsh-panel-close");
}
