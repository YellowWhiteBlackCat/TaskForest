// test-intent: behavior
//! The device-rail thumbnail reads as a faint grid under one thin waveform,
//! not as a solid color block. Row geometry stays unchanged.

use super::super::rail;
use super::mini_spark_paint;
use nsh_core::canvas::{CanvasOp, Num, Paint, PathOp};
use taskmanager_theme::tokens::CHART_GRID_ALPHA;

fn ops(samples: &[f32], is_percent: bool) -> Vec<CanvasOp> {
    mini_spark_paint(samples, 46.0, 28.0, is_percent)
        .finish()
        .ops
}

/// The grid is faint and the wave is a thin hairline: no filled area wash or
/// solid rect can turn a busy disk or network device into a color block.
#[test]
fn the_thumbnail_paints_a_faint_grid_and_a_thin_wave_without_a_fill() {
    let samples = [12.0, 48.0, 30.0, 82.0, 64.0, 95.0];
    let drawing = ops(&samples, true);
    assert!(
        drawing.iter().any(|op| matches!(
            op,
            CanvasOp::GlobalAlpha(Num::Const(alpha)) if (*alpha - CHART_GRID_ALPHA).abs() < 0.001
        )),
        "the grid uses the owner's faint chart-grid alpha"
    );
    assert!(
        drawing.iter().any(|op| matches!(
            op,
            CanvasOp::LineWidth(Num::Const(width)) if *width <= 1.25
        )),
        "the wave is a thin hairline rather than a 2pt ribbon"
    );
    assert_eq!(
        drawing
            .iter()
            .filter(|op| matches!(op, CanvasOp::Stroke(None)))
            .count(),
        2,
        "the grid and the wave are each stroked once"
    );
    assert!(
        drawing
            .iter()
            .any(|op| matches!(op, CanvasOp::Path(PathOp::LineTo(..)))),
        "grid rules are drawn"
    );
    assert!(
        !drawing.iter().any(|op| matches!(
            op,
            CanvasOp::Fill(..) | CanvasOp::FillRect(..) | CanvasOp::FillStyle(Paint::Gradient(_))
        )),
        "the thumbnail paints no solid or gradient fill"
    );
    assert!(
        drawing
            .iter()
            .any(|op| matches!(op, CanvasOp::GlobalAlpha(Num::Const(1.0)))),
        "the wave is stroked at full alpha above the faint grid"
    );
}

/// The wave keeps real vertical variation inside the 28pt thumbnail box.
#[test]
fn the_thin_wave_keeps_its_shape() {
    let drawing = ops(&[5.0, 75.0, 20.0, 90.0], true);
    // Ignore the faint grid: measure only the wave path drawn after it.
    let after_grid = &drawing[drawing
        .iter()
        .position(|op| matches!(op, CanvasOp::Stroke(None)))
        .expect("the grid is stroked")
        + 1..];
    let rows: Vec<f32> = after_grid
        .iter()
        .filter_map(|op| match op {
            CanvasOp::Path(PathOp::MoveTo(_, Num::Const(y))) => Some(*y),
            CanvasOp::Path(PathOp::CubicTo(coords)) => match coords[5] {
                Num::Const(y) => Some(y),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let top = rows.iter().copied().fold(f32::INFINITY, f32::min);
    let bottom = rows.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(
        bottom - top > rail::THUMB_HEIGHT * 0.4,
        "the wave flattened"
    );
    assert!(top >= 0.0 && bottom <= rail::THUMB_HEIGHT);
}

/// A single observation draws one hairline across the grid; an empty window
/// draws only the grid; a degenerate box draws nothing.
#[test]
fn degenerate_thumbnails_stay_honest() {
    let single = ops(&[42.0], true);
    assert_eq!(
        single
            .iter()
            .filter(|op| matches!(op, CanvasOp::Stroke(None)))
            .count(),
        2,
        "the single sample still draws a hairline"
    );
    assert!(
        !single.iter().any(|op| matches!(op, CanvasOp::FillRect(..))),
        "no solid block for a single sample"
    );
    let empty = ops(&[], true);
    assert_eq!(
        empty
            .iter()
            .filter(|op| matches!(op, CanvasOp::Stroke(None)))
            .count(),
        1,
        "missing samples leave the faint grid without a fabricated wave"
    );
    for (width, height) in [(0.0, 28.0), (46.0, -1.0), (f32::NAN, 28.0)] {
        assert!(
            mini_spark_paint(&[10.0, 20.0], width, height, true)
                .finish()
                .ops
                .is_empty()
        );
    }
}

/// The thumbnail change spends no extra row height: the rail's row budget and
/// the thumbnail's proportion are unchanged.
#[test]
fn the_thumbnail_does_not_grow_the_row() {
    assert_eq!(rail::row_height(), 52.0);
    assert!(rail::THUMB_HEIGHT <= rail::row_height());
    let ratio = rail::THUMB_WIDTH / rail::THUMB_HEIGHT;
    assert!((1.2..=2.0).contains(&ratio), "ratio {ratio} changed");
}
