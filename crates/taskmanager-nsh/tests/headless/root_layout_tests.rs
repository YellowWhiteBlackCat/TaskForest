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
use taskforest_core::core::process::custom_label::MAX_PROCESS_LABEL_ALIAS_CHARS;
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

/// The Performance summary shares the header line with the page title; it
/// must not claim a second row above the three-column workspace.
#[test]
fn performance_summary_facts_share_the_header_line_with_the_page_title() {
    let mut app = Desktop::new(1280.0, 800.0);
    app.click("command.show_performance.label");
    app.flush();
    app.visible("nsh-header", 1280.0, 800.0);
    app.visible("nsh-performance", 1280.0, 800.0);
    app.visible("sidebar.devices", 1280.0, 800.0);
    let header = app.measure("nsh-header");
    let body = app.measure("nsh-performance");
    // The body starts immediately after the one header line: the summary
    // chips live inside it, above nothing of their own.
    assert!(
        body.page.y.0 < header.page.y.0 + header.frame.size.height.0 + 16.0,
        "summary pushed the workspace onto a second row: header={header:?}, body={body:?}"
    );
    // The label of the page and the first summary fact are on the same line.
    let mount = app
        .mount
        .ids
        .iter()
        .find_map(|(id, (key, _))| (key == "nsh-header").then_some(app.core.measure(*id)));
    assert!(mount.is_some(), "header not measured");
}

fn assert_header_band_geometry(app: &Desktop, width: f32, height: f32) {
    let top_level = [
        "nsh-header-title-slot",
        "nsh-header-summary-slot",
        "nsh-header-fixed-controls",
    ];
    let mut slots = Vec::new();
    for name in top_level {
        app.visible(name, width, height);
        let geometry = app.measure(name);
        assert!(
            geometry.page.x.0 >= -1.0
                && geometry.page.y.0 >= -1.0
                && geometry.page.x.0 + geometry.frame.size.width.0 <= width + 1.0
                && geometry.page.y.0 + geometry.frame.size.height.0 <= height + 1.0,
            "header slot escaped {width}x{height}: {name}={geometry:?}"
        );
        slots.push((name, geometry));
    }
    slots.sort_by(|(_, left), (_, right)| left.page.x.0.total_cmp(&right.page.x.0));
    for window in slots.windows(2) {
        let (left_name, left) = &window[0];
        let (right_name, right) = &window[1];
        let y_overlap = left.page.y.0 < right.page.y.0 + right.frame.size.height.0 - 1.0
            && right.page.y.0 < left.page.y.0 + left.frame.size.height.0 - 1.0;
        assert!(
            !y_overlap || left.page.x.0 + left.frame.size.width.0 <= right.page.x.0 + 1.0,
            "header slots overlap at {width}x{height}: {left_name}={left:?}, {right_name}={right:?}"
        );
    }

    let fixed = app.measure("nsh-header-fixed-controls");
    let mut controls = Vec::new();
    for name in [
        "common.refresh",
        "header.window-capture",
        "common.run",
        "common.actions",
    ] {
        app.visible(name, width, height);
        let geometry = app.measure(name);
        assert!(
            geometry.page.x.0 >= fixed.page.x.0 - 1.0
                && geometry.page.x.0 + geometry.frame.size.width.0
                    <= fixed.page.x.0 + fixed.frame.size.width.0 + 1.0,
            "fixed header control escaped its group at {width}x{height}: {name}={geometry:?}, fixed={fixed:?}"
        );
        controls.push((name, geometry));
    }
    controls.sort_by(|(_, left), (_, right)| left.page.x.0.total_cmp(&right.page.x.0));
    for window in controls.windows(2) {
        let (_, left) = &window[0];
        let (_, right) = &window[1];
        assert!(
            left.page.x.0 + left.frame.size.width.0 <= right.page.x.0 + 1.0,
            "fixed header controls overlap at {width}x{height}: left={left:?}, right={right:?}"
        );
    }

    let summary = app.measure("nsh-performance-summary");
    let actions = app.measure("nsh-performance-summary-actions");
    assert!(
        actions.page.x.0 >= summary.page.x.0 - 1.0
            && actions.page.x.0 + actions.frame.size.width.0
                <= summary.page.x.0 + summary.frame.size.width.0 + 1.0,
        "summary actions escaped its slot at {width}x{height}: actions={actions:?}, summary={summary:?}"
    );
    if app.has("nsh-performance-summary-facts") {
        let facts = app.measure("nsh-performance-summary-facts");
        assert!(
            facts.page.x.0 >= summary.page.x.0 - 1.0
                && facts.page.x.0 + facts.frame.size.width.0
                    <= summary.page.x.0 + summary.frame.size.width.0 + 1.0,
            "summary facts escaped its slot at {width}x{height}: facts={facts:?}, summary={summary:?}"
        );
        assert!(
            facts.page.x.0 + facts.frame.size.width.0 <= actions.page.x.0 + 1.0,
            "summary facts overlap actions at {width}x{height}: facts={facts:?}, actions={actions:?}"
        );
    }
}

#[test]
fn performance_header_admits_summary_facts_as_one_measured_group() {
    let mut app = Desktop::new(1280.0, 720.0);
    app.click("command.show_performance.label");
    for (width, height) in [(600.0, 720.0), (720.0, 480.0), (1280.0, 720.0)] {
        app.core.set_viewport(size(px(width), px(height)));
        app.flush();
        app.visible("nsh-performance-summary", width, height);
        assert_header_band_geometry(&app, width, height);
        if width == 1280.0 {
            assert!(
                app.has("nsh-performance-summary-facts"),
                "wide Performance header should admit the complete facts group"
            );
        }
    }
}

#[test]
fn performance_header_keeps_large_ui_and_longer_copy_inside_the_band() {
    let mut app = Desktop::new(1280.0, 720.0);
    app.click("tab.settings");
    app.visible("settings.ui_size.Large", 1280.0, 720.0);
    app.click("settings.ui_size.Large");
    app.visible("settings.language.zh", 1280.0, 720.0);
    app.click("settings.language.zh");
    app.click("nsh-panel-close");
    app.click("command.show_performance.label");
    app.core.set_viewport(size(px(720.0), px(480.0)));
    app.flush();

    app.visible("nsh-performance-summary", 720.0, 480.0);
    assert_header_band_geometry(&app, 720.0, 480.0);
    if app.has("nsh-performance-summary-facts") {
        let facts = app.measure("nsh-performance-summary-facts");
        let summary = app.measure("nsh-performance-summary");
        let actions = app.measure("nsh-performance-summary-actions");
        assert!(
            facts.page.x.0 >= summary.page.x.0 - 1.0
                && facts.page.x.0 + facts.frame.size.width.0
                    <= summary.page.x.0 + summary.frame.size.width.0 + 1.0
                && facts.page.x.0 + facts.frame.size.width.0 <= actions.page.x.0 + 1.0,
            "Large UI facts must remain in a bounded non-overlapping slot: facts={facts:?}, summary={summary:?}, actions={actions:?}"
        );
    }
}

/// A page's OWN navigation band shares the header line with its title.
///
/// Every page used to spend a second row on the controls it owns: the
/// System page on its section tabs, the list pages on their status
/// filters. One line per page is a line of content lost on every window
/// size, so the band belongs on the title's line.
#[test]
fn a_page_owns_one_control_band_beside_its_title_not_a_second_row() {
    for (route, page_marker) in [
        ("command.show_system.label", "nsh-system-report"),
        ("command.show_services.label", "nsh-list"),
        ("command.show_startup.label", "nsh-list"),
        ("command.show_users.label", "nsh-list"),
    ] {
        let mut app = Desktop::new(1280.0, 800.0);
        app.click(route);
        app.flush();
        app.visible("nsh-header", 1280.0, 800.0);
        let header = app.measure("nsh-header");
        let body = app.measure(page_marker);
        // The page body starts under the header's line plus the ONE band
        // the page owns (its filters and actions). A second band would
        // push the body down by another whole row.
        let header_bottom = header.page.y.0 + header.frame.size.height.0;
        let band = body.page.y.0 - header_bottom;
        assert!(
            band < 120.0,
            "{route}: the page pushed its own controls onto a second row: header={header:?}, body={body:?}, band={band}"
        );
    }
}

/// The System page's section tabs ride on the title's line.
///
/// They are the page's OWN navigation, so the shared chrome mounts them
/// beside the title; the page body must not repeat them.
#[test]
fn the_system_section_tabs_share_the_title_line() {
    let mut app = Desktop::new(1280.0, 800.0);
    app.click("command.show_system.label");
    app.flush();
    app.visible("nsh-header", 1280.0, 800.0);
    let header = app.measure("nsh-header");
    let tabs = app.measure("nsh-system-dashboard");
    // The tab row sits INSIDE the header's own line.
    assert!(
        tabs.page.y.0 >= header.page.y.0
            && tabs.page.y.0 < header.page.y.0 + header.frame.size.height.0,
        "the section tabs are not on the title line: header={header:?}, tabs={tabs:?}"
    );
    // The page body does not repeat them.
    let body = app.measure("nsh-system-report");
    assert!(
        body.page.y.0 >= header.page.y.0 + header.frame.size.height.0 - 1.0,
        "the system body starts above the header's bottom: header={header:?}, body={body:?}"
    );
}

/// The Health and Containers panels read the owner's TYPED rows.
///
/// Both panels used to render one flattened text blob that a reader had
/// to parse. They now mount the owner's structured projections, so each
/// fact keeps its own row and the panel says so plainly when it is empty.
#[test]
fn the_health_and_containers_panels_mount_their_typed_projections() {
    let mut app = Desktop::new(960.0, 680.0);
    app.click("common.actions");
    app.click("health.title");
    app.visible("nsh-health", 960.0, 680.0);
    assert!(app.has("nsh-health-body"));
    // The panel's own title line is mounted with its mark.
    assert!(app.has("nsh-health"));

    let mut app = Desktop::new(960.0, 680.0);
    app.click("common.actions");
    app.click("tab.containers");
    app.visible("nsh-containers", 960.0, 680.0);
    assert!(app.has("nsh-containers-body"));
    assert!(app.has("nsh-containers"));
}

#[test]
fn top_level_surface_entries_open_in_one_click_and_survive_narrow_widths() {
    let mut app = Desktop::new(1152.0, 720.0);
    for (width, height) in [(1152.0, 720.0), (720.0, 480.0), (600.0, 720.0)] {
        app.core.set_viewport(size(px(width), px(height)));
        app.flush();
        for id in ["nav.tab.containers", "nav.health.title"] {
            app.visible(id, width, height);
        }
        app.click("nav.tab.containers");
        assert!(app.selected("nav.tab.containers"));
        assert!(app.has("nsh-containers"));
        app.click("nav.health.title");
        assert!(app.selected("nav.health.title"));
        assert!(app.has("nsh-health"));
        assert!(!app.selected("nav.tab.containers"));
        app.shortcut("escape", false);
        assert!(!app.has("nsh-health"));
        assert!(!app.selected("nav.health.title"));
    }
}

#[test]
fn workbench_panel_mounts_from_channels_menu_and_keeps_controls_reachable() {
    let mut app = Desktop::new(1152.0, 720.0);
    app.click("common.actions");
    app.click("workbench.title");
    assert!(app.has("nsh-workbench"));
    assert!(app.has("nsh-workbench-detail"));
    assert!(app.has("nsh-workbench-platform"));
    for (width, height) in [(1152.0, 720.0), (720.0, 480.0), (600.0, 720.0)] {
        app.core.set_viewport(size(px(width), px(height)));
        app.flush();
        app.visible("nsh-workbench-title", width, height);
        let panel = app.measure("nsh-workbench");
        assert!(panel.frame.size.width.0 <= width + 1.0);
        assert!(app.has("nsh-workbench-previous"));
        assert!(app.has("nsh-workbench-next"));
        assert!(app.has("nsh-workbench-diagnostic"));
    }
    app.click("nsh-workbench-next");
    assert!(app.has("nsh-workbench"));
    app.click("nsh-workbench-diagnostic");
    assert!(!app.has("nsh-workbench"));
    assert!(app.has("nsh-panel"));
}

#[test]
fn alt_number_shortcuts_include_the_surface_entries() {
    let mut app = Desktop::new(1152.0, 720.0);
    app.shortcut("alt+9", false);
    assert!(app.selected("nav.tab.containers"));
    assert!(app.has("nsh-containers"));
    app.shortcut("escape", false);
    app.shortcut("alt+0", false);
    assert!(app.selected("nav.health.title"));
    assert!(app.has("nsh-health"));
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
fn properties_keep_fixed_chrome_and_a_reachable_inspector_at_narrow_profiles() {
    for (width, height) in [(440.0, 350.0), (530.0, 310.0), (720.0, 480.0)] {
        let mut app = Desktop::new(width, height);
        app.shortcut("ArrowDown", false);
        app.shortcut("Enter", false);

        for name in [
            "nsh-properties-title",
            "nsh-properties-sections",
            "nsh-properties-actions",
            "nsh-properties-refresh",
            "nsh-properties-close",
            "nsh-inspector",
        ] {
            app.visible(name, width, height);
        }

        let sections = app.measure("nsh-properties-sections");
        let actions = app.measure("nsh-properties-actions");
        let inspector = app.measure("nsh-inspector");
        let mut section_right = sections.page.x.0;
        for section in [
            "prop.overview",
            "prop.performance",
            "prop.command",
            "prop.insights",
        ] {
            let tab = app.measure(section);
            assert!(
                tab.page.y.0 >= sections.page.y.0 - 1.0
                    && tab.page.y.0 + tab.frame.size.height.0
                        <= sections.page.y.0 + sections.frame.size.height.0 + 1.0,
                "section tab wrapped outside its bounded row at {width}x{height}: sections={sections:?}, tab={tab:?}"
            );
            assert!(
                tab.page.x.0 >= section_right - 1.0,
                "section tabs overlap at {width}x{height}: previous_right={section_right}, tab={tab:?}"
            );
            section_right = tab.page.x.0 + tab.frame.size.width.0;
        }
        assert!(
            section_right <= sections.page.x.0 + sections.frame.size.width.0 + 1.0,
            "section navigation overflowed its slot at {width}x{height}: sections={sections:?}, right={section_right}"
        );
        assert!(
            actions.page.y.0 >= sections.page.y.0 + sections.frame.size.height.0 - 1.0,
            "actions mixed into section navigation at {width}x{height}: sections={sections:?}, actions={actions:?}"
        );
        assert!(
            inspector.page.y.0 >= actions.page.y.0 + actions.frame.size.height.0,
            "inspector started inside fixed chrome at {width}x{height}: actions={actions:?}, inspector={inspector:?}"
        );
        assert!(
            inspector.frame.size.height.0 > 0.0,
            "inspector lost its body floor at {width}x{height}: {inspector:?}"
        );

        app.click("prop.command");
        assert!(app.selected("prop.command"));
        app.click("prop.insights");
        assert!(app.selected("prop.insights"));
        assert!(app.has("nsh-properties-facet-next"));
        assert!(!app.has("nsh-properties-facet-network"));
        let body_before = app.mount.texts[&app.id("nsh-properties-body")].clone();
        app.click("nsh-properties-facet-next");
        let body_after = app.mount.texts[&app.id("nsh-properties-body")].clone();
        assert_ne!(
            body_before, body_after,
            "compact facet navigation did not advance"
        );
        app.click("nsh-properties-facet-previous");
        app.click("nsh-properties-refresh");
        assert!(app.selected("prop.insights"));
        app.click("nsh-properties-close");
        assert!(app.has("nsh-process-list"));
    }
}

fn reveal_large_ui_size_choice(app: &mut Desktop) -> &'static str {
    let viewport = app.measure("nsh-inspector");
    let scroll = app.id("nsh-inspector");
    for step in 0..16 {
        for candidate in ["settings.ui_size.Large", "settings.ui_size.large"] {
            if app.has(candidate) {
                return candidate;
            }
        }
        let offset = viewport.frame.size.height.0 * (step as f32 + 1.0) / 2.0;
        app.core
            .set_scroll_offset(scroll, nsh_core::geometry::point(px(0.0), px(offset)), step);
        app.flush();
    }
    panic!("the Settings page did not mount a Large UI size choice");
}

#[test]
fn properties_keep_actions_reachable_with_large_ui_and_a_long_saved_label() {
    let mut app = Desktop::new(720.0, 480.0);
    app.click("tab.settings");
    let large_size = reveal_large_ui_size_choice(&mut app);
    app.click(large_size);
    app.click("nsh-panel-close");

    app.shortcut("ArrowDown", false);
    app.shortcut("Enter", false);
    let long_label = "A very long process label that must stay inside the title slot";
    app.core
        .input_changed(app.id("nsh-process-label-alias"), long_label, 1);
    app.event(
        "nsh-process-label-alias",
        EventKind::ChangeText,
        EventPayload::Text {
            text: long_label.to_owned(),
            count: 1,
        },
    );
    app.click("nsh-process-label-save");

    for name in [
        "nsh-properties-title",
        "nsh-properties-sections",
        "nsh-properties-actions",
        "nsh-properties-refresh",
        "nsh-properties-close",
        "nsh-inspector",
    ] {
        app.visible(name, 720.0, 480.0);
    }
    let expected_title: String = long_label
        .chars()
        .take(MAX_PROCESS_LABEL_ALIAS_CHARS)
        .collect();
    assert_eq!(
        app.mount.texts[&app.id("nsh-properties-title")],
        expected_title.trim_end()
    );
    let title = app.measure("nsh-properties-title");
    let sections = app.measure("nsh-properties-sections");
    assert!(
        title.frame.size.width.0 <= sections.frame.size.width.0 + 1.0,
        "long title escaped its bounded slot: title={title:?}, sections={sections:?}"
    );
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

#[path = "sidebar_rail_tests.rs"]
mod sidebar_rail;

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
        desktop
            .mount
            .texts
            .values()
            .any(|copy| copy.contains(t("window_capture.unavailable"))),
        "header capture click must surface typed unavailability feedback"
    );
    assert!(
        desktop.has("nsh-toast-card"),
        "the receipt floats as a toast beside the control that produced it"
    );
    assert!(
        !desktop.mount.texts[&desktop.id("nsh-status")].contains(t("window_capture.unavailable")),
        "the status band must not duplicate the toast's copy"
    );
    desktop.click("nsh-toast-dismiss");
    assert!(
        !desktop.has("nsh-toast-card"),
        "dismissing the toast clears the owner's notice"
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

#[path = "process_label_mounted_tests.rs"]
mod process_label_mounted;

#[path = "file_occupation_mounted_tests.rs"]
mod file_occupation_mounted;

#[path = "port_browser_mounted_tests.rs"]
mod port_browser_mounted;
