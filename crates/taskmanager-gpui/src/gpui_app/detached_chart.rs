//! Real second-window adapter for the Performance detached chart.
//!
//! The decision state machine lives in [`crate::detached_chart_window`]; this
//! module is the only place that opens a real GPUI window for it. A detach
//! succeeds only after `App::open_window` returns a handle, and the handle is
//! then handed to [`DetachedChartWindowState::grant`]. Closing that window (or
//! closing the main window) releases the session, so the state machine can
//! never claim a window that no longer exists.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Div, ElementId, IntoElement, ParentElement,
    Render, SharedString, Styled, Task, TitlebarOptions, WeakEntity, Window, WindowBounds,
    WindowOptions, div, px, size,
};
use taskforest_core::core::identity::DeviceId;
use taskmanager_shell::presentation::finite_max_floored;
use taskmanager_telemetry_store::live_graph::{
    ChartSeriesQuery, LiveGraphHistory, MetricSeries, SeriesScope,
};
use taskmanager_theme::tokens;
use taskmanager_theme::{Color, Theme};
use taskmanager_ui::theme_binding::{definite_length, font_size, font_weight, hsla};
use taskmanager_ui_contract::presentation::vocabulary::PerformanceVerticalRunway;

use crate::detached_chart_window::{
    ChartWindowDetachMode, DetachedChartKey, DetachedChartWindowState,
};
use crate::gpui_app::formatting::{GraphUnit, PerformanceSettings};
use crate::gpui_app::graph::{GraphCacheHandle, GraphHover, new_graph_cache};
use crate::gpui_app::perf_views::ChartSpec;
use crate::gpui_app::perf_views::render_chart;
use crate::gpui_app::root::RootView;

/// Fixed detached-chart window size: a small, readable chart surface that fits
/// beside the main window on a 1920-wide display.
const DETACHED_CHART_WIDTH: f32 = 420.0;
const DETACHED_CHART_HEIGHT: f32 = 240.0;

/// How the detached chart derives its vertical axis.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DetachedChartScale {
    /// Percent-family series keep the shared 0..=100 axis.
    Percent,
    /// Rate series scale to the greater finite peak of their own window.
    Dynamic,
}

/// The chart identity plus the shared read authority for one detach request.
///
/// `history` is a clone of the main window's `LiveGraphHistory`, which is an
/// `Arc`-backed read view. The detached window therefore reads the same
/// authority instead of keeping a second copy of the samples.
#[derive(Clone)]
pub(crate) struct DetachedChartRequest {
    pub(crate) key: DetachedChartKey,
    pub(crate) series: MetricSeries,
    /// Device identity for device-scoped series; `None` reads the host ring.
    pub(crate) device: Option<DeviceId>,
    /// Generation of the viewed device instance. Host reads ignore it.
    pub(crate) generation: u64,
    pub(crate) title: SharedString,
    pub(crate) color: Color,
    pub(crate) unit: GraphUnit,
    pub(crate) scale: DetachedChartScale,
    pub(crate) theme: Theme,
    pub(crate) history: LiveGraphHistory,
    pub(crate) settings: PerformanceSettings,
}

/// The adapter-owned handle for the one live detached window.
///
/// `WindowHandle` is `Copy` and does not keep the window alive, so the session
/// keeps it only to close or focus the window the state machine already
/// granted.
#[derive(Clone, Copy)]
pub(crate) struct DetachedChartWindow {
    handle: AnyWindowHandle,
}

impl DetachedChartWindow {
    /// The real window identity the state machine granted.
    pub(crate) fn window_id(&self) -> gpui::WindowId {
        self.handle.window_id()
    }
}

/// Open a real second window and grant its handle to the root view's
/// detached-chart state once the window exists.
///
/// `open_window` resolves asynchronously (gpui-pre 0.3.16): the grant
/// lands in a spawned task through `view`, and any failure leaves the
/// state machine untouched because it is only updated after a handle
/// exists.
pub(crate) fn open_detached_chart(
    cx: &mut App,
    view: WeakEntity<RootView>,
    request: DetachedChartRequest,
) {
    let already_detached = view
        .update(cx, |view, _cx| view.detached_chart.is_detached())
        .unwrap_or(true);
    if already_detached {
        return;
    }
    let key = request.key.clone();
    let window_title = request.title.clone();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            gpui::point(px(80.0), px(80.0)),
            size(px(DETACHED_CHART_WIDTH), px(DETACHED_CHART_HEIGHT)),
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(window_title),
            ..TitlebarOptions::default()
        }),
        // The detached chart is a companion surface, not a second page. A
        // floating window keeps its requested 420x240 geometry beside the main
        // window instead of joining a tiling layout that would squeeze the
        // chart to an unreadable column.
        kind: gpui::WindowKind::Floating,
        window_min_size: Some(size(px(320.0), px(180.0))),
        ..WindowOptions::default()
    };
    let task = cx.open_window(options, move |_window, cx| {
        cx.new(|cx| DetachedChartView::new(request, cx))
    });
    cx.spawn(async move |cx| {
        if let Ok(handle) = task.await {
            let window_id = handle.window_id();
            let _ = view.update(cx, |view, cx| {
                if view
                    .detached_chart
                    .grant(
                        key.clone(),
                        ChartWindowDetachMode::SeparateWindow,
                        window_id,
                    )
                    .is_ok()
                {
                    view.detached_chart_window = Some(DetachedChartWindow {
                        handle: handle.into(),
                    });
                }
                cx.notify();
            });
        }
    })
    .detach();
}

/// Close the adapter-owned window and release its session.
///
/// The session is released even when the window has already gone away, so a
/// user closing the detached window cannot leave a stale grant behind.
pub(crate) fn close_detached_chart(
    cx: &mut App,
    state: &mut DetachedChartWindowState,
    window: DetachedChartWindow,
) {
    let window_id = window.handle.window_id();
    window
        .handle
        .update(cx, |_, window, _| window.remove_window())
        .ok();
    let _ = state.release_window(window_id);
}

/// The detached chart root view.
///
/// It reads the shared history on every render and owns no second sample
/// buffer. The chart cache and hover slot are window-local, so the two windows
/// do not share renderer state.
struct DetachedChartView {
    series: MetricSeries,
    device: Option<DeviceId>,
    generation: u64,
    title: SharedString,
    color: Color,
    unit: GraphUnit,
    scale: DetachedChartScale,
    theme: Theme,
    history: LiveGraphHistory,
    settings: PerformanceSettings,
    cache: GraphCacheHandle,
    hover: Rc<RefCell<Option<GraphHover>>>,
    /// Keeps the live-repaint timer alive for the lifetime of the window.
    /// Dropping this task cancels the repaint loop; it is intentionally never
    /// read, only held.
    _repaint: Task<()>,
    /// Capture-only readiness: the first frame that resolves real samples.
    capture_ready: bool,
}

impl DetachedChartView {
    fn new(request: DetachedChartRequest, cx: &mut Context<Self>) -> Self {
        let DetachedChartRequest {
            series,
            device,
            generation,
            title,
            color,
            unit,
            scale,
            theme,
            history,
            settings,
            ..
        } = request;
        // The detached window owns no telemetry authority: it re-reads the
        // main window's shared history on a bounded cadence. This keeps the
        // chart live without a second subscription or sample buffer.
        let repaint = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(200))
                    .await;
                if this
                    .update(cx, |_, cx| {
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            series,
            device,
            generation,
            title,
            color,
            unit,
            scale,
            theme,
            history,
            settings,
            cache: new_graph_cache(),
            hover: Rc::new(RefCell::new(None)),
            _repaint: repaint,
            capture_ready: false,
        }
    }

    /// The samples for this chart. Host series read the host ring; device
    /// series read the viewed instance's generation-scoped ring. A missing
    /// device binding is an empty window, never a redirect to another domain.
    fn samples(&self) -> Rc<[f32]> {
        let query = match (self.series.scope(), self.device.as_ref()) {
            (SeriesScope::Host, _) => ChartSeriesQuery::host(self.series),
            (_, Some(device)) => ChartSeriesQuery::device(self.series, device, self.generation),
            (_, None) => return Rc::from(Vec::new()),
        };
        self.history
            .resolve_series(query)
            .map_or_else(|_| Rc::from(Vec::new()), Rc::from)
    }
}

impl Render for DetachedChartView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let samples = self.samples();
        if !self.capture_ready
            && samples.iter().any(|value| value.is_finite())
            && std::env::var("TM_CAPTURE_EVIDENCE").is_ok_and(|value| value == "1")
        {
            self.capture_ready = true;
            tracing::info!(
                target: "taskmanager::capture",
                "CAPTURE_MARKER event=detached_chart_ready scenario=performance-chart-detached samples={}",
                samples.iter().filter(|value| value.is_finite()).count()
            );
        }
        let mut spec = ChartSpec::headline(
            ElementId::from("tm-detached-chart-plot"),
            ElementId::from("tm-detached-chart-plot-slide"),
            Rc::clone(&samples),
            self.color,
            self.unit,
        );
        if self.scale == DetachedChartScale::Dynamic {
            spec = spec.with_max(finite_max_floored(1.0, &samples));
        }
        detached_chart_surface(&theme, self.title.as_ref()).child(
            div()
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .flex()
                .flex_col()
                .px(definite_length(tokens::SPACE_4))
                .pb(definite_length(tokens::SPACE_4))
                .child(render_chart(
                    &theme,
                    spec,
                    self.settings.graph,
                    PerformanceVerticalRunway::Floor,
                    &self.hover,
                    self.cache.clone(),
                )),
        )
    }
}

fn detached_chart_surface(theme: &Theme, title: &str) -> Div {
    div()
        .size_full()
        .bg(hsla(theme.view_bg))
        .flex()
        .flex_col()
        .child(
            div()
                .px(definite_length(tokens::SPACE_4))
                .py(definite_length(tokens::SPACE_3))
                .text_size(font_size(tokens::FONT_13))
                .font_weight(font_weight(tokens::FONT_WEIGHT_BOLD))
                .text_color(hsla(theme.fg))
                .child(title.to_owned()),
        )
}
