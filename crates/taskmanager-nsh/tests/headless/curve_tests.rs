use nsh_core::canvas::{CanvasOp, Num, PathOp};
use nsh_core::prelude::*;

use super::append_smooth_run;

fn coordinates(coords: &[Num]) -> Vec<f32> {
    coords
        .iter()
        .map(|num| match num {
            Num::Const(value) => *value,
            _ => f32::NAN,
        })
        .collect()
}

fn cubics(points: &[(f32, f32)]) -> Vec<Vec<f32>> {
    append_smooth_run(Painter::new(), points)
        .finish()
        .ops
        .into_iter()
        .filter_map(|op| match op {
            CanvasOp::Path(PathOp::CubicTo(coords)) => Some(coordinates(&coords)),
            _ => None,
        })
        .collect()
}

#[test]
fn monotone_segments_never_overshoot_local_extrema() {
    let points = [(0.0, 0.0), (10.0, 10.0), (20.0, 0.0), (30.0, 10.0)];
    let segments = cubics(&points);
    assert_eq!(segments.len(), points.len() - 1);
    for (index, cubic) in segments.iter().enumerate() {
        let low = points[index].1.min(points[index + 1].1);
        let high = points[index].1.max(points[index + 1].1);
        for y in [cubic[1], cubic[3], cubic[5]] {
            assert!(
                y >= low - 1e-4 && y <= high + 1e-4,
                "segment {index} control {y} escapes [{low}, {high}]"
            );
        }
    }
}

#[test]
fn each_span_starts_and_ends_on_its_samples() {
    let points = [(2.0, 5.0), (7.0, 1.0), (9.0, 4.0)];
    let ops = append_smooth_run(Painter::new(), &points).finish().ops;
    let moves: Vec<Vec<f32>> = ops
        .iter()
        .filter_map(|op| match op {
            CanvasOp::Path(PathOp::MoveTo(x, y)) => Some(coordinates(&[*x, *y])),
            _ => None,
        })
        .collect();
    assert_eq!(moves, vec![vec![2.0, 5.0]]);
    let segments = cubics(&points);
    for (index, cubic) in segments.iter().enumerate() {
        assert_eq!(&cubic[4..6], &[points[index + 1].0, points[index + 1].1]);
    }
}

#[test]
fn a_vertical_span_stays_finite() {
    let segments = cubics(&[(0.0, 0.0), (0.0, 10.0)]);
    assert_eq!(segments.len(), 1);
    assert!(segments[0].iter().all(|value| value.is_finite()));
    assert_eq!(&segments[0][4..6], &[0.0, 10.0]);
}

#[test]
fn a_single_point_draws_only_its_move() {
    let ops = append_smooth_run(Painter::new(), &[(3.0, 4.0)])
        .finish()
        .ops;
    assert_eq!(ops.len(), 1);
    assert!(matches!(
        ops[0],
        CanvasOp::Path(PathOp::MoveTo(Num::Const(3.0), Num::Const(4.0)))
    ));
}

#[test]
fn an_empty_run_adds_no_ops() {
    assert!(
        append_smooth_run(Painter::new(), &[])
            .finish()
            .ops
            .is_empty()
    );
}
