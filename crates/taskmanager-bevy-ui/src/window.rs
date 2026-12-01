//! The window composition: bsn! app shell + dynamic observers.
//!
//! **bsn! idiom reference for this crate** (docs/BEVY_UI_FRONTEND.md: static
//! structure composes declaratively, dynamic state binds via observers):
//!
//! - static trees are one [`bsn!`] invocation per named scene function;
//!   children nest either as parenthesized entity entries (`( Text(…)
//!   TextRole(Role::Body) )`) or as one expression item per dynamic fan-out
//!   (`{ vec_of_scenes() }`);
//! - marker values ride the same declarative shape — `TextRole(Role::Caption)`
//!   seeds the template then patches the value, so no post-spawn fixups;
//! - dynamic values in field position are plain expressions but
//!   method-call-looking values (`x.clone()`) must be braced (`{ x.clone() }`)
//!   — the macro's loose value parser only accepts calls without receivers
//!   bare;
//! - what changes at runtime NEVER rebuilds the tree: the summary line is
//!   rewritten by the [`CapabilitySummaryChanged`] observer, text styling is
//!   stamped by the [`On<Add<TextRole>>`](style_text_role) observer, and
//!   page content is remounted by the route observers in [`crate::app`].
//!
//! The frontend plugin below owns only the app shell, route, observers, and
//! page scene. The window launcher owns Bevy's `DefaultPlugins`; headless
//! tests add the explicit headless infrastructure composition. Keeping those two
//! compositions separate is important in Bevy 0.20 because `AssetPlugin`,
//! `ScenePlugin`, and input plugins are singleton infrastructure.

use std::process::ExitCode;
use std::time::Duration;

use bevy::DefaultPlugins;
use bevy::app::{App, AppExit, Plugin, PluginGroup, PostStartup, PostUpdate, PreUpdate, Startup};
use bevy::asset::{Assets, Handle};
use bevy::camera::ClearColor;
use bevy::ecs::change_detection::DetectChanges;
use bevy::ecs::component::Component;
use bevy::ecs::lifecycle::Add;
use bevy::ecs::message::MessageWriter;
use bevy::ecs::observer::On;
use bevy::ecs::query::{Changed, Has, Or, With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Commands, NonSend, Query, Res, ResMut};
use bevy::image::Image;
use bevy::picking::hover::PickingInteraction;
use bevy::scene::CommandsSceneExt;
use bevy::text::{
    Font, FontFeatureTag, FontFeatures, FontSmoothing, FontSource, TextColor, TextFont,
};
use bevy::ui::Pressed;
use bevy::ui::prelude::{BackgroundColor, EmSize, Node, RemSize};
use bevy::ui::widget::Text;
use bevy::window::{PresentMode, PrimaryWindow, RequestRedraw, Window, WindowPlugin};
use bevy::winit::WinitSettings;
use taskforest_ipc::SubscriptionMask;
use taskmanager_app_host::NativeAppHost;
use zhuge_ui_kit_bevy::frame_capture::install_sync_frame_capture;
use zhuge_ui_kit_bevy::frame_timing::install_bevy_frame_timing;

pub(crate) mod backdrop_capture;
pub(crate) use backdrop_capture::{BackdropCaptureTarget, BackdropChainTarget, BackdropRevision};
mod capture_marker;
mod capture_marker_cores;
mod capture_marker_health;
mod capture_marker_interactive;
mod capture_marker_optical;
mod capture_marker_startup_filter;
mod capture_marker_zero_gray;
mod capture_state;
mod frame_capture;
pub(crate) mod overlay_root;
use backdrop_capture::{drive_backdrop_capture, sync_backdrop_capture};
use capture_marker::emit_capture_marker;
use capture_state::{initialize_capture_state, is_demo, is_production};

use taskmanager_assets::product;
use taskmanager_theme::tokens::UiSize;
use taskmanager_theme::{FontRole, Theme};

pub(crate) mod chrome;
use chrome::app_shell_scene;
mod appearance;
use appearance::{demo_theme_from_env, demo_ui_size_from_env};
pub(crate) mod edge;

use crate::app::{AppShellPlugin, Route};
use crate::capture::{capture_page, capture_scenario_target, capture_window_resolution};
use crate::drain::{self, CapabilitySummaryChanged};
use crate::pages::history::HistoryProjectionResource;
use crate::pages::performance::{PerformanceLayoutState, sync_performance_layout};
use crate::pages::settings::ThemePreferences;
use crate::pages::system::diagnostic_modal::DiagnosticRuntime;
use crate::palette::{self, UiPalette};
use crate::runtime::SharedRuntime;
use crate::scene_attach::attach_child;
use crate::widgets::chart::ChartPointer;
use crate::widgets::controls::{ControlTone, ControlVisual, control_background};
use crate::widgets::layout_budget::{
    PerformanceFrameBudget, sync_performance_frame_budget, sync_performance_frame_resolution,
};
use taskforest_contract::InstanceRole;
use taskmanager_app_host::acquire_single_instance;
use taskmanager_application::DiagnosticBundleSession;
use taskmanager_application::i18n::t;
use taskmanager_application::snapshot_export::SnapshotExportSession;
use taskmanager_assets::embedded_fonts;
use taskmanager_shell::ShellApp;

/// The resolved token palette, injected as a resource for spawn systems.
#[derive(Resource)]
pub(crate) struct WindowPalette {
    pub(crate) inner: UiPalette,
}

/// Handle of the registered embedded UI face (ADR-026 fonts policy).
#[derive(Resource, Default)]
struct PlaceholderFonts {
    ui: Option<Handle<Font>>,
    mono: Option<Handle<Font>>,
}

/// Typographic role stamped onto a text node. One component, one observer:
/// pages/widgets emit `TextRole(Role::…)` inside their bsn! trees and never
/// touch font assets or ink literals — the theme adapter owns both.
///
/// The `Default` seed only exists for the bsn! template mechanism; the
/// spawned value always carries an explicit role.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextRole(pub(crate) Role);

/// A text node whose INK belongs to the scene, not to its typographic role.
///
/// The role observer owns the ink of every ordinary text node: it stamps the
/// role's palette ink when the node lands. A scene that needs a SEMANTIC ink
/// — the theme's query-highlight ink, a status tier's ink — declares that
/// ink beside this marker, and the observer keeps the role's FONT metrics
/// while leaving the declared ink alone.
///
/// Without this marker the scene's `TextColor` was overwritten the moment
/// the node landed, so a declared ink was a lie: the pixels showed the role
/// ink while the scene claimed otherwise.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub(crate) struct CustomTextInk;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Role {
    /// Page/panel titles: heading metrics, full ink.
    Heading,
    /// Primary reading text: body metrics, full ink.
    #[default]
    Body,
    /// Labels, headers, summary lines: caption metrics, dim ink.
    Caption,
    /// Aligned telemetry values and diagnostics: bundled Roboto Mono.
    Mono,
}

/// Marker for the one summary text node the drain observer rewrites.
#[derive(Component, Clone, Default)]
pub(crate) struct SummaryLine;

/// Marker for the persistent shell activity caption under the summary.
#[derive(Component, Clone, Default)]
pub(crate) struct FeedbackActivityLine;

/// Marker on the feedback message carried by the transient toast card.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FeedbackLine;

/// Marker on the window shell's root node — the mount point the confirmation
/// overlay stacks under, and the semantic root of the window tree.
#[derive(Component, Clone, Default)]
pub(crate) struct AppShellRoot;

#[derive(Resource, Clone, Copy, Debug, Default)]
pub(crate) struct DemoMode;

#[derive(Resource, Default)]
struct CaptureMarkerState {
    emitted: bool,
    history_open_requested: bool,
    data_presented: bool,
    container_members_presented: bool,
    hardware_scroll_requested: bool,
    tree_scroll_requested: bool,
    menu_open_requested: bool,
}

/// Build and run the live windowed frontend to completion.
pub(crate) fn run(shared: &'static SharedRuntime) -> ExitCode {
    run_with_mode(shared, false)
}

/// Build and run the deterministic capture window. The renderer and route
/// composition are identical to production; only the shell input is the
/// explicit no-I/O fixture and the platform drain is omitted.
pub(crate) fn run_demo(shared: &'static SharedRuntime) -> ExitCode {
    run_with_mode(shared, true)
}

fn run_with_mode(shared: &'static SharedRuntime, demo: bool) -> ExitCode {
    let _instance_guard = if !demo {
        let (tx, _rx) = std::sync::mpsc::channel();
        match acquire_single_instance(product::BEVY_NAME, tx) {
            Ok(InstanceRole::Primary(guard)) => Some(guard),
            Ok(InstanceRole::Secondary) => {
                eprintln!("taskforest-b: already running, waking existing instance");
                return ExitCode::SUCCESS;
            }
            Err(failure) => {
                eprintln!("taskforest-b: cannot acquire single-instance lock: {failure:?}");
                None
            }
        }
    } else {
        None
    };

    // Production keeps the cold-start dark theme here; the persisted
    // appearance, locale, and cadence/capacity restore in the `Startup`
    // restore system (before the first frame renders) from the same config
    // tokens the settings page writes. Capture uses the light reference skin
    // so the visual gate compares the actual product structure and
    // typography, not a fixture-only color inversion; the shared `TM_SKIN`
    // testing override can select another skin/mode there (unset keeps the
    // light reference skin byte-for-byte).
    let theme = if demo {
        demo_theme_from_env()
    } else {
        Theme::dark()
    };
    // Cold start resolves the readability-first Standard ladder; production
    // re-resolves from the persisted config in the Startup restore (before
    // the first frame), captures select a step through `TM_UI_SIZE`.
    let ui_size = if demo {
        demo_ui_size_from_env()
    } else {
        UiSize::Standard
    };
    let palette = palette::ui_palette(&theme, ui_size);
    let mut app = App::new();
    if demo {
        app.insert_resource(DemoMode);
    }
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: product::BEVY_NAME.to_owned(),
            name: Some(product::BEVY_APP_ID.to_owned()),
            resolution: capture_window_resolution(),
            // Under visual capture, keep borderless content so pixel receipts match
            // reference frames without compositor window borders; under normal
            // desktop launches, follow the repo-wide SSD direction (decorations: true)
            // so the window has native titlebar, dragging, and minimize/close controls.
            // The capture harness announces itself through `TM_BEVY_CAPTURE_PAGE`
            // (the same variable that selects the captured page). A borderless
            // content surface is what makes a Bevy frame the same size and the
            // same geometry as the reference frames it is compared against; a
            // server-side title bar and its shadow would otherwise inflate
            // every captured frame.
            decorations: std::env::var_os("TM_BEVY_CAPTURE_PAGE").is_none(),
            // The production surface keeps Bevy's vsync default. The
            // performance receipt uses a capture-only no-vsync surface so the
            // nested software compositor cannot throttle the application loop
            // before the frame hook observes it.
            present_mode: if capture_continuous_frame_timing() {
                PresentMode::AutoNoVsync
            } else {
                Window::default().present_mode
            },
            ..Window::default()
        }),
        ..WindowPlugin::default()
    }));
    app.insert_resource(ClearColor(palette.window_clear));
    app.add_plugins(FrontendWindowPlugin {
        runtime: shared,
        palette,
    });
    let history_capture = demo
        && capture_scenario_target().is_some_and(|target| {
            matches!(target, "history-replay" | "application-history-replay")
        });
    if !demo || history_capture {
        app.insert_non_send(production_history_runtime());
        app.add_systems(
            PreUpdate,
            crate::pages::history::drain_history_system.before(crate::drain::drain_system),
        );
    }
    if !demo {
        app.add_systems(
            Startup,
            crate::pages::settings::restore_persisted_preferences,
        );
        if let Ok(client) = NativeAppHost::production().diagnostic_bundle_client() {
            let mut diagnostic = DiagnosticRuntime::default();
            diagnostic
                .0
                .install_with(|| DiagnosticBundleSession::new(client));
            app.insert_resource(diagnostic);
        }

        if let Ok(client) = NativeAppHost::production().snapshot_export_client() {
            let mut snapshot = crate::snapshot_export::BevySnapshotExportRuntime::default();
            snapshot
                .0
                .install_with(|| SnapshotExportSession::new(client));
            app.insert_resource(snapshot);
        }

        let (tray_controller, tray_rx) = crate::tray::spawn_tray_host(false);
        app.insert_resource(crate::tray::TrayResource::new(tray_controller, tray_rx));

        let host = NativeAppHost::production();
        let is_connected = host.is_daemon_connected();
        let (worker, rx) = if is_connected {
            match host.subscribe_daemon_stream(SubscriptionMask::ALL, 1000) {
                Some((w, r)) => (Some(w), Some(r)),
                None => (None, None),
            }
        } else {
            (None, None)
        };
        app.insert_resource(crate::drain::DaemonStreamResource {
            _worker: worker,
            rx,
            is_connected,
            last_telemetry_ms: 0,
        });
    } else {
        app.insert_resource(crate::tray::TrayResource::empty());
        app.insert_resource(crate::drain::DaemonStreamResource::default());
    }
    if let Some(page) = capture_page() {
        app.insert_resource(Route { page });
    }
    if demo {
        app.init_resource::<CaptureMarkerState>();
        app.add_systems(
            PostUpdate,
            emit_capture_marker
                .after(crate::pages::performance::device_curves::paint_curves)
                .after(crate::pages::performance::replay::paint_charts)
                .after(crate::pages::system::dashboard::paint_charts),
        );
        install_sync_frame_capture(&mut app, frame_capture::SYNC_FRAME_ENV);
    }
    if capture_continuous_frame_timing() {
        app.insert_resource(WinitSettings::continuous());
        app.add_systems(bevy::app::First, request_capture_redraw);
    }
    install_bevy_frame_timing(&mut app, &crate::frame_timing::env());
    match app.run() {
        AppExit::Success => ExitCode::SUCCESS,
        AppExit::Error(_) => ExitCode::FAILURE,
    }
}

fn capture_continuous_frame_timing() -> bool {
    std::env::var("TM_BEVY_CAPTURE_CONTINUOUS_FRAME_TIMING").is_ok_and(|value| value.trim() == "1")
}

fn request_capture_redraw(mut redraw: MessageWriter<RequestRedraw>) {
    redraw.write(RequestRedraw);
}

/// Compose the history connector at the native edge. The config preference is
/// read once at startup through the bounded app-host client; disabled history
/// does not launch a writer or replay worker. The inert connector permits a
/// later canonical Settings change to enable persistence without restarting.
fn production_history_runtime() -> crate::pages::history::HistoryRuntime {
    let host = NativeAppHost::production();
    let enabled = host
        .config_client()
        .ok()
        .map(|mut client| {
            client
                .wait_for_initial(Duration::from_millis(250))
                .snapshot()
                .history_persistence
        })
        .unwrap_or(false);
    let mut runtime = crate::pages::history::HistoryRuntime::default();
    runtime.request(enabled);
    runtime.install_connector(host.history_frontend_connector());
    runtime
}

/// Wires the frontend-owned seams and app shell into one bevy `App`.
pub(crate) struct FrontendWindowPlugin {
    pub(crate) runtime: &'static SharedRuntime,
    pub(crate) palette: UiPalette,
}

impl Plugin for FrontendWindowPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(crate::app::SharedRuntimeHandle {
            shared: self.runtime,
        });
        app.insert_non_send(crate::app::FrontendTrack {
            shell: ShellApp::new(),
            initial_refresh_submitted: false,
            process_tree_expansion: crate::pages::process_tree::ProcessTreeExpansion::default(),
        });
        app.insert_resource(WindowPalette {
            inner: self.palette.clone(),
        });
        if std::env::var("TM_BEVY_CAPTURE_PAGE").is_ok_and(|v| v.trim() == "sidebar-hidden") {
            app.insert_resource(crate::pages::performance::PerformanceSidebarVisible(false));
        }
        crate::pages::history::control::register(app);
        crate::pages::performance::replay::register(app);
        // The route always has an immutable history projection available;
        // production adds the non-send connector runtime below, while
        // headless compositions remain honestly Disabled.
        app.init_resource::<HistoryProjectionResource>();
        app.init_resource::<RemSize>();
        app.init_resource::<crate::widgets::switch::SwitchMemory>();
        app.init_resource::<PerformanceFrameBudget>()
            .init_resource::<PerformanceLayoutState>()
            .add_systems(
                PostUpdate,
                (
                    sync_rem_size,
                    sync_node_em_size,
                    sync_performance_frame_resolution,
                    sync_performance_frame_budget,
                    sync_performance_layout,
                    sync_control_visuals,
                    crate::widgets::table::paint_zero_values,
                )
                    .chain(),
            )
            .add_systems(
                PostUpdate,
                (sync_backdrop_capture, drive_backdrop_capture)
                    .chain()
                    .before(bevy::ui::UiSystems::Layout),
            );
        // The product-owned interaction layer: the switch thumb's slide, the
        // scrollbar rail's target binding, and the focus ring's outer halo.
        // The halo and the rail resolve before the UI layout, so their boxes
        // are measured in the same frame they move.
        app.add_systems(
            PostUpdate,
            (
                crate::widgets::focus_ring::sync_focus_ring_halo,
                crate::widgets::scrollbar::bind_scrollbar_targets,
            )
                .before(bevy::ui::UiSystems::Layout),
        );
        app.add_systems(
            PostUpdate,
            crate::widgets::switch::sync_switch_thumbs.after(bevy::ui::UiSystems::PostLayout),
        );
        app.init_resource::<PlaceholderFonts>();
        app.init_resource::<crate::drain::FeedbackCache>();
        app.init_resource::<crate::drain::FeedbackActivityCache>();
        backdrop_capture::register(app);
        crate::window_surface::register(app);
        crate::help_overlay::register(app);
        crate::saved_views::register(app);
        crate::event_center::register(app);
        crate::about_modal::register(app);
        crate::system_information_modal::register(app);
        crate::first_run_modal::register(app);
        crate::pages::system::diagnostic_modal::register(app);
        crate::pages::system::dashboard::register(app);
        crate::pages::system::register(app);
        crate::pages::services::register(app);
        crate::pages::alerts::editor::register(app);
        crate::pages::startup::register(app);
        crate::pages::sessions::register(app);
        crate::pages::process_tree::register(app);
        crate::pages::processes::layout::register(app);
        crate::pages::processes::card_lane::register(app);
        crate::pages::performance::register(app);
        app.add_systems(
            bevy::app::PostUpdate,
            crate::widgets::bounded_text::ellipsize_bounded_text.after(bevy::ui::UiSystems::Layout),
        );
        // A rail paints only where there is something to scroll: the widget
        // sizes an idle thumb to the whole track, so the lane is taken out of
        // layout as soon as the bound scroll area fits its content.
        app.add_systems(
            bevy::app::PostUpdate,
            crate::widgets::scrollbar::sync_rail_visibility.after(bevy::ui::UiSystems::PostLayout),
        );
        crate::pages::history::scene::register(app);
        app.add_observer(rewrite_summary_line);
        app.add_observer(rewrite_feedback_activity_line);
        crate::feedback_overlay::register(app);
        app.add_observer(style_text_role);
        // Accessibility resource plumbing: the winit AccessKit bridge (the
        // `accesskit_unix` feature) publishes `AccessibilityNode` components
        // to the platform tree through these resources. `DefaultPlugins`
        // already adds the plugin when that feature is on, so guard against
        // the duplicate-add panic instead of assuming a composition order.
        if !app.is_plugin_added::<bevy::a11y::AccessibilityPlugin>() {
            app.add_plugins(bevy::a11y::AccessibilityPlugin);
        }
        app.add_plugins(AppShellPlugin);
        crate::glass::register(app);
        crate::icons::register(app);
        crate::confirmation::register(app);
        crate::pages::processes::affinity::register(app);
        crate::pages::processes::properties_modal::register(app);
        crate::pages::processes::columns_modal::register(app);
        crate::pages::services::details_modal::register(app);
        crate::menu_modal::register::<crate::pages::processes::menu::ProcessMenuCtx>(app);
        crate::menu_modal::register::<crate::pages::services::menu::ServiceMenuCtx>(app);
        crate::menu_modal::register::<crate::pages::startup::menu::StartupMenuCtx>(app);
        crate::menu_modal::register::<crate::pages::sessions::menu::SessionMenuCtx>(app);
        crate::semantic::register(app);
        crate::tooltip::register(app);
        crate::text_selection::register(app);
        crate::widgets::slider::register(app);
        crate::focus_visible::register(app);
        crate::spatial_focus::register(app);
        app.add_systems(
            Startup,
            (
                initialize_capture_state,
                register_embedded_fonts,
                crate::glass::build_glass_noise,
                crate::icons::build_icon_plates,
                spawn_app_shell,
            )
                .chain()
                .before(crate::confirmation::init_capture_confirmation),
        );
        app.add_systems(PreUpdate, drain::drain_system.run_if(is_production));
        app.add_systems(PreUpdate, drain::drain_demo_effects.run_if(is_demo));
        app.add_systems(PostStartup, drain::sync_feedback_activity_after_mount);
        app.add_systems(
            PostUpdate,
            reset_demo_chart_pointer
                .run_if(is_demo)
                .before(crate::widgets::chart::painter::paint_chart_canvases),
        );
    }
}

/// Clear any stray pointer position during demo/capture runs so the chart
/// never paints a hover crosshair or pill over a static reference snapshot.
fn reset_demo_chart_pointer(mut pointers: Query<&mut ChartPointer>) {
    for mut pointer in &mut pointers {
        pointer.normalized = None;
    }
}

/// Register the bundled faces every other frontend embeds (ADR-026) into the
/// bevy font store. `embedded_fonts()` yields the bundled faces in
/// [`FontRole::ALL`] order (UI, then monospace) — the same role order GPUI and
/// Iced register, and the pairing the `taskmanager-gates` census proves.
fn register_embedded_fonts(mut fonts: ResMut<Assets<Font>>, mut handles: ResMut<PlaceholderFonts>) {
    let mut embedded = embedded_fonts().into_iter();
    handles.ui = embedded
        .next()
        .map(|bytes| fonts.add(Font::from_bytes(bytes.into_owned())));
    handles.mono = embedded
        .next()
        .map(|bytes| fonts.add(Font::from_bytes(bytes.into_owned())));
    if handles.ui.is_none() {
        eprintln!(
            "taskforest-b: embedded font table empty (expected the {} face); \
             text falls back to the default font source",
            FontRole::Ui.bundled_family()
        );
    }
    if handles.mono.is_none() {
        eprintln!(
            "taskforest-b: embedded mono face missing (expected the {} face); \
             metric text falls back to the UI face",
            FontRole::Mono.bundled_family()
        );
    }
}

/// Resolve a role's registered face. A missing mono registration degrades to
/// the registered UI face; a missing UI registration retains Bevy's honest
/// default source rather than claiming an unavailable handle.
fn role_font_source(fonts: &PlaceholderFonts, role: Role) -> FontSource {
    let handle = match role {
        Role::Mono => fonts.mono.clone().or_else(|| fonts.ui.clone()),
        Role::Heading | Role::Body | Role::Caption => fonts.ui.clone(),
    };
    handle.map(FontSource::Handle).unwrap_or_default()
}

/// Observer: stamp palette metrics + ink onto every text node as its role
/// lands. Runs for the startup shell, every page remount, and every future
/// widget insert — the single place typography becomes bevy values.
fn style_text_role(
    trigger: On<Add<TextRole>>,
    mut texts: Query<(
        &TextRole,
        &mut TextFont,
        &mut TextColor,
        Option<&CustomTextInk>,
    )>,
    palette: Res<WindowPalette>,
    fonts: Res<PlaceholderFonts>,
) {
    let Ok((role, mut metrics, mut ink, custom)) = texts.get_mut(trigger.event().entity) else {
        return;
    };
    let (font, color) = match role.0 {
        Role::Heading => (palette.inner.heading.clone(), palette.inner.heading_color),
        Role::Body => (palette.inner.body.clone(), palette.inner.body_color),
        Role::Caption => (palette.inner.caption.clone(), palette.inner.dim_color),
        Role::Mono => (palette.inner.mono.clone(), palette.inner.body_color),
    };
    *metrics = TextFont {
        font: role_font_source(&fonts, role.0),
        // The OpenType `kern` feature: the font's own kerning pairs are
        // applied, so small text keeps its rhythm instead of drifting apart
        // glyph by glyph (BEVY-184).
        font_features: kerned_features(),
        // The antialiasing mode is stated, not inherited: the upstream
        // subpixel variant does not exist in Bevy 0.20, so the frontend
        // pins the grayscale mode and lets the hinting (which the `Text`
        // component requires) do the small-size work.
        font_smoothing: FontSmoothing::AntiAliased,
        ..font
    };
    // A scene that owns its ink keeps it: the role still owns the font
    // metrics, but the declared ink is the truth.
    if custom.is_none() {
        ink.0 = color;
    }
}

/// The OpenType features every text node carries: the font's own kerning.
fn kerned_features() -> FontFeatures {
    FontFeatures::builder()
        .enable(FontFeatureTag::new(b"kern"))
        .build()
}

/// Keep the window's `RemSize` resource on the live palette's UI-size step.
/// The palette is the single rem authority; every `rem(...)` Val and
/// `FontSize::Rem` in every scene resolves against this one resource, so a
/// settings choice re-scales the whole surface without touching a scene.
fn sync_rem_size(palette: Res<WindowPalette>, mut rem: ResMut<RemSize>) {
    if palette.inner.rem_px != rem.0 {
        rem.0 = palette.inner.rem_px;
    }
}

/// Pin `EmSize` on text-less nodes to the live rem size. `Val::Rem` on a node
/// without a `TextFont` resolves against its `EmSize`, which the engine
/// defaults to the engine-default rem size and never tracks `RemSize`; text
/// bearing nodes recompute their own `EmSize` from `FontSize::Rem` and are
/// skipped here.
fn sync_node_em_size(
    rem: Res<RemSize>,
    mut nodes: Query<&mut EmSize, (With<Node>, Without<TextFont>)>,
) {
    if !rem.is_changed() {
        return;
    }
    for mut em in &mut nodes {
        em.0 = rem.0;
    }
}

/// Interactive controls whose interaction or selected state changed this
/// frame. A named alias keeps the skin system's signature readable; the raw
/// tuple would trip `clippy::type_complexity`.
type ChangedControlVisuals<'w, 's> = Query<
    'w,
    's,
    (
        &'static ControlVisual,
        Option<&'static PickingInteraction>,
        Has<Pressed>,
        &'static mut BackgroundColor,
    ),
    Or<(
        Changed<ControlVisual>,
        Changed<PickingInteraction>,
        Changed<Pressed>,
    )>,
>;

/// Repaint only product-owned interactive controls whose interaction or
/// selected state changed. Bevy's `Button` provides the required
/// `Interaction`/`Pressed` state; this system supplies the shared BSN skin.
fn sync_control_visuals(palette: Res<WindowPalette>, mut controls: ChangedControlVisuals<'_, '_>) {
    for (visual, interaction, pressed, mut fill) in &mut controls {
        // An atomic card owns its own surface: the optical material paints
        // it when the renderer can sample a backdrop, and its state tint
        // rides an overlay above the glass. Writing the fill here would
        // fight the card's own painter for the same component.
        if visual.0 == ControlTone::Card {
            continue;
        }
        fill.0 = control_background(
            visual,
            interaction.copied().unwrap_or_default(),
            pressed,
            &palette.inner,
        );
    }
}

/// Observer: rewrite the summary line when the drain folded a new capability
/// snapshot. Observer idiom per the upstream watch doc — no polling, no
/// change-detection loop.
fn rewrite_summary_line(
    summary: On<CapabilitySummaryChanged>,
    mut lines: Query<&mut Text, With<SummaryLine>>,
) {
    // The shell spawns exactly one summary line; a structurally broken
    // world (zero or many) is skipped rather than guessed at.
    if let Ok(mut line) = lines.single_mut() {
        line.0 = summary.event().0.clone();
    }
}

/// Observer: rewrite the background activity caption only when the shell
/// publishes an activity change.
fn rewrite_feedback_activity_line(
    activity: On<crate::drain::FeedbackActivityChanged>,
    mut lines: Query<&mut Text, With<FeedbackActivityLine>>,
) {
    if let Ok(mut line) = lines.single_mut() {
        line.0 = activity.event().0.clone();
    }
}

/// Startup spawn: the offscreen backdrop camera/tree and the primary-window
/// presentation camera, then the interactive shell scene. The initial route
/// comes from the (default) route resource — no window-local page state
/// exists.
///
/// The window's own frame decides the edge highlight: a window the
/// compositor decorates already has a visible frame, while an undecorated
/// window touches the screen edge with nothing between it and the
/// wallpaper — that is where the app draws its own hairline (BEVY-180).
fn spawn_app_shell(
    palette: Res<WindowPalette>,
    route: Res<Route>,
    demo: Option<Res<DemoMode>>,
    track: NonSend<crate::app::FrontendTrack>,
    windows: Query<&Window, With<PrimaryWindow>>,
    images: Option<ResMut<Assets<Image>>>,
    mut commands: Commands,
) {
    backdrop_capture::spawn(&palette.inner, windows.iter().next(), images, &mut commands);

    let demo_notice = demo.is_some().then(|| t("demo.no_host_actions").to_owned());
    let summary = if demo.is_some() {
        t("status.demo_snapshot").to_owned()
    } else {
        t("status.waiting_for_snapshot").to_owned()
    };
    let decorated = windows
        .iter()
        .next()
        .is_some_and(|window| window.decorations);
    let shell = commands
        .spawn_scene(app_shell_scene(
            &palette.inner,
            route.page,
            demo_notice,
            summary,
            track.shell.feedback_activity().to_owned(),
            !decorated,
        ))
        .id();
    let overlay_root = commands
        .spawn_scene(overlay_root::overlay_root_scene())
        .id();
    attach_child(&mut commands, shell, overlay_root);
}

#[cfg(test)]
#[path = "../tests/headless/window.rs"]
pub(crate) mod tests;
