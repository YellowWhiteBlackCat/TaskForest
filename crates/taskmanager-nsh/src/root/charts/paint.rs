//! One chart grid for paint and pointer resolution. Positions are stored
//! as offsets from the right so shorter lanes and growing windows line up.

use nsh_core::SvgPaint;
use nsh_core::canvas::{CanvasGradient, LineCap, LineJoin};
use nsh_core::geometry::{point, px};
use nsh_core::prelude::*;
use taskmanager_shell::presentation::{ChartSlots, finite_max_floored};
use taskmanager_theme::tokens::{
    CHART_AREA_TOP_ALPHA, CHART_GRID_ALPHA, CHART_GRID_ROW_SPACING, CHART_GRID_SPACING,
};
use zhuge_ui_core::value::interval_fraction;

use taskmanager_nsh_surface::bridge::chart_cards::Traces;

use super::curve::append_smooth_run;

/// The canvas is the desktop adapter for a shared plot, not a data owner.
pub(super) trait TracePaint: Sized {
    fn draw(
        self,
        peak: f32,
        width: f32,
        height: f32,
        capacity: usize,
        hover: Option<usize>,
    ) -> Painter {
        self.draw_range([0.0, peak], width, height, capacity, hover)
    }

    fn draw_range(
        self,
        axis: [f32; 2],
        width: f32,
        height: f32,
        capacity: usize,
        hover: Option<usize>,
    ) -> Painter {
        self.draw_range_padded(axis, width, height, capacity, hover, 0.0)
    }

    fn draw_range_padded(
        self,
        axis: [f32; 2],
        width: f32,
        height: f32,
        capacity: usize,
        hover: Option<usize>,
        top_pad: f32,
    ) -> Painter;
}

/// The vertical mapping of one plot: the value range the axis declares and
/// the pixel row a value lands on.
///
/// One owner for both directions: the drawn curve and the hover marker read
/// the same mapping, so a marker can never point beside the value it
/// reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PlotAxis {
    low: f32,
    high: f32,
    top_pad: f32,
    plot_h: f32,
}

impl PlotAxis {
    /// The axis a declared `[low, high]` range maps onto inside a frame of
    /// `height` pixels with `top_pad` reserved at the top for the caption.
    ///
    /// A non-finite or inverted range collapses to the neutral `[0, 1]`
    /// scale: a broken axis must not fabricate amplitude out of a division by
    /// zero.
    pub(super) fn new([low, high]: [f32; 2], height: f32, top_pad: f32) -> Self {
        let low = if low.is_finite() { low } else { 0.0 };
        let high = if high.is_finite() && high > low {
            high
        } else {
            low + 1.0
        };
        let top_pad = if top_pad.is_finite() {
            top_pad.clamp(0.0, (height - 1.0).max(0.0))
        } else {
            0.0
        };
        Self {
            low,
            high,
            top_pad,
            plot_h: (height - top_pad).max(1.0),
        }
    }

    /// The pixel row a value lands on. A value outside the declared range
    /// clamps to the range's edge, so a sample above the ceiling is drawn at
    /// the ceiling rather than off the frame.
    pub(super) fn y(&self, value: f32) -> f32 {
        self.top_pad + self.plot_h * (1.0 - interval_fraction(value, self.low, self.high, 0.0))
    }
}

/// The axis a set of samples draws against: the declared range when it is
/// usable, the samples' own greatest finite value otherwise.
///
/// A declared ceiling of zero or less means the caller had no scale to
/// offer, so the window's own peak takes over rather than collapsing every
/// sample onto the baseline. A declared floor that is not below the ceiling
/// is dropped: the baseline stays the floor's zero.
fn resolve_axis(axis: [f32; 2], traces: Traces<'_>) -> [f32; 2] {
    let samples = traces
        .primary
        .iter()
        .chain(traces.secondary)
        .chain(traces.aggregate)
        .copied()
        .collect::<Vec<_>>();
    let [low, high] = axis;
    let top = if high.is_finite() && high > 0.0 {
        high
    } else {
        finite_max_floored(1.0, &samples)
    };
    let low = if low.is_finite() && low < top {
        low
    } else {
        0.0
    };
    [low, top]
}

/// The canvas adapter for a shared plot: one axis, one slot grid, one set of
/// runs. The area fill and the stroke share both, so the wash always sits
/// exactly under the curve it belongs to.
impl TracePaint for Traces<'_> {
    fn draw_range_padded(
        self,
        axis: [f32; 2],
        width: f32,
        height: f32,
        capacity: usize,
        hover: Option<usize>,
        top_pad: f32,
    ) -> Painter {
        let count = self.span();
        if count == 0 || !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0
        {
            return Painter::new();
        }
        let axis = PlotAxis::new(resolve_axis(axis, self), height, top_pad);
        let mut drawing = Painter::new()
            .stroke_style_from_view(SvgPaint::CurrentColor)
            .fill_style_from_view(SvgPaint::CurrentColor);
        let dotted = [px(2.0), px(3.0)];
        let dashed = [px(6.0), px(4.0)];
        // Dash is canvas state, not path state: explicitly return to solid.
        for style in [
            SeriesStyle {
                samples: self.aggregate,
                capacity: capacity.max(count),
                width,
                height,
                stroke_width: 1.0,
                dash: dotted.as_slice(),
            },
            SeriesStyle {
                samples: self.secondary,
                capacity: capacity.max(count),
                width,
                height,
                stroke_width: 1.5,
                dash: dashed.as_slice(),
            },
            SeriesStyle {
                samples: self.primary,
                capacity: capacity.max(count),
                width,
                height,
                stroke_width: if height <= 56.0 { 1.55 } else { 1.85 },
                dash: &[],
            },
        ] {
            drawing = draw_series(drawing, style, &axis);
        }
        draw_hover(
            drawing,
            self,
            HoverSpec {
                count,
                capacity,
                width,
                height,
                hover,
            },
            &axis,
        )
    }
}

/// Decorative backdrop painted in a sibling canvas layer beneath the trace
/// layer so semantic `Traces::draw` invariants (exact path op counts for gaps
/// and hover states) stay untouched and static grids do not mix with trace
/// assertions. The host must lay that canvas out at the **same bounds** as the
/// trace canvas and hand it the **same axis**, or the wash will drift off the
/// curve. Uses a native GPU vertical [`CanvasGradient`] anchored to each
/// finite run's own top for the area fill.
pub(super) fn draw_backdrop(
    traces: Traces<'_>,
    axis: [f32; 2],
    width: f32,
    height: f32,
    capacity: usize,
    tint: Hsla,
    top_pad: f32,
) -> Painter {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Painter::new();
    }
    let mut drawing = Painter::new()
        .stroke_style_from_view(SvgPaint::CurrentColor)
        .fill_style_from_view(SvgPaint::CurrentColor);
    drawing = draw_grid(drawing, width, height);
    let count = traces.span();
    if count == 0 {
        return drawing;
    }
    let axis = PlotAxis::new(resolve_axis(axis, traces), height, top_pad);
    drawing = fill_primary_area(
        drawing,
        traces.primary,
        capacity.max(count),
        width,
        height,
        tint,
        &axis,
    );
    draw_latest_dot(
        drawing,
        traces.primary,
        capacity.max(count),
        width,
        height,
        &axis,
    )
}

struct SeriesStyle<'a> {
    samples: &'a [f32],
    capacity: usize,
    width: f32,
    height: f32,
    stroke_width: f32,
    dash: &'a [Points],
}

fn plot_point(
    drawing: Painter,
    x: f32,
    py: f32,
    width: f32,
    height: f32,
    diameter: f32,
) -> Painter {
    let side = diameter.min(width).min(height);
    drawing.fill_rect(
        (x - side / 2.0).clamp(0.0, width - side),
        (py - side / 2.0).clamp(0.0, height - side),
        side,
        side,
    )
}

fn draw_grid(mut drawing: Painter, width: f32, height: f32) -> Painter {
    // The step count follows the frame: one rule per `CHART_GRID_SPACING`
    // across and per `CHART_GRID_ROW_SPACING` down, so a tall plot carries
    // more rules and a narrow one fewer, and the grid never turns into a
    // solid hatch nor a lone pair of lines.
    let h_steps = ((height / CHART_GRID_ROW_SPACING).round() as usize).clamp(2, 6);
    let v_steps = ((width / CHART_GRID_SPACING).round() as usize).clamp(2, 10);
    drawing = drawing
        .global_alpha(CHART_GRID_ALPHA)
        .line_width(1.0)
        .begin_path();
    for step in 1..h_steps {
        let gy = height * (step as f32 / h_steps as f32);
        drawing = drawing.move_to(0.0, gy).line_to(width, gy);
    }
    for step in 1..v_steps {
        let gx = width * (step as f32 / v_steps as f32);
        drawing = drawing.move_to(gx, 0.0).line_to(gx, height);
    }
    drawing.stroke().global_alpha(1.0)
}

fn finite_runs(samples: &[f32], slots: &ChartSlots, axis: &PlotAxis) -> Vec<Vec<(f32, f32)>> {
    let mut runs: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut current: Vec<(f32, f32)> = Vec::new();
    for (index, &sample) in samples.iter().enumerate() {
        if sample.is_finite() {
            current.push((slots.x(index), axis.y(sample)));
        } else if !current.is_empty() {
            runs.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        runs.push(current);
    }
    runs
}

/// The translucent wash under the primary curve.
///
/// The gradient runs from the curve's own height down to the baseline, so the
/// strongest color sits where the curve is and fades out below it: the area
/// reads as the shape of the curve instead of a slab of color that vanishes
/// whenever the trace sits low in the frame. Anchoring the wash to the
/// canvas' top instead would put the curve near the gradient's faded tail —
/// which is why the wash used to be invisible. Each finite run is filled on
/// its own, so a provider gap stays a gap and never becomes a filled bridge.
fn fill_primary_area(
    mut drawing: Painter,
    samples: &[f32],
    capacity: usize,
    width: f32,
    height: f32,
    tint: Hsla,
    axis: &PlotAxis,
) -> Painter {
    if samples.is_empty() {
        return drawing;
    }
    let slots = ChartSlots::new(samples.len(), capacity, width);
    for run in finite_runs(samples, &slots, axis) {
        let top = run.iter().map(|&(_, py)| py).fold(height, f32::min);
        let gradient = CanvasGradient::linear(point(px(0.0), px(top)), point(px(0.0), px(height)))
            .add_color_stop(Percentage(0.0), tint.opacity(CHART_AREA_TOP_ALPHA))
            .add_color_stop(Percentage(1.0), tint.opacity(0.0));
        let first_x = run[0].0;
        let last_x = run[run.len() - 1].0;
        drawing = drawing.fill_style(gradient).global_alpha(1.0).begin_path();
        drawing = append_smooth_run(drawing, &run);
        drawing = drawing
            .line_to(last_x, height)
            .line_to(first_x, height)
            .close_path()
            .fill();
    }
    drawing.fill_style_from_view(SvgPaint::CurrentColor)
}

fn draw_series(mut drawing: Painter, style: SeriesStyle<'_>, axis: &PlotAxis) -> Painter {
    if style.samples.is_empty() {
        return drawing;
    }
    let slots = ChartSlots::new(style.samples.len(), style.capacity, style.width);
    drawing = drawing
        .begin_path()
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round)
        .line_width(style.stroke_width)
        .line_dash(style.dash);
    for run in finite_runs(style.samples, &slots, axis) {
        if run.len() == 1 {
            let (x, py) = run[0];
            drawing = plot_point(drawing, x, py, style.width, style.height, 3.0);
        } else {
            drawing = append_smooth_run(drawing, &run);
        }
    }
    drawing.stroke()
}

fn draw_latest_dot(
    drawing: Painter,
    samples: &[f32],
    capacity: usize,
    width: f32,
    height: f32,
    axis: &PlotAxis,
) -> Painter {
    let Some((index, &sample)) = samples
        .iter()
        .enumerate()
        .rev()
        .find(|(_, v)| v.is_finite())
    else {
        return drawing;
    };
    let slots = ChartSlots::new(samples.len(), capacity, width);
    plot_point(drawing, slots.x(index), axis.y(sample), width, height, 4.5)
}

struct HoverSpec {
    count: usize,
    capacity: usize,
    width: f32,
    height: f32,
    hover: Option<usize>,
}

fn draw_hover(
    mut drawing: Painter,
    traces: Traces<'_>,
    spec: HoverSpec,
    axis: &PlotAxis,
) -> Painter {
    let Some(offset) = spec.hover.filter(|offset| *offset < spec.count) else {
        return drawing;
    };
    let values = traces.at(offset);
    if values.iter().all(Option::is_none) {
        return drawing;
    }
    let x = ChartSlots::new(spec.count, spec.capacity, spec.width).x(spec.count - 1 - offset);
    let rule = 1.0_f32.min(spec.width);
    drawing = drawing
        .global_alpha(0.5)
        .fill_rect(
            (x - rule / 2.0).clamp(0.0, spec.width - rule),
            0.0,
            rule,
            spec.height,
        )
        .global_alpha(1.0);
    for value in values.into_iter().flatten() {
        drawing = plot_point(drawing, x, axis.y(value), spec.width, spec.height, 5.0);
    }
    drawing
}
