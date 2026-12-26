use nsh_core::canvas::{CanvasOp, Num, PathOp};
use taskmanager_nsh_surface::bridge::chart_cards::Traces;
use taskmanager_nsh_surface::bridge::{ChartKind, Session};
use taskmanager_shell::presentation::ChartSlots;

use super::super::paint::{PlotAxis, TracePaint};
use super::{ChartId, PerformanceCharts, document};

struct Lane {
    dash: String,
    points: Vec<(char, f32, f32)>,
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    tag[start..].split_once('"').map(|(value, _)| value)
}

fn commands(d: &str) -> Vec<(char, f32, f32)> {
    let mut out = Vec::new();
    let mut op = 'M';
    let mut digits = String::new();
    let mut coords: Vec<f32> = Vec::new();
    for ch in d.chars().chain(std::iter::once('M')) {
        if matches!(ch, 'M' | 'L') {
            if !digits.is_empty() {
                if let Ok(value) = digits.parse() {
                    coords.push(value);
                }
                digits.clear();
            }
            if let (Some(x), Some(y)) = (coords.first(), coords.get(1)) {
                out.push((op, *x, *y));
            }
            coords.clear();
            op = ch;
        } else if ch.is_ascii_digit() || ch == '.' {
            digits.push(ch);
        } else if matches!(ch, '-' | '+') {
            if !digits.is_empty() {
                if let Ok(value) = digits.parse() {
                    coords.push(value);
                }
                digits.clear();
            }
            digits.push(ch);
        } else if !digits.is_empty() {
            if let Ok(value) = digits.parse() {
                coords.push(value);
            }
            digits.clear();
        }
    }
    out
}

/// Parse the exported SVG's geometry, not its source text: each `<path>` as
/// its `M`/`L` coordinates and each isolated `<circle>` as `(cx, cy)`.
fn geometry(svg: &str) -> (Vec<Lane>, Vec<(f32, f32)>) {
    let mut lanes = Vec::new();
    let mut circles = Vec::new();
    for part in svg.split('<').skip(1) {
        let tag = part.split('>').next().unwrap_or("");
        if tag.starts_with("path") {
            if let Some(d) = attr(tag, "d") {
                lanes.push(Lane {
                    dash: attr(tag, "stroke-dasharray").unwrap_or("").to_owned(),
                    points: commands(d),
                });
            }
        } else if tag.starts_with("circle") {
            let cx = attr(tag, "cx")
                .and_then(|value| value.parse().ok())
                .expect("circle cx");
            let cy = attr(tag, "cy")
                .and_then(|value| value.parse().ok())
                .expect("circle cy");
            circles.push((cx, cy));
        }
    }
    (lanes, circles)
}

fn assert_points(actual: &[(char, f32, f32)], expected: &[(f32, f32)]) {
    assert_eq!(actual.len(), expected.len(), "path point count");
    for ((op, x, y), (ex, ey)) in actual.iter().zip(expected) {
        assert!(matches!(op, 'M' | 'L'), "unexpected path op {op}");
        assert!((x - ex).abs() < 0.02, "x {x} != {ex}");
        assert!((y - ey).abs() < 0.02, "y {y} != {ey}");
    }
}

fn assert_pairs(actual: &[(f32, f32)], expected: &[(f32, f32)]) {
    assert_eq!(actual.len(), expected.len(), "circle count");
    for ((x, y), (ex, ey)) in actual.iter().zip(expected) {
        assert!((x - ex).abs() < 0.02, "x {x} != {ex}");
        assert!((y - ey).abs() < 0.02, "y {y} != {ey}");
    }
}

/// Screen curve endpoints for a trace lane: each `MoveTo` starts a run and
/// each `CubicTo` ends on a sample point.
fn painter_line(ops: &[CanvasOp]) -> Vec<(f32, f32)> {
    let mut points = Vec::new();
    for op in ops {
        match op {
            CanvasOp::Path(PathOp::MoveTo(Num::Const(x), Num::Const(y))) => {
                points.push((*x, *y));
            }
            CanvasOp::Path(PathOp::CubicTo(coords)) => {
                if let (Some(Num::Const(x)), Some(Num::Const(y))) = (coords.get(4), coords.get(5)) {
                    points.push((*x, *y));
                }
            }
            _ => {}
        }
    }
    points
}

fn translated(points: &[(f32, f32)], dx: f32, dy: f32) -> Vec<(f32, f32)> {
    points.iter().map(|(x, y)| (x + dx, y + dy)).collect()
}

/// Expected exported coordinates derived from the one screen mapping
/// (`PlotAxis` + `ChartSlots`): contiguous finite samples form path points,
/// isolated ones become dots.
type ExportPoint = (f32, f32);

fn expected_lane(
    samples: &[f32],
    capacity: usize,
    axis: &PlotAxis,
) -> (Vec<ExportPoint>, Vec<ExportPoint>) {
    let slots = ChartSlots::new(samples.len(), capacity.max(samples.len()), 900.0);
    let mut line = Vec::new();
    let mut dots = Vec::new();
    for (index, &sample) in samples.iter().enumerate() {
        if !sample.is_finite() {
            continue;
        }
        let before = index > 0 && samples[index - 1].is_finite();
        let after = samples.get(index + 1).is_some_and(|next| next.is_finite());
        let point = (30.0 + slots.x(index), axis.y(sample));
        if before || after {
            line.push(point);
        } else {
            dots.push(point);
        }
    }
    (line, dots)
}

fn detached_vm(series: Vec<f32>, capacity: usize) -> super::ViewModel {
    let mut session = Session::demo();
    session.open_chart(ChartKind::Cpu);
    let mut vm = session.view_model();
    vm.chart_capacity = capacity;
    vm.chart_dialog.as_mut().expect("CPU window").series = series;
    vm
}

fn dual_disk_vm(vm: &mut super::ViewModel) {
    let key = Session::demo()
        .view_model()
        .sidebar_devices
        .into_iter()
        .find(|row| row.key.starts_with("disk:"))
        .expect("demo disk")
        .key;
    let mut session = Session::demo();
    session.select_device(&key);
    let disk = session.view_model();
    vm.perf_detail = disk.perf_detail;
    vm.selected_device = disk.selected_device;
    vm.disk_read_series = vec![10.0, 20.0, f32::NAN, 40.0, 50.0];
    vm.disk_write_series = vec![5.0, f32::NAN, 15.0, 25.0, 30.0];
    vm.disk_aggregate_series = vec![15.0, 20.0, 15.0, 65.0, 80.0];
    vm.disk_lane_peak = 100.0;
    vm.chart_capacity = 10;
}

#[test]
fn svg_uses_bound_history_with_gaps_isolated_points_and_safe_title() {
    let mut session = Session::demo();
    session.open_chart(ChartKind::Cpu);
    let mut vm = session.view_model();
    vm.chart_capacity = 6;
    let dialog = vm.chart_dialog.as_mut().expect("CPU window");
    dialog.title = "A<&>\0".into();
    dialog.series = vec![0.0, 100.0, f32::NAN, 50.0, 0.0, f32::INFINITY];
    let render = |vm: &super::ViewModel| {
        document(
            PerformanceCharts::new(vm)
                .card(ChartId::Detached)
                .expect("card"),
            Default::default(),
            Default::default(),
            Default::default(),
        )
    };
    let frozen = render(&vm).expect("finite runs");
    assert!(frozen.svg.contains("<title>A&lt;&amp;&gt;</title>"));
    assert!(
        frozen
            .svg
            .contains("M30.00 276.00L210.00 48.00M570.00 162.00L750.00 276.00"),
        "{}",
        frozen.svg
    );
    vm.chart_dialog.as_mut().unwrap().series = vec![f32::NAN, 0.0];
    assert!(
        render(&vm)
            .unwrap()
            .svg
            .contains("<circle cx=\"930.00\" cy=\"276.00\"")
    );
    vm.chart_dialog.as_mut().unwrap().series = vec![f32::NAN];
    assert!(render(&vm).is_none());
    vm.chart_dialog.as_mut().unwrap().series = vec![1.0, 2.0];
    vm.chart_dialog.as_mut().unwrap().target_available = false;
    assert!(render(&vm).is_none());
}

/// The exported curve must sit on the screen curve: both read the same
/// `ChartCard::axis()` through `PlotAxis` and the same `ChartSlots` grid, with
/// the export frame translated by its title band and left margin.
#[test]
fn svg_coordinates_match_the_painted_curve_under_one_axis() {
    let vm = detached_vm(vec![10.0, 30.0, 20.0, 50.0, 40.0], 12);
    let card = PerformanceCharts::new(&vm)
        .card(ChartId::Detached)
        .expect("detached card");
    let painted = card
        .traces
        .draw_range(card.axis(), 900.0, 228.0, card.capacity, None)
        .finish()
        .ops;
    let screen = painter_line(&painted);
    assert!(screen.len() >= 2, "the screen drew a curve");

    let frozen = document(
        PerformanceCharts::new(&vm)
            .card(ChartId::Detached)
            .expect("detached card"),
        Default::default(),
        Default::default(),
        Default::default(),
    )
    .expect("export");
    let (lanes, circles) = geometry(&frozen.svg);
    assert_eq!(lanes.len(), 1);
    assert!(circles.is_empty());
    assert_points(&lanes[0].points, &translated(&screen, 30.0, 48.0));
}

/// Multi-series charts keep one vertical axis for all three lanes and carry
/// their shared lane styles; every exported point matches `PlotAxis::y`.
#[test]
fn svg_multi_series_paths_share_one_axis_and_lane_styles() {
    let mut vm = Session::demo().view_model();
    dual_disk_vm(&mut vm);
    let card = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("dual disk headline");
    assert!(card.is_dual());
    let axis = PlotAxis::new(card.axis(), 276.0, 48.0);
    let lanes_data = [
        (card.traces.aggregate, "2 3"),
        (card.traces.secondary, "6 4"),
        (card.traces.primary, "none"),
    ];

    let frozen = document(
        PerformanceCharts::new(&vm)
            .card(ChartId::Headline)
            .expect("dual disk headline"),
        Default::default(),
        Default::default(),
        Default::default(),
    )
    .expect("export");
    let (lanes, circles) = geometry(&frozen.svg);
    assert_eq!(lanes.len(), 3, "all three lanes exported");
    // The secondary lane intentionally starts with an isolated finite sample
    // followed by a gap, so exactly that sample exports as a dot; every other
    // finite sample belongs to a contiguous path run.
    let mut expected_dots = Vec::new();
    for (lane, (samples, dash)) in lanes.iter().zip(lanes_data) {
        assert_eq!(lane.dash, dash);
        let (expected, dots) = expected_lane(samples, card.capacity, &axis);
        expected_dots.extend(dots);
        assert_points(&lane.points, &expected);
    }
    assert_pairs(&circles, &expected_dots);
    // All lanes are compared against the SAME axis: the highest aggregate
    // sample and the lowest secondary sample land on their exact rows.
    assert!(
        lanes[2]
            .points
            .iter()
            .any(|(_, _, y)| (*y - axis.y(50.0)).abs() < 0.02)
    );
}

/// Gaps split exported runs without a bridging segment, and isolated samples
/// become dots at the same coordinates the screen dot occupies.
#[test]
fn svg_gaps_split_runs_and_isolated_dots_keep_the_screen_mapping() {
    let samples = [
        10.0,
        20.0,
        f32::NAN,
        30.0,
        f32::NAN,
        40.0,
        f32::NAN,
        50.0,
        60.0,
    ];
    let vm = detached_vm(samples.to_vec(), 14);
    let card = PerformanceCharts::new(&vm)
        .card(ChartId::Detached)
        .expect("detached card");
    let axis = PlotAxis::new(card.axis(), 276.0, 48.0);
    let (expected_line, expected_dots) = expected_lane(&samples, card.capacity, &axis);
    assert_eq!(expected_line.len(), 4, "two runs of two points");
    assert_eq!(expected_dots.len(), 2, "two isolated observations");

    let frozen = document(
        PerformanceCharts::new(&vm)
            .card(ChartId::Detached)
            .expect("detached card"),
        Default::default(),
        Default::default(),
        Default::default(),
    )
    .expect("export");
    let (lanes, circles) = geometry(&frozen.svg);
    assert_eq!(lanes.len(), 1);
    assert_eq!(
        lanes[0]
            .points
            .iter()
            .filter(|(op, _, _)| *op == 'M')
            .count(),
        2,
        "each finite run starts its own path"
    );
    assert_points(&lanes[0].points, &expected_line);
    assert_pairs(&circles, &expected_dots);

    let painted = card
        .traces
        .draw_range(card.axis(), 900.0, 228.0, card.capacity, None)
        .finish()
        .ops;
    assert_points(
        &lanes[0].points,
        &translated(&painter_line(&painted), 30.0, 48.0),
    );
    // The screen draws isolated samples as small squares whose centers carry
    // the mapping; the export draws circles on the same points.
    let dot_centers = painted.iter().filter_map(|op| match op {
        CanvasOp::FillRect([Num::Const(x), Num::Const(y), Num::Const(3.0), _]) => {
            Some((x + 1.5, y + 1.5))
        }
        _ => None,
    });
    assert_pairs(
        &dot_centers.collect::<Vec<_>>(),
        &translated(&expected_dots, -30.0, -48.0),
    );
}

/// Hovering changes only the pointer crosshair and markers on screen; it
/// never shifts the curve the SVG export freezes.
#[test]
fn svg_export_geometry_is_invariant_under_hover() {
    let mut vm = Session::demo().view_model();
    dual_disk_vm(&mut vm);
    let card = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("dual disk headline");
    let idle = card
        .traces
        .draw_range(card.axis(), 900.0, 228.0, card.capacity, None)
        .finish()
        .ops;
    let hovered = card
        .traces
        .draw_range(card.axis(), 900.0, 228.0, card.capacity, Some(1))
        .finish()
        .ops;
    let path_ops = |ops: &[CanvasOp]| {
        ops.iter()
            .filter(|op| matches!(op, CanvasOp::Path(..)))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(path_ops(&idle), path_ops(&hovered));
    let axis = PlotAxis::new(card.axis(), 228.0, 0.0);
    let markers = hovered.iter().filter_map(|op| match op {
        CanvasOp::FillRect([Num::Const(x), Num::Const(y), Num::Const(5.0), _]) => {
            Some((x + 2.5, y + 2.5))
        }
        _ => None,
    });
    let values = card.traces.at(1);
    let expected = values
        .into_iter()
        .flatten()
        .map(|v| axis.y(v))
        .collect::<Vec<_>>();
    let marker_rows = markers.map(|(_, y)| y).collect::<Vec<_>>();
    assert_eq!(marker_rows.len(), expected.len());
    for (row, expected) in marker_rows.iter().zip(expected) {
        assert!((row - expected).abs() < 0.01, "marker {row} != {expected}");
    }

    let frozen = document(
        PerformanceCharts::new(&vm)
            .card(ChartId::Headline)
            .expect("dual disk headline"),
        Default::default(),
        Default::default(),
        Default::default(),
    )
    .expect("export");
    let primary_painted = Traces::single(card.traces.primary)
        .draw_range(card.axis(), 900.0, 228.0, card.capacity, None)
        .finish()
        .ops;
    let (lanes, _) = geometry(&frozen.svg);
    assert_eq!(
        lanes.len(),
        3,
        "the hover-exported document carries all three lanes"
    );
    assert_points(
        &lanes[2].points,
        &translated(&painter_line(&primary_painted), 30.0, 48.0),
    );
}

#[test]
fn a_gap_never_draws_a_hover_marker() {
    let samples = [20.0, f32::NAN, 40.0];
    let traces = Traces::single(&samples);
    let offset = traces.offset_at(
        ChartSlots::new(samples.len(), samples.len(), 300.0).x(1),
        300.0,
        samples.len(),
    );
    assert_eq!(traces.at(offset.expect("slot"))[0], None);
    let ops = traces
        .draw_range([0.0, 100.0], 300.0, 228.0, samples.len(), offset)
        .finish()
        .ops;
    assert_eq!(
        ops.iter()
            .filter(|op| matches!(op, CanvasOp::FillRect([_, _, Num::Const(3.0), _])))
            .count(),
        2,
        "the two finite samples are still marked"
    );
    assert!(
        !ops.iter()
            .any(|op| matches!(op, CanvasOp::FillRect([_, _, Num::Const(5.0), _]))),
        "no hover marker for a gap"
    );
}
