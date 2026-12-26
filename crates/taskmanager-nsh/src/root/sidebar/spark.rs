//! The device rail's miniature waveform: a faint grid with one thin line,
//! drawn on the same canvas painter stack as the main charts. The release
//! sidebar reads as a compact grid and hairline trace, not a solid color
//! block; every color comes from the active theme through `CurrentColor`.

use super::super::charts::curve::append_smooth_run;
use nsh_core::SvgPaint;
use nsh_core::canvas::{LineCap, LineJoin};
use nsh_core::prelude::*;
use taskmanager_theme::tokens::CHART_GRID_ALPHA;
use zhuge_ui_core::value::interval_fraction;

/// The miniature wave's stroke width, in points: a thin hairline that reads
/// over the grid without turning a high-utilization device into a color block.
const WAVE_WIDTH: f32 = 1.25;

pub(super) fn mini_spark_paint(
    samples: &[f32],
    width: f32,
    height: f32,
    is_percent: bool,
) -> Painter {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Painter::new();
    }
    let mut drawing = Painter::new()
        .stroke_style_from_view(SvgPaint::CurrentColor)
        .fill_style_from_view(SvgPaint::CurrentColor);
    // Faint miniature grid at the shared chart-grid alpha. This is the
    // thumbnail's only filled-in plane; no tinted area wash is painted.
    drawing = drawing
        .global_alpha(CHART_GRID_ALPHA)
        .line_width(1.0)
        .begin_path();
    for step in 1..3 {
        let gy = height * (step as f32 / 3.0);
        drawing = drawing.move_to(0.0, gy).line_to(width, gy);
    }
    for step in 1..4 {
        let gx = width * (step as f32 / 4.0);
        drawing = drawing.move_to(gx, 0.0).line_to(gx, height);
    }
    drawing = drawing.stroke().global_alpha(1.0);
    // Keep the most recent finite samples so sparse 60m rings still draw a
    // crisp, readable waveform across the full miniature card width.
    let mut recent: Vec<f32> = samples
        .iter()
        .rev()
        .copied()
        .filter(|v| v.is_finite())
        .take(24)
        .collect();
    recent.reverse();
    if recent.is_empty() {
        return drawing;
    }
    let max = if is_percent {
        recent.iter().copied().fold(100.0_f32, f32::max).max(1.0)
    } else {
        recent.iter().copied().fold(0.0_f32, f32::max).max(1.0) * 1.15
    };
    let min = if is_percent {
        let lo = recent.iter().copied().fold(f32::INFINITY, f32::min);
        let hi = recent.iter().copied().fold(0.0_f32, f32::max);
        // Subtle zoom when live readings oscillate gently (keeps the waveform
        // readable instead of a flat hairline), while still respecting 0..100.
        if (hi - lo) >= 12.0 {
            (lo - 10.0).max(0.0)
        } else {
            0.0
        }
    } else {
        0.0
    };
    let n = recent.len();
    let x_at = |i: usize| {
        if n <= 1 {
            width
        } else {
            width * (i as f32 / (n - 1) as f32)
        }
    };
    let pad_y = 2.0_f32;
    let plot_h = (height - pad_y * 2.0).max(1.0);
    let y_at = |v: f32| pad_y + plot_h * (1.0 - interval_fraction(v, min, max, 0.0));
    drawing = drawing
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round)
        .line_width(WAVE_WIDTH)
        .begin_path();
    if n == 1 {
        let y = y_at(recent[0]);
        return drawing.move_to(0.0, y).line_to(width, y).stroke();
    }
    let points: Vec<(f32, f32)> = recent
        .iter()
        .enumerate()
        .map(|(i, &v)| (x_at(i), y_at(v)))
        .collect();
    drawing = append_smooth_run(drawing, &points);
    drawing.stroke()
}

#[cfg(test)]
#[path = "../../../tests/headless/sidebar_spark_tests.rs"]
mod tests;
