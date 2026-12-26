use nsh_core::canvas::{CanvasOp, Num, PathOp};
use taskmanager_nsh_surface::bridge::{ChartKind, ChartUnit, Session};
use taskmanager_shell::presentation::{ChartSlots, missing_value};

use super::paint::TracePaint;
use super::{detachable, page_budget};
use taskmanager_nsh_surface::bridge::chart_cards::{ChartId, PerformanceCharts, Traces};
use taskmanager_ui_contract::presentation::vocabulary::{
    DeviceNavigationPresentation, PerformanceChartInventory, PerformanceDetailsPresentation,
};

#[test]
fn hover_index_maps_position_to_nearest_sample() {
    let values = [0.0, 25.0, 100.0];
    let traces = Traces::single(&values);
    for (width, capacity) in [(300.0, 11), (103.75, 4), (189.5, 1)] {
        let slots = ChartSlots::new(values.len(), capacity, width);
        for (index, &sample) in values.iter().enumerate() {
            let offset = traces
                .offset_at(slots.x(index), width, capacity)
                .expect("sample");
            assert_eq!(traces.at(offset)[0], Some(sample));
        }
    }
    let ops = traces.draw(100.0, 400.0, 200.0, 5, None).finish().ops;
    assert!(ops.contains(&CanvasOp::Path(PathOp::MoveTo(
        Num::Const(200.0),
        Num::Const(200.0)
    ))));
    assert!(ops.iter().any(|op| matches!(
        op,
        CanvasOp::Path(PathOp::CubicTo(coords))
            if matches!(coords[4], Num::Const(300.0)) && matches!(coords[5], Num::Const(150.0))
    )));
    assert!(ops.iter().any(|op| matches!(
        op,
        CanvasOp::Path(PathOp::CubicTo(coords))
            if matches!(coords[4], Num::Const(400.0)) && matches!(coords[5], Num::Const(0.0))
    )));
}

#[test]
fn hover_index_clamps_and_rejects_degenerate_inputs() {
    let traces = Traces::single(&[4.0]);
    assert_eq!(traces.offset_at(-1.0, 10.0, 60), None);
    assert_eq!(traces.offset_at(9.0, 0.0, 60), None);
    assert_eq!(traces.offset_at(f32::NAN, 10.0, 60), None);
    assert_eq!(traces.offset_at(400.0, 10.0, 60), Some(0));
    assert_eq!(traces.at(usize::MAX), [None; 3]);
    assert!(
        traces
            .draw(100.0, f32::NAN, 24.0, 60, Some(0))
            .finish()
            .ops
            .is_empty()
    );
    let ops = traces.draw(100.0, 130.0, 50.0, 60, Some(0)).finish().ops;
    assert!(
        ops.contains(&CanvasOp::FillRect([
            Num::Const(125.0),
            Num::Const(45.0),
            Num::Const(5.0),
            Num::Const(5.0),
        ])),
        "the single observation is marked inside the resized frame"
    );
}

#[test]
fn first_frame_distinguishes_collecting_missing_and_real_observations() {
    assert_eq!(
        Traces::single(&[]).status_key(),
        Some("common.collecting_telemetry")
    );
    assert_eq!(
        Traces::single(&[0.0]).status_key(),
        Some("common.collecting_telemetry")
    );
    assert_eq!(
        Traces::single(&[f32::NAN, f32::INFINITY]).status_key(),
        Some("dashboard.unavailable")
    );
    let lanes = Traces {
        primary: &[f32::NAN],
        secondary: &[0.0, 2.0],
        aggregate: &[],
    };
    assert_eq!(lanes.status_key(), None);
}

#[test]
fn gaps_lift_the_pen_and_never_draw_a_hovered_zero() {
    let trace = Traces::single(&[20.0, 10.0, f32::NAN, 0.0, 30.0]);
    let draw = |offset| trace.draw(100.0, 200.0, 80.0, 5, offset).finish().ops;
    let base = draw(None);
    assert_eq!(
        base.iter()
            .filter(|op| matches!(op, CanvasOp::Path(PathOp::MoveTo(..))))
            .count(),
        2
    );
    assert_eq!(
        base.iter()
            .filter(|op| matches!(op, CanvasOp::Path(PathOp::CubicTo(..))))
            .count(),
        2
    );
    assert_eq!(base, draw(Some(2)));
    assert_eq!(base, draw(Some(9)));
    assert_ne!(base, draw(Some(1)));
    assert_eq!(trace.at(1)[0], Some(0.0));
}

#[test]
fn both_lanes_read_the_same_tick_with_a_shorter_or_missing_primary() {
    let lanes = Traces {
        primary: &[1.0, f32::NAN],
        secondary: &[2.0, 3.0, 4.0],
        aggregate: &[5.0, 6.0, 7.0],
    };
    assert_eq!(lanes.at(2), [None, Some(2.0), Some(5.0)]);
    assert_eq!(lanes.at(1), [Some(1.0), Some(3.0), Some(6.0)]);
    assert_eq!(lanes.at(0), [None, Some(4.0), Some(7.0)]);
    let ops = lanes.draw(10.0, 200.0, 100.0, 3, Some(0)).finish().ops;
    let dashes = ops
        .iter()
        .filter_map(|op| match op {
            CanvasOp::LineDash(dash) => Some(dash.len()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(dashes, vec![2, 2, 0], "the primary stroke resets the dash");
    let markers = ops
        .iter()
        .filter(|op| matches!(op, CanvasOp::FillRect([_, _, Num::Const(5.0), _])))
        .count();
    assert_eq!(
        markers, 2,
        "secondary and aggregate are present, primary is not"
    );
}

#[test]
fn detached_and_embedded_readouts_never_share_identity_or_units() {
    let mut session = Session::demo();
    let key = session
        .view_model()
        .sidebar_devices
        .into_iter()
        .find(|row| row.key.starts_with("disk:"))
        .expect("demo disk")
        .key;
    session.select_device(&key);
    session.open_chart(ChartKind::Disk);
    let mut vm = session.view_model();
    let charts = PerformanceCharts::new(&vm);
    let dialog = charts.card(ChartId::Detached).expect("dialog");
    let embedded = charts.card(ChartId::Headline).expect("disk");
    let activity = charts.card(ChartId::DiskActivity).expect("activity");
    let total = dialog
        .unit
        .format(dialog.traces.at(0)[0].expect("total"), vm.chart_units);
    assert!(embedded.readout(Some(0)).contains(&total));
    assert!(dialog.readout(Some(0)).contains(&total));
    assert_eq!(activity.unit, ChartUnit::Percent);
    assert!(activity.readout(Some(0)).contains('%'));
    vm.disk_read_series = vec![0.0, f32::NAN];
    let embedded = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("gap");
    assert!(embedded.readout(Some(0)).contains(&missing_value()));
    session.select_device("disk:removed");
    let missing = session.view_model();
    assert_eq!(detachable(&missing), None);
    let charts = PerformanceCharts::new(&missing);
    assert_eq!(
        charts
            .card(ChartId::Headline)
            .expect("missing slot")
            .status_key(),
        Some("dashboard.unavailable")
    );
    assert!(
        charts
            .card(ChartId::Detached)
            .expect("original")
            .readout(Some(0))
            .contains(&total)
    );
}

#[test]
fn slot_budget_spends_rails_once_and_preserves_the_main_floor() {
    for (width, height) in [
        (280.0, 240.0),
        (460.0, 300.0),
        (620.0, 620.0),
        (832.0, 450.0),
        (960.0, 600.0),
        (1520.0, 900.0),
    ] {
        let budget = page_budget(width, height, 460.0);
        let stats = if budget.details == PerformanceDetailsPresentation::Pinned {
            budget.stats_width
        } else {
            0.0
        };
        assert!(
            (budget.sidebar_width + budget.main_width + budget.main_trailing_inset + stats - width)
                .abs()
                < 0.01
        );
        assert!(budget.main_width >= width.min(320.0));
        assert_eq!(
            budget.device_navigation == DeviceNavigationPresentation::Strip,
            budget.sidebar_width == 0.0
        );
    }
    let compact = page_budget(440.0, 280.0, 460.0);
    assert_eq!(
        compact.device_navigation,
        DeviceNavigationPresentation::Strip
    );
    assert_eq!(
        compact.chart_inventory,
        PerformanceChartInventory::AggregateOnly
    );
    let wide = page_budget(1520.0, 900.0, 460.0);
    assert_eq!(
        wide.device_navigation,
        DeviceNavigationPresentation::Sidebar
    );
    assert_eq!(wide.details, PerformanceDetailsPresentation::Pinned);
    assert_eq!(wide.chart_inventory, PerformanceChartInventory::Full);
    assert_eq!(wide.sidebar_width, 460.0);
}
