use nsh_core::canvas::{CanvasOp, PathOp};
use nsh_core::color::rgb;

use super::{SPARKLINE_SAMPLES, SparklineSamples, sparkline_painter};

const TINT: nsh_core::color::Hsla = rgb(0x30_d0_90).to_hsla();

fn path_ops(samples: &[f32], width: f32, height: f32) -> Vec<CanvasOp> {
    let window = SparklineSamples::bounded(samples);
    sparkline_painter(&window, width, height, TINT)
        .finish()
        .ops
        .into_iter()
        .filter(|op| matches!(op, CanvasOp::Path(_)))
        .collect()
}

#[test]
fn a_window_is_bounded_to_the_recent_samples() {
    let samples: Vec<f32> = (0..40).map(|index| index as f32).collect();
    let window = SparklineSamples::bounded(&samples);
    assert_eq!(window.values.len(), SPARKLINE_SAMPLES);
    assert_eq!(window.values.first().copied(), Some(28.0));
    assert_eq!(window.values.last().copied(), Some(39.0));
}

#[test]
fn an_observed_window_draws_a_curve_and_its_area() {
    let ops = path_ops(&[1.0, 4.0, 9.0, 6.0], 80.0, 18.0);
    assert!(
        ops.iter()
            .any(|op| matches!(op, CanvasOp::Path(PathOp::MoveTo(..)))),
        "the curve starts at a move: {ops:?}"
    );
    assert!(
        ops.iter()
            .any(|op| matches!(op, CanvasOp::Path(PathOp::LineTo(..)))),
        "the curve has line segments: {ops:?}"
    );
    assert!(
        ops.iter()
            .any(|op| matches!(op, CanvasOp::Path(PathOp::Close))),
        "the area under the curve closes: {ops:?}"
    );
}

#[test]
fn an_empty_window_draws_nothing() {
    assert!(path_ops(&[], 80.0, 18.0).is_empty());
    assert!(
        path_ops(&[f32::NAN, f32::NAN], 80.0, 18.0).is_empty(),
        "a window without an observation draws nothing"
    );
}

#[test]
fn a_degenerate_box_draws_nothing() {
    assert!(path_ops(&[1.0, 2.0], 0.0, 18.0).is_empty());
    assert!(path_ops(&[1.0, 2.0], 80.0, 0.0).is_empty());
    assert!(path_ops(&[1.0, 2.0], f32::NAN, 18.0).is_empty());
}

#[test]
fn a_flat_window_stays_on_the_baseline() {
    let ops = path_ops(&[2.0, 2.0, 2.0], 60.0, 18.0);
    // The area fill is drawn first and closes on the baseline, so the curve
    // is the path that starts at the last move.
    let curve_start = ops
        .iter()
        .rposition(|op| matches!(op, CanvasOp::Path(PathOp::MoveTo(..))))
        .expect("the window draws a curve");
    let ys: Vec<f32> = ops[curve_start..]
        .iter()
        .filter_map(|op| match op {
            CanvasOp::Path(PathOp::MoveTo(_, y)) | CanvasOp::Path(PathOp::LineTo(_, y)) => {
                match y {
                    nsh_core::canvas::Num::Const(value) => Some(*value),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect();
    assert_eq!(ys.len(), 3, "the curve has one point per sample: {ys:?}");
    assert!(
        ys.windows(2).all(|pair| (pair[0] - pair[1]).abs() < 0.001),
        "a flat window has no vertical travel: {ys:?}"
    );
}
