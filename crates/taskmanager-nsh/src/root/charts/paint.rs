//! Performance chart painters: gap-aware polyline strokes, dual-lane
//! headlines (solid primary / dashed secondary / dotted aggregate),
//! and the shared hover marker readout.

use nsh_core::SvgPaint;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use zhuge_ui_core::value::interval_fraction;

/// Performance canvas size in points (fixed chart viewport).
pub(super) const CHART_W: f32 = 560.0;
pub(super) const CHART_H: f32 = 120.0;

/// Mini-chart viewport for per-core / GPU-engine cells.
pub(super) const MINI_CHART_W: f32 = 260.0;
pub(super) const MINI_CHART_H: f32 = 48.0;

fn series_top(samples: &[f32], peak: f32) -> f32 {
    if peak > 0.0 {
        peak
    } else {
        samples.iter().copied().fold(0.0_f32, f32::max)
    }
}

/// Append one gap-aware polyline path to `drawing` (NaN samples lift
/// the pen, never a fabricated segment).
fn append_series_path(
    drawing: Painter,
    samples: &[f32],
    peak: f32,
    width: f32,
    height: f32,
) -> Painter {
    let top = series_top(samples, peak);
    let mut drawing = drawing.begin_path();
    if samples.len() >= 2 {
        let step = width / (samples.len() - 1) as f32;
        let mut pen_down = false;
        for (index, sample) in samples.iter().enumerate() {
            if !sample.is_finite() {
                pen_down = false;
                continue;
            }
            let x = index as f32 * step;
            let level = interval_fraction(*sample, 0.0, top, 0.0);
            let y = height * (1.0 - level);
            drawing = if pen_down {
                drawing.line_to(x, y)
            } else {
                pen_down = true;
                drawing.move_to(x, y)
            };
        }
    }
    drawing
}

/// Stroke one timeline series as a polyline across the chart
/// viewport. The stroke paint follows the canvas view's text color
/// (the bound chart token), so appearance switches need no redraw.
pub(super) fn draw_series(samples: &[f32], peak: f32, width: f32, height: f32) -> Painter {
    append_series_path(Painter::new(), samples, peak, width, height)
        .stroke_style_from_view(SvgPaint::CurrentColor)
        .line_width(2.0)
        .stroke()
}

/// Map a pointer x position inside a chart viewport to the nearest
/// sample index. Out-of-range positions clamp to the ends; fewer than
/// two samples have nothing to hover.
pub(super) fn hover_index(x: f32, width: f32, len: usize) -> Option<usize> {
    if len < 2 || width <= 0.0 || !x.is_finite() {
        return None;
    }
    let fraction = interval_fraction(x, 0.0, width, 0.0);
    Some(((fraction * (len - 1) as f32).round() as usize).min(len - 1))
}

fn paint_hover_marker(
    drawing: Painter,
    samples: &[f32],
    peak: f32,
    width: f32,
    height: f32,
    hover: Option<usize>,
    readout: Option<&str>,
) -> Painter {
    let Some(index) = hover.filter(|index| *index < samples.len() && samples.len() >= 2) else {
        return drawing;
    };
    let top = series_top(samples, peak);
    let step = width / (samples.len() - 1) as f32;
    let x = index as f32 * step;
    let y = height * (1.0 - interval_fraction(samples[index], 0.0, top, 0.0));
    let mut drawing = drawing.fill_style_from_view(SvgPaint::CurrentColor);
    drawing = drawing.fill_rect(x - 0.5, 0.0, 1.0, height);
    drawing = drawing.fill_rect(x - 2.5, y - 2.5, 5.0, 5.0);
    if let Some(text) = readout {
        let text_x = (x + 6.0).min((width - 90.0).max(0.0));
        drawing = drawing.fill_text(text, text_x, 14.0);
    }
    drawing
}

/// Draw a series plus, when a hover sample is active, a vertical
/// marker line and point at that sample (GPUI graph crosshair parity
/// in NSH painter form).
pub(super) fn draw_series_with_hover(
    samples: &[f32],
    peak: f32,
    width: f32,
    height: f32,
    hover: Option<usize>,
    readout: Option<&str>,
) -> Painter {
    let drawing = draw_series(samples, peak, width, height);
    paint_hover_marker(drawing, samples, peak, width, height, hover, readout)
}

/// Draw GPUI's dual-headline lanes over one shared peak: aggregate
/// dotted-thin underneath, secondary dashed, primary solid on top,
/// then the shared hover marker/readout.
pub(super) struct DualLanes<'a> {
    pub(super) primary: &'a [f32],
    pub(super) secondary: &'a [f32],
    pub(super) aggregate: &'a [f32],
}

pub(super) fn draw_dual_series_with_hover(
    lanes: DualLanes<'_>,
    peak: f32,
    width: f32,
    height: f32,
    hover: Option<usize>,
    readout: Option<&str>,
) -> Painter {
    let DualLanes {
        primary,
        secondary,
        aggregate,
    } = lanes;
    let mut drawing = Painter::new();
    drawing = append_series_path(drawing, aggregate, peak, width, height)
        .stroke_style_from_view(SvgPaint::CurrentColor)
        .line_width(1.0)
        .line_dash(&[px(2.0), px(3.0)])
        .stroke();
    drawing = append_series_path(drawing, secondary, peak, width, height)
        .stroke_style_from_view(SvgPaint::CurrentColor)
        .line_width(1.5)
        .line_dash(&[px(6.0), px(4.0)])
        .stroke();
    drawing = append_series_path(drawing, primary, peak, width, height)
        .stroke_style_from_view(SvgPaint::CurrentColor)
        .line_width(2.5)
        .stroke();
    // Marker tracks the primary lane when it has a point at the hover
    // index; a gap there falls back to the secondary lane's height.
    let marker_samples = match hover {
        Some(index) if primary.get(index).is_some_and(|value| value.is_finite()) => primary,
        _ => secondary,
    };
    paint_hover_marker(drawing, marker_samples, peak, width, height, hover, readout)
}
