//! CPU performance view: one dominant aggregate utilization graph above an
//! elastic per-core matrix, plus the shared pinned details surface.

use taskmanager_ui::theme_binding::definite_length;
use taskmanager_ui::theme_binding::font_size;
use taskmanager_ui::theme_binding::font_weight;
use taskmanager_ui::theme_binding::hsla;
mod details_panel;
mod msr_readouts;
mod package_power;
mod per_core;
mod per_core_grid;
mod stats;

pub(crate) use msr_readouts::MsrReadoutsInputs;
pub(crate) use package_power::PackagePowerInputs;

use msr_readouts::MsrReadoutsModel;
use package_power::PackagePowerModel;

/// The escalation-backed readout subsections of the CPU details panel,
/// projected once per render and painted in a fixed order (package power,
/// then MSR readouts). One argument so the pinned renderer stays inside the
/// shared argument budget.
pub(crate) struct EscalationReadouts {
    pub package_power: PackagePowerModel,
    pub msr_readouts: MsrReadoutsModel,
    /// The real-time thermal-status / PROCHOT per-node segments from the
    /// privileged `telemetry.cpu.msr` lane, or an empty vector when the lane
    /// produced no accepted snapshot. The details panel paints one row per
    /// node beside the cumulative thermal-throttle counters.
    pub thermal_status_segments: Vec<String>,
}

// Single source for the CPUID identity rows, the P/E/LP core-class row
// projection and the socket-count fold: the CPU page's details panel and the
// System page's CPU section all consume them (ADR-020). The pure spec-row
// builder `cpu_spec_rows` stays CPU-page-internal until a second surface
// genuinely shares its formats.
pub(super) use details_panel::{cpu_identity_rows, heterogeneous_core_rows, sockets_row};

use gpui::{
    AbsoluteLength, AnyElement, DefiniteLength, Div, FontWeight, InteractiveElement, IntoElement,
    ParentElement, ScrollHandle, Styled, TextStyle, Window, div, px,
};
use taskforest_core::core::units::UnitPreferences;
use taskmanager_telemetry_store::TelemetryStore;

use crate::gpui_app::formatting::{self, GraphUnit};
use crate::gpui_app::graph::{GraphCacheHandle, GraphHover};
use crate::gpui_app::perf_views::{
    ChartSpec, HEADLINE_COMPANION_FLOOR, HeadlineSurface, PerfPageProps, perf_page,
};
use crate::gpui_app::theme::ui_font_with_fallback;
pub(crate) use per_core::CpuHistoryCache;
pub(crate) use per_core::per_core_cell_label;
use stats::CpuLiveStats;
use std::cell::RefCell;
use std::rc::Rc;
use taskforest_core::core::hardware::HardwareInfo;
use taskforest_core::core::metrics::{
    CpuFrequencySource, CpuMetrics, CpuTemperatureSource, SystemSnapshot,
};
use taskmanager_application::i18n;
use taskmanager_shell::presentation::msr_thermal_status_segments;
use taskmanager_theme::Theme;
use taskmanager_theme::tokens;
use taskmanager_ui_contract::presentation::budget::PerformancePageBudget;
use taskmanager_ui_contract::presentation::vocabulary::PerformanceChartInventory;

pub(super) fn cpu_frequency_readout(frequency_mhz: Option<u64>) -> String {
    crate::gpui_app::formatting::optional_ghz(frequency_mhz)
}

fn cpu_frequency_readout_for_source(
    frequency_value: Option<u64>,
    source: CpuFrequencySource,
) -> String {
    match (frequency_value, source) {
        (Some(value), CpuFrequencySource::BogoMips) => format!("{value}.00 BogoMIPS"),
        (frequency, CpuFrequencySource::Native) => cpu_frequency_readout(frequency),
        (None, CpuFrequencySource::BogoMips) => formatting::missing_value(),
    }
}

pub(super) fn cpu_temperature_readout(temperature_c: Option<f32>) -> String {
    temperature_c.map_or_else(formatting::missing_value, |temperature| {
        format!("{:.0} °C", temperature.round())
    })
}

/// One temperature readout formatted for its source (the BogoMIPS
/// `cpu_frequency_readout_for_source` counterpart): a labeled-fallback tier
/// appends the source qualifier so a CPU-package-labeled channel on another
/// hwmon chip — or an ACPI thermal zone — never masquerades as a dedicated
/// CPU sensor chip. Native chips and missing values are unchanged.
fn cpu_temperature_readout_for_source(
    temperature_c: Option<f32>,
    source: CpuTemperatureSource,
) -> String {
    let readout = cpu_temperature_readout(temperature_c);
    match source.qualifier_note_key() {
        Some(key) if temperature_c.is_some() => format!("{readout} · {}", i18n::t(key)),
        _ => readout,
    }
}

/// All straight-through CPU-page render inputs (design-debt #1 props
/// consolidation). `core_history` stays a separate `&mut` parameter: it is
/// per-window cache state mutated during render, not a read-only input.
pub(crate) struct CpuViewProps<'a> {
    pub theme: &'a Theme,
    pub snap: &'a SystemSnapshot,
    pub telemetry: &'a TelemetryStore,
    pub hardware: &'a HardwareInfo,
    pub hover_slot: &'a Rc<RefCell<Option<GraphHover>>>,
    pub graph_settings: crate::gpui_app::graph::GraphSettings,
    pub graph_cache: GraphCacheHandle,
    pub layout: PerformancePageBudget,
    pub title_action: Option<AnyElement>,
    /// Presentation unit preferences for the details panel spec list.
    pub units: UnitPreferences,
    /// Shared package-power request session + lane capability for the
    /// details panel's package-power subsection.
    pub package_power: PackagePowerInputs<'a>,
    /// Shared MSR-readout request session + lane capability for the details
    /// panel's MSR subsection.
    pub msr_readouts: MsrReadoutsInputs<'a>,
    /// Scroll state for the complete CPU details projection. It is separate
    /// from the page/chart viewport so the graph and device selector remain
    /// stable while a user inspects lower topology rows.
    pub details_scroll: &'a ScrollHandle,
}

pub(crate) fn render_cpu(
    props: CpuViewProps<'_>,
    core_history: &mut CpuHistoryCache,
    window: &Window,
) -> Div {
    let CpuViewProps {
        theme,
        snap,
        telemetry,
        hardware,
        hover_slot,
        graph_settings,
        graph_cache,
        layout,
        title_action,
        units,
        package_power,
        msr_readouts,
        details_scroll,
    } = props;
    let package_model = package_power::package_power_model(&package_power);
    let msr_model = msr_readouts::msr_readouts_model(&msr_readouts);
    let thermal_status_segments = msr_thermal_status_segments(msr_readouts.state);
    let escalation = EscalationReadouts {
        package_power: package_model,
        msr_readouts: msr_model,
        thermal_status_segments,
    };
    let cpu = &snap.cpu;
    let stats = CpuLiveStats::from_snapshot(snap);
    let aggregate_series = core_history.aggregate(telemetry);
    let core_series = core_history.refresh(telemetry);
    // The per-core matrix is the Full-inventory companion; an aggregate-only
    // budget keeps one readable headline chart.
    //
    // Vertical page policy: the matrix composes only when its summed row
    // floors fit beneath the headline's floor — a band that cannot meet its
    // minimums hides WHOLE and hands the viewport to the aggregate graph
    // (never squeezed half-visible rows). `content_height == 0.0` is the
    // legacy no-frame budget: fall back to the coarse inventory gate only.
    let matrix_min_height = per_core_grid::min_height(&stats, hardware);
    // The headline is not a fixed 200px reservation. When the matrix is
    // admitted, allocate the exact remaining height between the shared
    // headline floor and the matrix floor, capped at the normal compact
    // headline ceiling. This makes a 1280x720 frame shrink the big graph
    // smoothly enough to retain the small-core matrix, while a truly short
    // frame still drops the whole matrix before any row can clip.
    let readout_band = CpuReadoutBand::new(window, theme, &stats, layout.main_width);
    let matrix_headline_height =
        cpu_matrix_headline_height(layout, readout_band.height, matrix_min_height);
    let below =
        if layout.chart_inventory.includes_extended_charts() && matrix_headline_height.is_some() {
            Some(
                per_core_grid::render(
                    theme,
                    &stats,
                    hardware,
                    &core_series,
                    graph_settings,
                    graph_cache.clone(),
                )
                .into_any_element(),
            )
        } else {
            None
        };
    // Headline-stays-small: while the matrix carries the page, the aggregate
    // chart is capped — it is the clear-at-a-glance surface. When the matrix
    // hides, the cap lifts and the headline fills the viewport.
    let mut headline = ChartSpec::headline(
        "cpu-headline-graph",
        "cpu-headline-graph",
        aggregate_series.usage,
        theme.cpu,
        GraphUnit::Percent,
    );
    if let Some(headline_height) = matrix_headline_height {
        headline = headline.with_max_height(px(headline_height));
    }
    perf_page(PerfPageProps {
        theme,
        title: i18n::t("common.cpu").to_owned(),
        subtitle: cpu_brand(cpu),
        title_action,
        vital_line: None,
        header_extra: Some(readout_band.render(theme).into_any_element()),
        headline: HeadlineSurface::Charts(vec![headline]),
        below,
        stats: details_panel::render_pinned(
            theme,
            snap,
            hardware,
            &stats.details,
            units,
            &escalation,
            details_scroll,
        ),
        stats_footer: None,
        hover_slot,
        graph_cache,
        graph_settings,
        budget: layout,
    })
}

/// The measured single-line title row.
const CPU_TITLE_ROW_HEIGHT: f32 = 48.0;
/// The headline card's ceiling while the per-core matrix is visible.
const HEADLINE_CAP_WITH_MATRIX: f32 = 200.0;

struct CpuReadoutItem {
    label: String,
    value: String,
    primary: bool,
    width: f32,
}

/// The typed readout band: the exact row partition the renderer paints and the
/// vertical footprint the matrix allocator charges. Row widths and line
/// heights come from the same text styles the readout elements use, so the
/// fit check cannot drift from the painted header.
struct CpuReadoutBand {
    rows: Vec<Vec<CpuReadoutItem>>,
    row_height: f32,
    line_height: DefiniteLength,
    height: f32,
}

impl CpuReadoutBand {
    fn new(window: &Window, theme: &Theme, stats: &CpuLiveStats, available_width: f32) -> Self {
        let label_style = readout_text_style(
            window,
            theme,
            font_size(tokens::FONT_13),
            font_weight(tokens::FONT_WEIGHT_BOLD),
        );
        let primary_value_style = readout_text_style(
            window,
            theme,
            font_size(tokens::FONT_20),
            font_weight(tokens::FONT_WEIGHT_EXTRA_BOLD),
        );
        let secondary_value_style = readout_text_style(
            window,
            theme,
            font_size(tokens::FONT_18),
            font_weight(tokens::FONT_WEIGHT_EXTRA_BOLD),
        );
        let mut items = Vec::with_capacity(4);
        push_readout_item(
            &mut items,
            window,
            &label_style,
            &primary_value_style,
            i18n::t("common.utilization"),
            &stats.utilization_readout,
            true,
        );
        if let Some(value) = &stats.frequency_readout {
            push_readout_item(
                &mut items,
                window,
                &label_style,
                &secondary_value_style,
                i18n::t("cpu.frequency"),
                value,
                false,
            );
        }
        if let Some(value) = &stats.temperature_readout {
            push_readout_item(
                &mut items,
                window,
                &label_style,
                &secondary_value_style,
                i18n::t("common.temperature"),
                value,
                false,
            );
        }
        if let Some(value) = &stats.power_readout {
            push_readout_item(
                &mut items,
                window,
                &label_style,
                &secondary_value_style,
                i18n::t("common.power"),
                value,
                false,
            );
        }

        let mut rows: Vec<Vec<CpuReadoutItem>> = Vec::with_capacity(items.len());
        let mut row = Vec::with_capacity(items.len());
        let mut row_width = 0.0;
        for item in items {
            let next_gap = if row.is_empty() {
                0.0
            } else {
                tokens::SPACE_16.0
            };
            if !row.is_empty() && row_width + next_gap + item.width > available_width.max(0.0) {
                rows.push(std::mem::take(&mut row));
                row_width = 0.0;
            }
            if !row.is_empty() {
                row_width += tokens::SPACE_16.0;
            }
            row_width += item.width;
            row.push(item);
        }
        if !row.is_empty() {
            rows.push(row);
        }

        let row_height = f32::from(
            primary_value_style
                .line_height_in_pixels(window.rem_size())
                .max(secondary_value_style.line_height_in_pixels(window.rem_size()))
                .max(label_style.line_height_in_pixels(window.rem_size())),
        )
        .max(1.0);
        let height = row_height * rows.len() as f32
            + tokens::SPACE_16.0 * rows.len().saturating_sub(1) as f32;
        Self {
            rows,
            row_height,
            line_height: primary_value_style.line_height,
            height,
        }
    }

    fn render(&self, theme: &Theme) -> Div {
        let mut band = div()
            .debug_selector(|| "tm-cpu-readouts".to_string())
            .flex()
            .flex_col()
            .gap(definite_length(tokens::SPACE_16))
            .w_full()
            .min_w(px(0.0));
        for row in &self.rows {
            let mut row_element = div()
                .flex()
                .flex_row()
                .items_center()
                .h(px(self.row_height))
                .gap(definite_length(tokens::SPACE_16))
                .w_full()
                .min_w(px(0.0))
                .line_height(self.line_height);
            for item in row {
                row_element = row_element.child(readout(theme, item, self.line_height));
            }
            band = band.child(row_element);
        }
        band
    }
}

fn readout_text_style(
    window: &Window,
    theme: &Theme,
    size: AbsoluteLength,
    weight: FontWeight,
) -> TextStyle {
    let font = ui_font_with_fallback(theme);
    let mut style = window.text_style();
    style.font_family = font.family;
    style.font_features = font.features;
    style.font_fallbacks = font.fallbacks;
    style.font_size = size;
    style.font_weight = weight;
    style
}

fn measured_readout_text(window: &Window, style: &TextStyle, text: &str) -> f32 {
    let run = style.to_run(text.len());
    let layout = window.text_system().layout_line(
        text,
        style.font_size.to_pixels(window.rem_size()),
        &[run],
        None,
    );
    f32::from(layout.width)
}

fn push_readout_item(
    items: &mut Vec<CpuReadoutItem>,
    window: &Window,
    label_style: &TextStyle,
    value_style: &TextStyle,
    label: &str,
    value: &str,
    primary: bool,
) {
    let width = measured_readout_text(window, label_style, label)
        + tokens::SPACE_6.0
        + measured_readout_text(window, value_style, value);
    items.push(CpuReadoutItem {
        label: label.to_owned(),
        value: value.to_owned(),
        primary,
        width,
    });
}

/// The complete non-chart footprint above and below the headline + matrix
/// pair: title row, the real readout-band row count, the three shared
/// `perf_page` gaps, and the viewport's own bottom safety inset. The tile
/// allocator must never use a smaller estimate than the rows `readout_band`
/// paints, or `overflow_hidden` will turn a whole-group admission into a
/// clipped tail.
fn cpu_non_chart_footprint(readout_band_height: f32) -> f32 {
    CPU_TITLE_ROW_HEIGHT + readout_band_height + 3.0 * tokens::SPACE_10.0 + tokens::SPACE_12.0
}

fn cpu_matrix_headline_height(
    layout: PerformancePageBudget,
    readout_band_height: f32,
    matrix_min_height: f32,
) -> Option<f32> {
    if layout.chart_inventory != PerformanceChartInventory::Full {
        return None;
    }
    if layout.content_height <= 0.0 {
        return Some(HEADLINE_CAP_WITH_MATRIX);
    }
    let available =
        layout.content_height - cpu_non_chart_footprint(readout_band_height) - matrix_min_height;
    matrix_headline_height_from_available(available)
}

pub(crate) fn matrix_headline_height_from_available(available: f32) -> Option<f32> {
    (available >= HEADLINE_COMPANION_FLOOR).then(|| available.min(HEADLINE_CAP_WITH_MATRIX))
}

fn cpu_brand(cpu: &CpuMetrics) -> String {
    cpu.brand
        .as_deref()
        .map(str::trim)
        .filter(|brand| !brand.is_empty())
        .map_or_else(formatting::missing_value, str::to_string)
}

fn readout(theme: &Theme, item: &CpuReadoutItem, line_height: DefiniteLength) -> Div {
    div()
        .flex()
        .items_center()
        .gap(definite_length(tokens::SPACE_6))
        .line_height(line_height)
        .child(
            div()
                .text_size(font_size(tokens::FONT_13))
                .font_weight(font_weight(tokens::FONT_WEIGHT_BOLD))
                .text_color(hsla(if item.primary { theme.fg } else { theme.fg_dim }))
                .child(item.label.clone()),
        )
        .child(
            div()
                .text_size(font_size(if item.primary {
                    tokens::FONT_20
                } else {
                    tokens::FONT_18
                }))
                .font_weight(font_weight(tokens::FONT_WEIGHT_EXTRA_BOLD))
                .text_color(hsla(theme.fg))
                .child(item.value.clone()),
        )
}

#[cfg(test)]
#[path = "../../tests/gui/gpui_gpui_app_cpu_view_topology_tests.rs"]
mod topology_tests;
