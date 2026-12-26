//! test-intent: behavior
//!
//! The chart's readable amplitude: a short window scales to its own range,
//! the area under the curve is painted, and the grid reads as a grid.

use nsh_core::canvas::{CanvasOp, GradientShape, Num, Paint, PathOp};
use nsh_core::prelude::*;

use super::paint::{PlotAxis, TracePaint, draw_backdrop};
use super::plot::caption_for;
use taskmanager_nsh_surface::bridge::chart_cards::{ChartId, PerformanceCharts, Traces};
use taskmanager_nsh_surface::bridge::{Session, ViewModel};
use taskmanager_shell::presentation::missing_value;

/// The demo session's CPU page: the headline card over the shared 25-sample
/// demo history in the default 60-slot frame.
fn cpu_vm() -> ViewModel {
    Session::demo().view_model()
}

fn tint() -> Hsla {
    hsla(0.38, 0.5, 0.5, 1.0)
}

/// The y rows the drawn curve occupies: every `MoveTo` start and `CubicTo`
/// endpoint the painter recorded.
fn curve_rows(ops: &[CanvasOp]) -> Vec<f32> {
    ops.iter()
        .filter_map(|op| match op {
            CanvasOp::Path(PathOp::MoveTo(_, y)) => Some(*y),
            CanvasOp::Path(PathOp::CubicTo(coords)) => Some(coords[5]),
            _ => None,
        })
        .filter_map(|num| match num {
            Num::Const(value) => Some(value),
            _ => None,
        })
        .collect()
}

fn extent(rows: &[f32]) -> f32 {
    rows.iter().copied().fold(f32::NEG_INFINITY, f32::max)
        - rows.iter().copied().fold(f32::INFINITY, f32::min)
}

/// A short window in a large capacity frame must fill the plot: its own
/// variation sets the vertical domain instead of the declared full scale
/// squashing it against the baseline.
#[test]
fn a_short_window_scales_to_its_own_range() {
    let vm = cpu_vm();
    let card = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("CPU headline");
    assert!(
        card.traces.span() >= 2 && card.traces.span() < card.capacity,
        "the demo window is short of the frame's capacity"
    );
    let [low, high] = card.axis();
    let samples = card.traces.primary;
    let observed = samples.iter().copied().filter(|v| v.is_finite());
    let min = observed.clone().fold(f32::INFINITY, f32::min);
    let max = observed.fold(f32::NEG_INFINITY, f32::max);
    assert!(
        low >= 0.0 && low <= min,
        "the axis brackets the window's floor with margin: {low} vs {min}"
    );
    assert!(
        high >= max && high < 100.0,
        "the axis brackets the window's ceiling with margin: {high} vs {max}"
    );

    let height = 200.0;
    let painted = |axis| {
        extent(&curve_rows(
            &card
                .traces
                .draw_range(axis, 400.0, height, card.capacity, None)
                .finish()
                .ops,
        ))
    };
    let windowed = painted(card.axis());
    let declared = painted([0.0, card.peak]);
    assert!(
        windowed > height * 0.5,
        "the window's variation fills the plot: {windowed} of {height}"
    );
    assert!(
        windowed > declared * 2.0,
        "the window axis is much taller than the declared scale: {windowed} vs {declared}"
    );
}

/// A window that has filled the frame keeps the declared scale: a settled
/// chart reads against a stable, comparable axis instead of re-zooming on
/// every quiet stretch.
#[test]
fn a_full_window_keeps_the_declared_scale() {
    let mut vm = cpu_vm();
    let span = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("CPU headline")
        .traces
        .span();
    vm.chart_capacity = span;
    let card = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("CPU headline");
    assert_eq!(card.traces.span(), card.capacity);
    assert_eq!(card.axis(), [0.0, card.peak]);
    assert_eq!(
        card.peak, 100.0,
        "a percentage card declares the full scale"
    );
}

/// The hover marker and the drawn curve share one vertical mapping: the
/// marker sits on the curve it reports, never beside it.
#[test]
fn the_hover_marker_lands_on_the_drawn_curve() {
    let vm = cpu_vm();
    let card = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("CPU headline");
    let ops = card
        .traces
        .draw_range(card.axis(), 400.0, 200.0, card.capacity, Some(1))
        .finish()
        .ops;
    let markers = ops
        .iter()
        .filter_map(|op| match op {
            CanvasOp::FillRect([_, y, _, side]) => match (y, side) {
                (Num::Const(y), Num::Const(side)) if *side == 5.0 => Some(*y),
                _ => None,
            },
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(markers.len(), 1, "one marker for one hovered sample");
    // The square is centered on the sample, so its top-left corner sits half
    // a side above the row the curve passes through.
    let center = markers[0] + 2.5;
    let rows = curve_rows(&ops);
    assert!(
        rows.iter().any(|row| (row - center).abs() < 1.0),
        "the marker center {center} must sit on a curve row {rows:?}"
    );
}

/// A gap stays a gap: the fill never bridges two runs across an outage.
#[test]
fn the_area_fill_never_bridges_a_gap() {
    let samples = [40.0, 45.0, f32::NAN, 55.0, 60.0];
    let ops = draw_backdrop(
        Traces::single(&samples),
        [0.0, 100.0],
        400.0,
        200.0,
        120,
        tint(),
        0.0,
    )
    .finish()
    .ops;
    let fills = ops
        .iter()
        .filter(|op| matches!(op, CanvasOp::Fill(None, _)))
        .count();
    assert_eq!(fills, 2, "each finite run fills its own area");
}

/// The area under the curve is painted with a gradient wash, not left bare.
#[test]
fn the_area_under_the_curve_is_painted_with_a_gradient() {
    let samples = [30.0, 50.0, 42.0, 60.0];
    let ops = draw_backdrop(
        Traces::single(&samples),
        [0.0, 100.0],
        400.0,
        200.0,
        120,
        tint(),
        0.0,
    )
    .finish()
    .ops;
    let gradients = ops
        .iter()
        .filter(|op| matches!(op, CanvasOp::FillStyle(Paint::Gradient(_))))
        .count();
    assert_eq!(gradients, 1, "the wash is one vertical gradient");
    assert!(
        ops.iter().any(|op| matches!(op, CanvasOp::Fill(None, _))),
        "the wash is actually filled"
    );
}

/// The wash's strongest color sits where the curve is and fades out at the
/// baseline: the area reads as the shape of the curve.
#[test]
fn the_wash_fades_from_the_curve_down_to_the_baseline() {
    let samples = [30.0, 50.0, 42.0, 60.0];
    let ops = draw_backdrop(
        Traces::single(&samples),
        [0.0, 100.0],
        400.0,
        200.0,
        120,
        tint(),
        0.0,
    )
    .finish()
    .ops;
    let Some(CanvasOp::FillStyle(Paint::Gradient(gradient))) = ops
        .iter()
        .find(|op| matches!(op, CanvasOp::FillStyle(Paint::Gradient(_))))
    else {
        panic!("the wash carries a gradient");
    };
    let alphas = gradient
        .stops
        .iter()
        .map(|(_, color)| color.to_f64().3)
        .collect::<Vec<_>>();
    assert!(alphas.len() >= 2, "the wash fades through its stops");
    assert!(
        alphas[0] > alphas[alphas.len() - 1],
        "the wash is strongest at the curve: {alphas:?}"
    );
    // The reference surface's own wash reads at ~0.29 under the curve and
    // ~0.02 at the baseline, so the top stop must carry the shared
    // `CHART_AREA_TOP_ALPHA` weight and the baseline must fade out.
    assert!(
        alphas[0] >= 0.3,
        "the wash must read against the card, not vanish into it: {alphas:?}"
    );
    assert!(
        alphas[alphas.len() - 1] <= 0.05,
        "the wash fades out at the baseline: {alphas:?}"
    );
}

/// The y rows of the first filled wash path: everything after the gradient
/// fill style, before the next fill style.
fn wash_rows(ops: &[CanvasOp]) -> Vec<f32> {
    let start = ops
        .iter()
        .position(|op| matches!(op, CanvasOp::FillStyle(Paint::Gradient(_))))
        .expect("a gradient wash");
    curve_rows(&ops[start..])
}

/// The wash is anchored to the curve's own height, not to the canvas' top:
/// a gradient anchored at the top puts a low curve in the gradient's faded
/// tail, which is exactly how the area fill used to become invisible.
#[test]
fn the_wash_is_anchored_to_the_curve_not_to_the_canvas_top() {
    let samples = [40.0, 50.0, 45.0, 55.0];
    let height = 200.0;
    let ops = draw_backdrop(
        Traces::single(&samples),
        [0.0, 100.0],
        400.0,
        height,
        120,
        tint(),
        0.0,
    )
    .finish()
    .ops;
    let Some(CanvasOp::FillStyle(Paint::Gradient(gradient))) = ops
        .iter()
        .find(|op| matches!(op, CanvasOp::FillStyle(Paint::Gradient(_))))
    else {
        panic!("the wash carries a gradient");
    };
    let GradientShape::Linear { start, end } = gradient.shape else {
        panic!("the wash is a vertical gradient");
    };
    let top = start.y.0;
    let bottom = end.y.0;
    assert!(
        top > 0.0 && top < height,
        "the wash starts inside the frame, not at its top: {top}"
    );
    assert!(
        (bottom - height).abs() < 0.01,
        "the wash ends at the baseline: {bottom} of {height}"
    );
    // The wash's own top edge is where its highest curve row is: the
    // strongest stop sits on the curve, not on the canvas' top.
    let rows = wash_rows(&ops);
    let highest = rows.iter().copied().fold(f32::INFINITY, f32::min);
    assert!(
        (highest - top).abs() < 1.0,
        "the wash starts at the curve: the curve reaches {highest}, the wash starts at {top}"
    );
}

/// The grid reads as a grid: it is drawn, it is visible, and its step count
/// follows the frame instead of being a fixed hatch.
#[test]
fn the_grid_reads_and_scales_with_the_frame() {
    let grid = |width: f32, height: f32| {
        draw_backdrop(
            Traces::single(&[40.0, 50.0]),
            [0.0, 100.0],
            width,
            height,
            120,
            tint(),
            0.0,
        )
        .finish()
        .ops
    };
    let small = grid(200.0, 60.0);
    let large = grid(800.0, 240.0);
    let rules = |ops: &[CanvasOp]| {
        ops.iter()
            .filter(|op| matches!(op, CanvasOp::Path(PathOp::LineTo(..))))
            .count()
    };
    assert!(rules(&small) > 0, "a grid is drawn");
    assert!(
        rules(&large) > rules(&small),
        "a bigger frame carries more rules: {} vs {}",
        rules(&large),
        rules(&small)
    );
    let alpha = small
        .iter()
        .find_map(|op| match op {
            CanvasOp::GlobalAlpha(Num::Const(alpha)) => Some(*alpha),
            _ => None,
        })
        .expect("the grid carries its own alpha");
    // The reference surface's own grid reads at ~0.13 on the captured
    // pixels; the old 0.07 was barely half that and vanished into the card.
    assert!(
        alpha >= 0.12,
        "the grid must be visible against the card: {alpha}"
    );
}

/// A window with one observation still owns the right edge and stays
/// hoverable; an empty window paints nothing at all.
#[test]
fn degenerate_frames_stay_honest() {
    let ops = Traces::single(&[40.0])
        .draw_range([0.0, 100.0], 200.0, 60.0, 120, None)
        .finish()
        .ops;
    assert!(
        ops.iter()
            .any(|op| matches!(op, CanvasOp::FillRect([_, _, Num::Const(3.0), _]))),
        "the single observation is marked"
    );
    assert!(
        Traces::single(&[])
            .draw_range([0.0, 100.0], 200.0, 60.0, 120, None)
            .finish()
            .ops
            .is_empty(),
        "an empty window paints nothing"
    );
}

/// A compact per-core cell swaps its headline number to the sample under the
/// pointer, using the same `Traces::offset_at` mapping as the hover marker.
/// A provider gap has no reading and shows the shared missing-value dash
/// rather than repeating the newest value or inventing zero.
#[test]
fn a_core_cell_hover_readout_follows_the_shared_sample_mapping() {
    let mut vm = cpu_vm();
    let span = vm.per_core_series[0].len();
    assert!(span >= 4, "the demo core window has history");
    vm.per_core_series[0][2] = f32::NAN;
    let capacity = vm.chart_capacity;
    let width = 160.0;
    let traces = Traces::single(&vm.per_core_series[0]);
    for step in 0..=span * 2 {
        let x = width * step as f32 / (span * 2) as f32;
        let Some(offset) = traces.offset_at(x, width, capacity) else {
            continue;
        };
        let expected = {
            let card = PerformanceCharts::new(&vm)
                .card(ChartId::CpuCore(0))
                .expect("core cell");
            card.format_value(card.traces.at(offset)[0])
        };
        let caption = caption_for(
            PerformanceCharts::new(&vm).card(ChartId::CpuCore(0)),
            Some(offset),
            true,
        );
        assert_eq!(caption.current_value, expected, "x={x}, offset={offset}");
    }
    let newest = {
        let card = PerformanceCharts::new(&vm)
            .card(ChartId::CpuCore(0))
            .expect("core cell");
        card.current_value()
    };
    let gap = caption_for(
        PerformanceCharts::new(&vm).card(ChartId::CpuCore(0)),
        Some(span - 1 - 2),
        true,
    )
    .current_value;
    assert_eq!(gap, missing_value());
    assert_ne!(gap, newest, "a gap must not repeat the newest reading");
}

/// The hover marker lands on the exact `PlotAxis` row for every observed
/// lane, and a gap lane contributes neither a marker nor a reading.
#[test]
fn a_dual_hover_marks_only_the_observed_lanes_on_their_axis_rows() {
    let lane_a = [20.0, 30.0, f32::NAN, 50.0];
    let lane_b = [10.0, 15.0, 25.0, 35.0];
    let aggregate = [30.0, 45.0, 25.0, 85.0];
    let traces = Traces {
        primary: &lane_a,
        secondary: &lane_b,
        aggregate: &aggregate,
    };
    let axis = [0.0, 100.0];
    let width = 400.0;
    let height = 200.0;
    let offset = 2;
    let ops = traces
        .draw_range(axis, width, height, 8, Some(offset))
        .finish()
        .ops;
    let values = traces.at(offset);
    let expected = values.into_iter().flatten().collect::<Vec<_>>();
    assert_eq!(expected.len(), 3, "primary, secondary and aggregate");
    let markers = ops
        .iter()
        .filter_map(|op| match op {
            CanvasOp::FillRect([_, Num::Const(y), Num::Const(5.0), _]) => Some(*y + 2.5),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(markers.len(), expected.len());
    let plot_axis = PlotAxis::new(axis, height, 0.0);
    for (row, value) in markers.iter().zip(expected) {
        let expected_row = plot_axis.y(value);
        assert!(
            (row - expected_row).abs() < 0.01,
            "marker {row} != axis row {expected_row}"
        );
    }
    let gap = traces
        .draw_range(axis, width, height, 8, Some(1))
        .finish()
        .ops;
    assert_eq!(
        gap.iter()
            .filter(|op| matches!(op, CanvasOp::FillRect([_, _, Num::Const(5.0), _])))
            .count(),
        2,
        "the gap lane has no marker, the other two lanes do"
    );
}
