//! System dashboard controls and native measured curves over the shared read model.

use super::SystemBody;
use super::paint::SystemPaint;
use crate::glass::{GlassPanelMaterial, card_material};
use crate::icons::icon_scene;
use crate::widgets::layout::SystemDashboardBudget;
use crate::{
    palette::{UiPalette, space_4, space_8},
    widgets::{
        chart::{CurveMeasurement, CurvePaintAccess, paint_curve_at_size},
        controls::{ControlTone, ControlVisual},
    },
    window::{Role, TextRole},
};
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ui::widget::Text;
use bevy::{
    app::{App, PostUpdate},
    ecs::{
        component::Component,
        entity::Entity,
        hierarchy::Children,
        observer::On,
        query::With,
        resource::Resource,
        system::{Query, ResMut},
    },
    scene::{Scene, bsn, on},
    text::{LineBreak, TextLayout},
    ui::{
        UiSystems,
        prelude::{
            BackgroundColor, BorderColor, BorderRadius, BoxShadow, ComputedNode, FlexDirection,
            FlexWrap, Node, Overflow, ScrollPosition, UiRect, Val, percent, px, rem,
        },
    },
    ui_widgets::{Activate, Button},
};
use std::sync::Arc;
use taskmanager_application::{
    i18n::t,
    system_timeline::{
        SystemHistoryWindow, SystemPageSection, TimelineMetric, TimelineSeries, TimelineStatistic,
    },
};
use taskmanager_shell::presentation::health_review::HealthReviewSection;
use taskmanager_shell::presentation::system_timeline::{coverage, readout};
use taskmanager_ui_contract::IconId;
use taskmanager_ui_contract::presentation::dashboard::{
    DASHBOARD_METRIC_COUNT, DashboardMetricWindow, MetricPaging,
};

/// The metric count the measured dashboard slot admits.
///
/// The state keeps the measured body size, so the paging handler resolves
/// the same window the painter draws: the shared contract owns the count and
/// the window arithmetic, the measured slot owns only how many cards fit.
fn measured_metric_count(state: &SystemDashboardState) -> usize {
    state
        .layout
        .map_or(DASHBOARD_METRIC_COUNT, |(width, height)| {
            SystemDashboardBudget::resolve(width, height).count
        })
}

/// The dashboard card's flex basis, in rem: the width one timeline card asks
/// for before the row wraps the next one beside it.
const DASHBOARD_CARD_FLEX_BASIS_REM: f32 = 16.25;

#[derive(Resource)]
pub(crate) struct SystemDashboardState {
    pub(crate) section: SystemPageSection,
    pub(crate) health_section: HealthReviewSection,
    pub(crate) window: SystemHistoryWindow,
    pub(crate) first_metric: usize,
    layout: Option<(f32, f32)>,
}
impl Default for SystemDashboardState {
    fn default() -> Self {
        Self {
            section: SystemPageSection::Hardware,
            health_section: HealthReviewSection::All,
            window: SystemHistoryWindow::FifteenMinutes,
            first_metric: 0,
            layout: None,
        }
    }
}
#[derive(Component, Clone, Default)]
pub(crate) struct SystemDashboardToolbar;

/// One laid-out metric card in the dashboard's current page window.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct SystemDashboardCard;

#[derive(Clone, Copy)]
pub(crate) enum DashboardControl {
    Section(SystemPageSection),
    HealthSection(HealthReviewSection),
    Window(SystemHistoryWindow),
    Previous,
    Next,
}
impl Default for DashboardControl {
    fn default() -> Self {
        Self::Section(SystemPageSection::Dashboard)
    }
}
#[derive(Component, Clone, Copy, Default)]
pub(crate) struct DashboardControlButton(pub(crate) DashboardControl);
#[derive(Component, Clone, Default)]
pub(crate) struct SystemDashboardCurve {
    pub(crate) metric: TimelineMetric,
    samples: Arc<[f32]>,
    ceiling: f32,
    color: bevy::color::Color,
}

pub(crate) fn register(app: &mut App) {
    app.init_resource::<SystemDashboardState>()
        .add_systems(PostUpdate, (resize, paint_charts).after(UiSystems::Layout));
}
fn activate(
    event: On<Activate>,
    controls: Query<&DashboardControlButton>,
    mut state: ResMut<SystemDashboardState>,
    mut bodies: Query<&mut ScrollPosition, With<SystemBody>>,
    mut paint: ResMut<SystemPaint>,
) {
    let Ok(control) = controls.get(event.entity) else {
        return;
    };
    match control.0 {
        DashboardControl::HealthSection(section) => {
            state.section = SystemPageSection::Health;
            state.health_section = section;
        }
        DashboardControl::Section(section) => {
            state.section = section;
            state.first_metric = 0;
        }
        DashboardControl::Window(window) => {
            state.window = window;
            state.first_metric = 0;
        }
        DashboardControl::Previous | DashboardControl::Next => {
            let step = if matches!(control.0, DashboardControl::Previous) {
                MetricPaging::Previous
            } else {
                MetricPaging::Next
            };
            let window =
                DashboardMetricWindow::resolve(state.first_metric, measured_metric_count(&state));
            state.first_metric = window.paged(step).first;
        }
    }
    state.layout = None;
    for mut scroll in &mut bodies {
        scroll.0.y = 0.0;
    }
    paint.dirty = true;
}
pub(crate) fn button(
    label: String,
    action: DashboardControl,
    active: bool,
    palette: &UiPalette,
) -> impl Scene + use<> {
    bsn! {
        Node { min_height: rem(palette.control_height_rem), padding: UiRect::horizontal(px(space_8())), flex_shrink: 0.0 }
        Button DashboardControlButton(action) ControlVisual(ControlTone::Surface, active) on(activate)
        Children [ Text(label) TextRole(Role::Caption) ]
    }
}

pub(crate) fn toolbar(state: &SystemDashboardState, palette: &UiPalette) -> impl Scene + use<> {
    let mut controls: Vec<Box<dyn Scene>> = Vec::new();
    if state.section == SystemPageSection::Dashboard {
        for window in SystemHistoryWindow::ALL {
            controls.push(Box::new(button(
                window.label().into(),
                DashboardControl::Window(window),
                window == state.window,
                palette,
            )));
        }
        for (icon, action) in [
            (IconId::NavigateUp, DashboardControl::Previous),
            (IconId::NavigateDown, DashboardControl::Next),
        ] {
            let image = icon_scene(icon, palette, palette.body_color);
            controls.push(Box::new(bsn! { Node { width: rem(palette.control_height_rem), min_height: rem(palette.control_height_rem), flex_shrink: 0.0, padding: UiRect::all(px(space_8())) } Button DashboardControlButton(action) ControlVisual(ControlTone::Surface, false) on(activate) Children [ @{image} ] }));
        }
        controls.push(Box::new(button(
            t("dashboard.hardware").into(),
            DashboardControl::Section(SystemPageSection::Hardware),
            false,
            palette,
        )));
    }
    if state.section == SystemPageSection::Health {
        for section in HealthReviewSection::ALL {
            let label = match section {
                HealthReviewSection::All => t("health.system_health_alerts"),
                HealthReviewSection::Storage => t("health.storage"),
                HealthReviewSection::Sensors => t("health.sensors"),
            };
            controls.push(Box::new(button(
                label.into(),
                DashboardControl::HealthSection(section),
                state.health_section == section,
                palette,
            )));
        }
    }
    bsn! { Node { width: percent(100), flex_shrink: 0.0, flex_direction: FlexDirection::Row, flex_wrap: FlexWrap::Wrap, column_gap: px(space_4()), row_gap: px(space_4()) } Children [{ controls }] }
}

pub(crate) fn body(
    series: &TimelineSeries,
    state: &SystemDashboardState,
    budget: SystemDashboardBudget,
    palette: &UiPalette,
) -> impl Scene + use<> {
    let cards = DashboardMetricWindow::resolve(state.first_metric, budget.count)
        .metrics()
        .map(|metric| {
        let GlassPanelMaterial {
            fill,
            edge,
            shadows,
            edge_width_rem,
            radius_rem,
            grain,
        } = card_material(palette);
        let samples = series.samples(metric);
        let ceiling = match metric { TimelineMetric::Cpu | TimelineMetric::Memory => 100.0, _ => samples.iter().copied().filter(|v| v.is_finite()).fold(1.0_f32, f32::max) };
        let color = match metric { TimelineMetric::Cpu => palette.cpu, TimelineMetric::Memory => palette.memory, TimelineMetric::Disk => palette.disk, TimelineMetric::Network => palette.network };
        let stats = format!("{} {} · {} {}", t("dashboard.latest"), readout(series, metric, TimelineStatistic::Latest), t("dashboard.peak"), readout(series, metric, TimelineStatistic::Peak));
        let mut parts: Vec<Box<dyn Scene>> = vec![Box::new(bsn! { Text({t(metric.label_key()).to_owned()}) TextRole(Role::Body) })];
        parts.push(Box::new(bsn! { Text(stats) TextRole(Role::Caption) TextLayout { linebreak: LineBreak::WordBoundary } Node { width: percent(100), min_width: px(0.0) } }));
        if budget.chart_height > 0.0 {
            parts.push(Box::new(bsn! { Node { width: percent(100), height: px(budget.chart_height), flex_shrink: 0.0, overflow: Overflow::clip() } SystemDashboardCurve { metric, samples, ceiling, color } CurveMeasurement::default() }));
        }
        parts.push(Box::new(bsn! { Text({coverage(series, metric)}) TextRole(Role::Caption) }));
        Box::new(bsn! {
            Node { flex_basis: rem(DASHBOARD_CARD_FLEX_BASIS_REM), flex_grow: 1.0, min_width: px(0.0), max_width: percent(100), height: px(budget.card_height), flex_shrink: 0.0, flex_direction: FlexDirection::Column, row_gap: px(space_4()), padding: UiRect::all(Val::Rem(palette.panel_content_inset_rem().max(palette.rem_ratio(space_8())))), border: UiRect::all(Val::Rem(edge_width_rem)), border_radius: BorderRadius::all(Val::Rem(radius_rem)) }
            SystemDashboardCard
            BackgroundColor({ fill })
            BorderColor::all(edge)
            BoxShadow({ shadows })
            Children [ @{grain} -- {parts}]
        }) as Box<dyn Scene>
        })
        .collect::<Vec<_>>();
    let notice: Vec<Box<dyn Scene>> = if budget.count == 0 {
        vec![Box::new(
            bsn! { Text({t("dashboard.resize").to_owned()}) TextRole(Role::Caption) TextLayout { linebreak: LineBreak::WordBoundary } Node { width: percent(100), min_width: px(0.0) } },
        )]
    } else {
        Vec::new()
    };
    bsn! { Node { width: percent(100), flex_direction: FlexDirection::Row, flex_wrap: FlexWrap::Wrap, column_gap: px(space_8()), row_gap: px(space_8()) } Children [{cards} -- {notice}] }
}
fn resize(
    mut state: ResMut<SystemDashboardState>,
    bodies: Query<&ComputedNode, With<SystemBody>>,
    mut paint: ResMut<SystemPaint>,
) {
    if state.section != SystemPageSection::Dashboard {
        return;
    }
    let size = bodies
        .iter()
        .next()
        .map(|node| node.size() * node.inverse_scale_factor());
    let Some(size) = size.filter(|size| size.x > 0.0 && size.y > 0.0) else {
        return;
    };
    if state.layout != Some((size.x, size.y)) {
        state.layout = Some((size.x, size.y));
        paint.dirty = true;
    }
}
pub(crate) fn paint_charts(
    mut charts: Query<(
        Entity,
        &ComputedNode,
        &SystemDashboardCurve,
        &mut CurveMeasurement,
    )>,
    mut access: CurvePaintAccess,
) {
    for (entity, node, curve, mut last) in &mut charts {
        let size = node.size() * node.inverse_scale_factor();
        if size.x > 0.0
            && size.y > 0.0
            && last.0 != Some((size.x, size.y))
            && paint_curve_at_size(
                &mut access,
                entity,
                size,
                &curve.samples,
                curve.ceiling,
                curve.color,
            )
        {
            last.0 = Some((size.x, size.y));
        }
    }
}

pub(crate) fn presented<'a>(
    charts: impl IntoIterator<
        Item = (
            &'a SystemDashboardCurve,
            &'a CurveMeasurement,
            &'a ComputedNode,
        ),
    >,
) -> bool {
    let mut count = 0;
    let mut seen = Vec::new();
    for (curve, measured, node) in charts {
        count += 1;
        if seen.contains(&curve.metric) {
            return false;
        }
        seen.push(curve.metric);
        if measured.0.is_none()
            || node.size().y <= 0.0
            || curve
                .samples
                .iter()
                .filter(|value| value.is_finite())
                .count()
                < 2
        {
            return false;
        }
    }
    count > 0
}

/// A dashboard metric card is painted only after its measured node has a
/// non-zero footprint.
#[must_use]
pub(crate) fn card_painted(node: &ComputedNode) -> bool {
    node.size().x > 0.0 && node.size().y > 0.0
}

/// Capture readiness for the System dashboard's painted output.
///
/// The painted curves are the strongest evidence. A compact layout may
/// legitimately omit chart height while still painting the metric card, or
/// admit no card and paint the resize notice instead. Only
/// `SystemDashboardCard` nodes may satisfy the card branch; arbitrary page
/// chrome must never make the capture ready.
#[must_use]
pub(crate) fn capture_ready(
    charts_presented: bool,
    metric_card_painted: bool,
    resize_notice_painted: bool,
) -> bool {
    charts_presented || metric_card_painted || resize_notice_painted
}
