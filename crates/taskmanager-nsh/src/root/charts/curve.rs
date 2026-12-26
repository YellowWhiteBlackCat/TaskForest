//! Monotone cubic interpolation shared by full charts and micro sparklines.
//!
//! The tangent rule (Fritsch-Carlson with a three-times slope limit) keeps a
//! curve through the samples without overshooting a local extremum, so a
//! smoothed trace never invents a value the samples did not reach. Gaps stay
//! the caller's concern: each finite run is appended separately.

use nsh_core::geometry::{point, px};
use nsh_core::prelude::*;

fn monotone_tangent(secant_before: Option<f32>, secant_after: Option<f32>) -> f32 {
    match (secant_before, secant_after) {
        (Some(before), Some(after)) if before * after > 0.0 => {
            let average = (before + after) * 0.5;
            let limit = 3.0 * before.abs().min(after.abs());
            average.clamp(-limit, limit)
        }
        (Some(secant), None) | (None, Some(secant)) => secant,
        _ => 0.0,
    }
}

/// Append `points` to `drawing` as a move followed by one cubic segment per
/// span. Points belong to one gap-free run with non-decreasing x; a repeated
/// x draws a vertical span with finite controls instead of dividing by zero.
pub(crate) fn append_smooth_run(drawing: Painter, points: &[(f32, f32)]) -> Painter {
    let Some(&first) = points.first() else {
        return drawing;
    };
    let mut drawing = drawing.move_to(first.0, first.1);
    let secants: Vec<f32> = points
        .windows(2)
        .map(|pair| {
            let dx = pair[1].0 - pair[0].0;
            if dx.abs() <= f32::EPSILON {
                0.0
            } else {
                (pair[1].1 - pair[0].1) / dx
            }
        })
        .collect();
    for (index, pair) in points.windows(2).enumerate() {
        let (x0, y0) = pair[0];
        let (x1, y1) = pair[1];
        let dx = x1 - x0;
        let before = index.checked_sub(1).and_then(|i| secants.get(i).copied());
        let after = secants.get(index).copied();
        let next_after = secants.get(index + 1).copied();
        let m0 = monotone_tangent(before, after);
        let m1 = monotone_tangent(after, next_after);
        let control1 = (x0 + dx / 3.0, y0 + m0 * dx / 3.0);
        let control2 = (x1 - dx / 3.0, y1 - m1 * dx / 3.0);
        drawing = drawing.bezier_curve_to(
            point(px(control1.0), px(control1.1)),
            point(px(control2.0), px(control2.1)),
            point(px(x1), px(y1)),
        );
    }
    drawing
}

#[cfg(test)]
#[path = "../../../tests/headless/curve_tests.rs"]
mod tests;
