// test-intent: behavior
//! Exercise the production NSH root, not a second layout or a snapshot
//! renderer. A small mount host applies the same commit/event boundary as
//! the desktop engine. ApproxTextEngine keeps the tests display-independent.

use std::collections::HashMap;
use std::sync::Arc;

use nsh_core::element::{Environment, JsEvent, Root};
use nsh_core::geometry::{px, size};
use nsh_core::keymap::{KeyMatch, Keymap, Keystroke};
use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, KeyEvent, Measurement, MountItem, NodeId,
    PayloadValue, PressEvent, ROOT_ID,
};
use taskmanager_application::AppPage;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::theme_binding;
use taskmanager_ui_contract::page_descriptors;

#[derive(Default)]
struct Mount {
    ids: HashMap<NodeId, (String, bool)>,
    checked: HashMap<NodeId, nsh_core::Checked>,
    disabled: HashMap<NodeId, bool>,
    prompts: HashMap<NodeId, String>,
    texts: HashMap<NodeId, String>,
    keymap: Arc<Keymap>,
}

struct Desktop {
    core: Core<ApproxTextEngine>,
    mount: Mount,
}

impl Desktop {
    fn new(width: f32, height: f32) -> Self {
        let window = size(px(width), px(height));
        let mut core = Core::new(ApproxTextEngine, window);
        core.set_components(nsh_base::registry());
        core.set_environment(Environment {
            window,
            // Core's test default is iOS. The GPUI host sets desktop
            // conventions (mod+f means Ctrl+F on Linux).
            os: nsh_core::platform::Os::Linux,
            idiom: nsh_core::platform::Idiom::Desktop,
            ..Environment::default()
        });
        let root = Root::new::<super::TaskForestRoot>(|| super::DesktopProps { demo: true.into() })
            .tokens(theme_binding::tokens());
        core.mount_root(&root);
        let mut app = Self {
            core,
            mount: Mount::default(),
        };
        app.flush();
        app
    }

    fn flush(&mut self) {
        // Layout callbacks may resize chart or list content, so run the
        // engine until quiescent and fail on a feedback loop.
        for _ in 0..16 {
            if let Some(batch) = self.core.commit() {
                for item in batch.items {
                    match item {
                        MountItem::ViewProps { id, props } => {
                            if let Some(checked) = props.accessibility.state.checked {
                                self.mount.checked.insert(id, checked);
                            } else {
                                self.mount.checked.remove(&id);
                            }
                            self.mount
                                .disabled
                                .insert(id, props.accessibility.state.disabled);
                            if let Some(name) = &props.test_id {
                                self.mount.ids.insert(
                                    id,
                                    (name.to_string(), props.accessibility.state.selected),
                                );
                            } else {
                                self.mount.ids.remove(&id);
                            }
                        }
                        MountItem::Input { id, config } => {
                            self.mount.prompts.insert(id, config.placeholder);
                        }
                        MountItem::Text { id, text, .. } => {
                            self.mount.texts.insert(id, text.text.clone());
                        }
                        MountItem::Keymap(keymap) => self.mount.keymap = keymap,
                        MountItem::Delete { id } => {
                            self.mount.ids.remove(&id);
                            self.mount.checked.remove(&id);
                            self.mount.disabled.remove(&id);
                            self.mount.prompts.remove(&id);
                            self.mount.texts.remove(&id);
                        }
                        _ => {}
                    }
                }
            }
            let mut events = Vec::new();
            self.core.take_events(&mut events);
            if events.is_empty() {
                return;
            }
            for event in events {
                match event {
                    JsEvent::Event(id, kind, payload) => {
                        self.core.component_event(id, kind, &payload);
                    }
                    JsEvent::LayoutListener {
                        host,
                        id,
                        listener,
                        frame,
                    } => {
                        self.core.component_layout(host, id, &listener, frame);
                    }
                    _ => {}
                }
            }
        }
        panic!("NSH layout did not settle");
    }

    fn has(&self, name: &str) -> bool {
        self.mount.ids.values().any(|(key, _)| key == name)
    }

    fn id(&self, name: &str) -> NodeId {
        let mut matching = self
            .mount
            .ids
            .iter()
            .filter_map(|(id, (key, _))| (key == name).then_some(*id));
        let id = matching
            .next()
            .unwrap_or_else(|| panic!("missing {name}: {:?}", self.mount.ids));
        assert!(matching.next().is_none(), "duplicate {name}");
        id
    }

    fn selected(&self, name: &str) -> bool {
        self.mount.ids[&self.id(name)].1
    }

    /// Whether the mounted control is disabled (no press reaches it).
    fn disabled(&self, name: &str) -> bool {
        self.mount
            .disabled
            .get(&self.id(name))
            .copied()
            .unwrap_or(false)
    }

    fn event(&mut self, name: &str, kind: EventKind, payload: EventPayload) {
        assert!(
            self.core.component_event(self.id(name), kind, &payload),
            "{name} did not take {kind:?}"
        );
        self.flush();
    }

    fn click(&mut self, name: &str) {
        self.event(
            name,
            EventKind::Press,
            EventPayload::Press(PressEvent::default()),
        );
    }

    fn raw_key(&mut self, name: &'static str) {
        let mut key = KeyEvent::default();
        key.key = name.into();
        self.event("nsh-root", EventKind::KeyDown, EventPayload::Key(key));
    }

    fn lookup(&self, stroke: &str, editing: bool) -> KeyMatch {
        self.mount.keymap.find(
            Keystroke::parse_with(stroke, false).expect("known stroke"),
            editing,
            false,
        )
    }

    fn shortcut(&mut self, stroke: &str, editing: bool) {
        let KeyMatch::Fire(id) = self.lookup(stroke, editing) else {
            panic!("no matching NSH binding for {stroke}");
        };
        assert!(self.core.component_event(
            ROOT_ID,
            EventKind::KeyCommand,
            &EventPayload::Value(PayloadValue::Number(f64::from(id)))
        ));
        self.flush();
    }

    fn edit(&mut self, value: &str, count: u32) {
        self.core.input_changed(self.id("nsh-search"), value, count);
        self.event(
            "nsh-search",
            EventKind::ChangeText,
            EventPayload::Text {
                text: value.to_owned(),
                count,
            },
        );
    }

    fn composition(&mut self, name: &str, composing: bool) {
        self.event(
            name,
            EventKind::CompositionChange,
            EventPayload::Map(vec![
                ("composing", PayloadValue::Bool(composing)),
                (
                    "text",
                    PayloadValue::Str(if composing {
                        "候".to_owned()
                    } else {
                        String::new()
                    }),
                ),
            ]),
        );
    }

    fn measure(&self, name: &str) -> Measurement {
        self.core
            .measure(self.id(name))
            .unwrap_or_else(|| panic!("not mounted: {name}"))
    }

    fn visible(&self, name: &str, width: f32, height: f32) {
        let m = self.measure(name);
        let bounds = m.frame.size;
        assert!(
            bounds.width.0 > 0.0
                && bounds.height.0 > 0.0
                && m.page.x.0 >= 0.0
                && m.page.y.0 >= 0.0
                && m.page.x.0 + bounds.width.0 <= width + 1.0
                && m.page.y.0 + bounds.height.0 <= height + 1.0,
            "{name} clipped in {width}x{height}: {m:?}"
        );
    }
}

#[test]
fn mounted_routes_keep_navigation_content_and_status_visible_across_resize() {
    let mut app = Desktop::new(1180.0, 780.0);
    for (width, height) in [
        (1180.0, 780.0),
        (720.0, 480.0),
        (600.0, 720.0),
        (1880.0, 480.0),
        (1280.0, 720.0),
    ] {
        app.core.set_viewport(size(px(width), px(height)));
        app.flush();
        app.visible("nsh-navigation", width, height);
        for name in ["chrome.toggle_orientation", "tab.alerts", "tab.settings"] {
            app.visible(name, width, height);
        }
        for item in page_descriptors() {
            let label = item.command.label_key();
            app.visible(label, width, height);
            app.click(label);
            assert!(app.selected(label), "unselected route: {label}");
            for name in [
                "nsh-header",
                "nsh-content",
                "nsh-status",
                "common.refresh",
                "header.window-capture",
                "common.run",
                "common.actions",
            ] {
                app.visible(name, width, height);
            }
            let header = app.measure("nsh-header");
            let body = app.measure("nsh-content");
            let status = app.measure("nsh-status");
            assert!(body.page.y.0 >= header.page.y.0 + header.frame.size.height.0);
            assert!(status.page.y.0 >= body.page.y.0 + body.frame.size.height.0);
            let viewport = match item.page {
                AppPage::Applications => "nsh-process-list",
                AppPage::Performance => "nsh-performance",
                AppPage::System => "nsh-system-report",
                AppPage::AppHistory => "nsh-history-page",
                _ => "nsh-list",
            };
            app.visible(viewport, width, height);
            let geometry = app.measure(viewport);
            assert!(
                geometry.frame.size.height.0 >= 70.0,
                "collapsed {:?} ({viewport}) at {width}x{height}: viewport={geometry:?}, body={body:?}, header={header:?}",
                item.page
            );
            if item.page == AppPage::Performance {
                app.visible("nsh-chart-headline", width, height);
                assert_ne!(app.has("nsh-device-strip"), app.has("nsh-device-sidebar"));
                app.click("sidebar.devices");
                app.visible("nsh-device-inventory", width, height);
                assert!(!app.has("nsh-chart-headline"));
                app.click("sidebar.devices");
                app.visible("nsh-chart-headline", width, height);
            }
            let prompt = match item.page {
                AppPage::Applications => Some("search.processes"),
                AppPage::Services => Some("search.services"),
                AppPage::Startup => Some("search.startup"),
                _ => None,
            };
            assert_eq!(app.has("nsh-search"), prompt.is_some());
            if let Some(prompt) = prompt {
                app.visible("nsh-search", width, height);
                assert_eq!(app.mount.prompts[&app.id("nsh-search")], t(prompt));
            }
        }
    }
}

#[test]
fn mounted_commands_reach_panels_without_stacking_a_second_page() {
    let mut app = Desktop::new(720.0, 480.0);
    app.click("common.actions");
    assert!(!app.has("nsh-process-list"));
    app.visible("settings.keyboard", 720.0, 480.0);
    app.click("settings.keyboard");
    assert!(!app.has("nsh-workspace"));
    app.visible("nsh-inspector", 720.0, 480.0);
    app.visible("nsh-panel-close", 720.0, 480.0);
    app.click("nsh-panel-close");
    assert!(app.has("nsh-process-list"));
    app.click("tab.settings");
    app.visible("nsh-inspector", 720.0, 480.0);
    app.shortcut("escape", false);
    app.click("common.run");
    app.composition("nsh-run-draft", true);
    assert!(!app.lookup("escape", true).consumed());
    app.raw_key("Escape");
    assert!(app.has("nsh-panel"));
    app.composition("nsh-run-draft", false);
    app.shortcut("escape", true);
    assert!(app.has("nsh-process-list"));
}

#[test]
fn mounted_search_ime_chords_and_confirmation_keep_their_input_scope() {
    let mut app = Desktop::new(720.0, 480.0);
    app.shortcut("ctrl+f", false);
    app.event("nsh-search", EventKind::Focus, EventPayload::None);
    app.composition("nsh-search", true);
    assert!(!app.lookup("escape", true).consumed());
    app.raw_key("Delete");
    assert!(!app.has("nsh-confirmation"));
    app.composition("nsh-search", false);
    app.edit("根本不匹配", 1);
    assert!(
        app.mount
            .texts
            .values()
            .any(|s| s.contains(t("empty.no_processes_match_query")))
    );
    app.shortcut("alt+3", true);
    assert!(app.selected("command.show_services.label"));
    assert_eq!(
        app.mount.prompts[&app.id("nsh-search")],
        t("search.services")
    );
    app.shortcut("alt+2", false);
    assert!(
        app.mount
            .texts
            .values()
            .any(|s| s.contains(t("empty.no_processes_match_query")))
    );
    app.event("nsh-search", EventKind::Focus, EventPayload::None);
    app.edit("", 2);
    app.shortcut("escape", true);
    app.shortcut("ArrowDown", false);
    app.shortcut("shift+f10", false);
    app.visible("nsh-process-details", 720.0, 480.0);
    app.shortcut("escape", false);
    assert!(!app.has("nsh-process-details"));
    app.shortcut("Delete", false);
    assert!(!app.has("nsh-workspace"));
    app.visible("nsh-confirm", 720.0, 480.0);
    app.visible("nsh-cancel", 720.0, 480.0);
    app.raw_key("Enter");
    assert!(app.has("nsh-confirmation"));
    app.shortcut("escape", false);
    assert!(app.has("nsh-process-list"));
    app.raw_key("Delete");
    app.click("nsh-cancel");
    assert!(app.has("nsh-process-list"));
    for (i, item) in page_descriptors().iter().enumerate() {
        app.shortcut(&format!("alt+{}", i + 1), false);
        assert!(app.selected(item.command.label_key()));
    }
}

#[test]
fn properties_are_keyboard_accessible_and_each_owner_section_is_selectable() {
    use taskmanager_application::ProcessDetailsSection;
    use taskmanager_application::i18n::process_details_section_label;
    let mut app = Desktop::new(720.0, 480.0);
    app.shortcut("ArrowDown", false);
    app.shortcut("Enter", false);
    assert!(!app.has("nsh-process-list"));
    app.visible("nsh-properties-title", 720.0, 480.0);
    for section in ProcessDetailsSection::ALL {
        let key = section.i18n_key();
        app.visible(key, 720.0, 480.0);
        app.click(key);
        assert!(app.selected(key));
        assert!(
            app.mount
                .texts
                .values()
                .any(|text| text == process_details_section_label(section))
        );
        if section == ProcessDetailsSection::Command {
            assert!(
                app.mount.texts[&app.id("nsh-properties-body")].contains(t("prop.command_line"))
            );
        }
    }
    app.visible("nsh-properties-close", 720.0, 480.0);
    app.click("nsh-properties-close");
    assert!(app.has("nsh-process-list"));
}

#[test]
fn inventory_filters_cannot_leave_an_action_on_a_vanished_target() {
    let mut app = Desktop::new(720.0, 480.0);
    for (route, action) in [
        ("command.show_services.label", "dialog.service_details"),
        ("command.show_startup.label", "nsh-startup-disable"),
    ] {
        app.click(route);
        app.click("nsh-item-0");
        assert!(app.selected("nsh-item-0"));
        assert!(app.has(action));
        assert!(!app.disabled(action));
        app.event("nsh-search", EventKind::Focus, EventPayload::None);
        app.edit("no-matching-entry-12345", 1);
        // The action bar keeps its slots mounted while the filtered list is
        // empty (GPUI parity), but a vanished target leaves every one of
        // them inert: no press can reach a row that is no longer painted.
        assert!(app.has(action));
        assert!(app.disabled(action));
        assert!(!app.has("nsh-item-0"));
        app.visible("nsh-list", 720.0, 480.0);
        app.edit("", 2);
        app.shortcut("escape", true);
        app.shortcut("Home", false);
        assert!(app.selected("nsh-item-0"));
        assert!(app.has(action));
        assert!(!app.disabled(action));
        if route == "command.show_services.label" {
            app.click(action);
            app.visible("nsh-inspector", 720.0, 480.0);
            app.shortcut("escape", false);
        }
    }
}

#[path = "root_process_table_tests.rs"]
mod process_table;

#[path = "charts_mounted_tests.rs"]
mod charts;

#[test]
fn shared_navigation_reorients_in_place_and_keeps_confirmation_controls_visible() {
    let mut app = Desktop::new(1180.0, 780.0);
    let wide = app.measure("nsh-navigation");
    assert!(wide.frame.size.width.0 > wide.frame.size.height.0);
    let table = app.id("nsh-process-list");
    let editor = app.id("nsh-search");
    let page = app.measure("nsh-page");
    assert!(page.page.y.0 > wide.page.y.0);
    app.click("chrome.toggle_orientation");
    let rail = app.measure("nsh-navigation");
    assert!(rail.frame.size.height.0 > rail.frame.size.width.0);
    assert!(app.measure("nsh-page").page.x.0 >= rail.frame.size.width.0);
    assert_eq!(app.id("nsh-process-list"), table);
    assert_eq!(app.id("nsh-search"), editor);
    app.core.set_viewport(size(px(600.0), px(480.0)));
    app.flush();
    assert!(app.measure("nsh-navigation").frame.size.width.0 < rail.frame.size.width.0);
    app.visible("tab.settings", 600.0, 480.0);
    app.visible("chrome.toggle_orientation", 600.0, 480.0);
    app.click("chrome.toggle_orientation");

    app.shortcut("Home", false);
    app.shortcut("ArrowDown", false);
    app.shortcut("Delete", false);
    assert!(!app.has("nsh-navigation"));
    assert!(!app.has("nsh-search"));
    app.core.set_viewport(size(px(530.0), px(310.0)));
    app.flush();
    for name in [
        "nsh-confirm-title",
        "nsh-confirm-body",
        "nsh-cancel",
        "nsh-confirm",
    ] {
        app.visible(name, 530.0, 310.0);
    }
    assert!(app.measure("nsh-cancel").page.x.0 < app.measure("nsh-confirm").page.x.0);
    app.click("nsh-cancel");
    app.visible("nsh-status", 530.0, 310.0);
    assert!(app.has("nsh-process-list"));
}

#[test]
fn desktop_mount_reaches_shared_history_header_windows_and_disabled_state() {
    let mut desktop = Desktop::new(720.0, 480.0);
    desktop.shortcut("alt+7", false);
    desktop.visible("nsh-history-page", 720.0, 480.0);
    assert!(
        desktop
            .mount
            .texts
            .values()
            .any(|copy| copy.contains(t("history.application.disabled")))
    );
    assert!(desktop.has("nsh-history-refresh"));
    assert!(desktop.has("perf.replay.window.7d"));
    assert!(!desktop.has("nsh-list"));

    desktop.click("header.window-capture");
    assert!(
        desktop.mount.texts[&desktop.id("nsh-status")].contains(t("window_capture.unavailable")),
        "header capture click must surface typed unavailability feedback in nsh-status"
    );
}

#[path = "root_service_tests.rs"]
mod services;

#[path = "settings_mounted_tests.rs"]
mod settings_mounted;

#[path = "system_mounted_tests.rs"]
mod system_mounted;

#[path = "root_inventory_tests.rs"]
mod inventory_tables;

#[path = "global_mounted_tests.rs"]
mod global_mounted;

#[path = "columns_picker_mounted_tests.rs"]
mod columns_picker;

#[path = "event_center_mounted_tests.rs"]
mod event_center_mounted;

#[path = "saved_views_mounted_tests.rs"]
mod saved_views_mounted;
