//! A drawn inline sparkline over the shared NSH canvas.
//!
//! A Unicode block ramp reads as a bar chart, not a trend line. This paints
//! the same shape as the full charts: one monotone curve over the samples,
//! axis-free, with the newest sample marked. The samples are the owner's
//! values; a gap stays a gap instead of becoming a zero.

use nsh_core::SvgPaint;
use nsh_core::canvas::{CanvasGradient, LineCap, LineJoin};
use nsh_core::color::Hsla;
use nsh_core::geometry::{Percentage, point, px};
use nsh_core::prelude::*;

/// The height of a drawn inline sparkline.
pub const SPARKLINE_HEIGHT: f32 = 18.0;

/// The number of samples a drawn inline sparkline shows at most.
pub const SPARKLINE_SAMPLES: usize = 12;

/// The samples of one inline sparkline, oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SparklineSamples {
    /// The observed values; a non-finite entry is a gap.
    pub values: Vec<f32>,
}

impl SparklineSamples {
    /// Keep only the most recent [`SPARKLINE_SAMPLES`] observed values.
    #[must_use]
    pub fn bounded(values: &[f32]) -> Self {
        let start = values.len().saturating_sub(SPARKLINE_SAMPLES);
        Self {
            values: values[start..].to_vec(),
        }
    }

    /// Whether the window holds at least one observed value.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.values.iter().any(|value| value.is_finite())
    }
}

/// Paint the sparkline of `samples` into a `width` by `height` box.
///
/// The scale is the window's own peak, so a sparkline shows the shape of the
/// recent trend rather than its absolute level; the newest sample carries a
/// dot so the reader connects the line to the number beside it. The tint is
/// the caller's: the painter reads no global state.
#[must_use]
pub fn sparkline_painter(
    samples: &SparklineSamples,
    width: f32,
    height: f32,
    tint: Hsla,
) -> Painter {
    let mut painter = Painter::new()
        .stroke_style_from_view(SvgPaint::CurrentColor)
        .fill_style_from_view(SvgPaint::CurrentColor);
    if samples.is_empty() || !width.is_finite() || !height.is_finite() {
        return painter;
    }
    if width <= 0.0 || height <= 0.0 {
        return painter;
    }
    let values = &samples.values;
    let count = values.len();
    if count == 0 {
        return painter;
    }
    let peak = values
        .iter()
        .filter(|value| value.is_finite())
        .fold(0.0_f32, |acc, value| acc.max(*value));
    let denominator = (count - 1).max(1) as f32;
    let x_at = |index: usize| width * (index as f32 / denominator);
    let y_at = |value: f32| {
        if peak <= 0.0 {
            height - 1.0
        } else {
            height - 1.0 - (value / peak).clamp(0.0, 1.0) * (height - 2.0)
        }
    };

    // Area under the curve, then the curve itself, then the newest dot.
    let finite: Vec<(usize, f32)> = values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| value.is_finite().then_some((index, *value)))
        .collect();
    if finite.is_empty() {
        return painter;
    }
    let first = finite[0];
    let Some(&last) = finite.last() else {
        return painter;
    };
    let gradient = CanvasGradient::linear(point(px(0.0), px(0.0)), point(px(0.0), px(height)))
        .add_color_stop(Percentage(0.0), tint.opacity(0.22))
        .add_color_stop(Percentage(1.0), tint.opacity(0.01));
    painter = painter
        .fill_style(gradient)
        .begin_path()
        .move_to(x_at(first.0), y_at(first.1));
    for (index, value) in finite.iter().skip(1) {
        painter = painter.line_to(x_at(*index), y_at(*value));
    }
    painter = painter
        .line_to(x_at(last.0), height)
        .line_to(x_at(first.0), height)
        .close_path()
        .fill();

    painter = painter
        .fill_style_from_view(SvgPaint::CurrentColor)
        .begin_path()
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round)
        .line_width(1.5)
        .move_to(x_at(first.0), y_at(first.1));
    for (index, value) in finite.iter().skip(1) {
        painter = painter.line_to(x_at(*index), y_at(*value));
    }
    painter = painter.stroke();

    let dot = 2.0_f32.min(height / 2.0);
    painter
        .begin_path()
        .arc(
            x_at(last.0),
            y_at(last.1),
            dot,
            0.0_f32,
            std::f32::consts::TAU,
        )
        .fill()
}

#[cfg(test)]
#[path = "../../tests/headless/sparkline_tests.rs"]
mod tests;
