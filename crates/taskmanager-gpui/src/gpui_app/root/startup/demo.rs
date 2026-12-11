//! Deterministic GPUI demo composition without native host I/O.

use super::super::{RootView, i18n, responsive};
use super::{requested_window_decorations, resolve_app_id};
use crate::gpui_app::chrome::WindowDecorationsPreference;
use crate::gpui_app::theme::detect;
use gpui::{
    App, AppContext, Bounds, Entity, TitlebarOptions, WindowBounds, WindowOptions, point, px, size,
};
use taskforest_core::core::appearance::DesktopAppearance;
use taskmanager_app_host::WindowPresentation;
use taskmanager_assets::embedded_fonts;
use taskmanager_assets::product;
use taskmanager_theme::Theme;
use taskmanager_ui::init;
use taskmanager_ui::theme_binding::background_appearance;
use tracing::{error, warn};

/// Open one normal desktop window backed only by deterministic typed fixture
/// data. The production startup path is deliberately not reused here because
/// it owns configuration, native appearance, platform collection, history
/// persistence, single-instance and tray lifetimes.
pub(crate) fn init_demo(cx: &mut App, custom_app_id: Option<String>) {
    init(cx);
    if let Err(font_error) = cx.text_system().add_fonts(embedded_fonts()) {
        warn!(%font_error, "embedded demo font registration failed; falling back to system fonts");
    }

    i18n::set_language(i18n::detect_language());
    let mut theme: Theme = detect(DesktopAppearance::default());
    theme.window_transparent = cfg!(target_os = "linux");
    let app_id = resolve_app_id(custom_app_id);
    let presentation = WindowPresentation::standalone();
    let mut options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(product::GPUI_NAME.into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(120.0), px(80.0)),
            size: responsive::initial_window_size(),
        })),
        window_decorations: Some(requested_window_decorations(
            WindowDecorationsPreference::default(),
        )),
        window_background: background_appearance(&theme),
        app_id: Some(app_id),
        window_min_size: Some(size(px(responsive::MIN_WIDTH), px(responsive::MIN_HEIGHT))),
        ..Default::default()
    };
    if let Err(error) =
        crate::window_presentation::apply_to_window_options(&presentation, &mut options, cx)
    {
        error!(%error, "demo GPUI window presentation is unavailable");
        cx.quit();
        return;
    }

    let window_result = cx.open_window(options, move |window, cx| {
        window.set_window_title(product::GPUI_NAME);
        let entity: Entity<RootView> = cx.new(|cx| RootView::new_demo(theme, cx));
        let weak = entity.downgrade();
        if entity.read(cx).capture_evidence.is_enabled() {
            let capture_weak = weak.clone();
            window.on_next_frame(move |_window, cx| {
                let _ = capture_weak.update(cx, |view, cx| {
                    view.prepare_dashboard_capture_history();
                    let timestamp_ms =
                        taskforest_core::core::time::unix_millis(std::time::SystemTime::now());
                    let panel = view.capture_evidence.on_dashboard_state(
                        &mut view.dashboard,
                        &view.telemetry.system_history,
                        &view.telemetry_ingestor,
                        timestamp_ms,
                    );
                    if let Some(events) = view.capture_evidence.take_event_history_fixture() {
                        view.shell.replace_alert_event_history(events);
                    }
                    if let Some(panel) = panel {
                        view.show_dashboard_panel(panel);
                    }
                    cx.notify();
                });
            });
        }
        cx.spawn(async move |cx: &mut gpui::AsyncApp| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(200))
                    .await;
                if weak.upgrade().is_none() {
                    break;
                }
                let _ = weak.update(cx, |view, cx| {
                    let notice_before = view.shell.feedback_notice().is_some();
                    view.shell
                        .advance_feedback_time(std::time::Duration::from_millis(200));
                    if notice_before && view.shell.feedback_notice().is_none() {
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        entity
    });
    cx.spawn(async move |cx| {
        if let Err(error) = window_result.await {
            error!(%error, "demo GPUI window failed to open");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.activate(true);
}
