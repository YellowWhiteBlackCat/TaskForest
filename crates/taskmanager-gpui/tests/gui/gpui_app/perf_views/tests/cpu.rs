//! CPU page fixed-composition and geometry behavior.

use super::*;
use crate::gpui_app::cpu_view::matrix_headline_height_from_available;
use taskforest_core::core::hardware::CpuType;

fn cpu_with_all_metrics() -> CpuMetrics {
    CpuMetrics::from_observations(CpuScalarObservations {
        global_usage_pct: ScalarObservation::available(42.0, 10),
        core_usage_group: ScalarObservationGroup::available(vec![12.0, 55.0, 80.0, 30.0], 10),
        frequency_mhz: ScalarObservation::available(3_200, 10),
        max_frequency_mhz: ScalarObservation::available(4_800, 10),
        per_core_frequency_group: ScalarObservationGroup::available(
            vec![3_200, 3_100, 2_800, 2_600],
            10,
        ),
        temperature_c: ScalarObservation::available(47.0, 10),
        per_core_temperature_group: ScalarObservationGroup::available(
            vec![46.0, 47.0, 48.0, 45.0],
            10,
        ),
        power_w: ScalarObservation::available(18.5, 10),
    })
}

/// The CPU view paints one honest fallback cell before indexed data and one
/// cell per reported core after the provider publishes the vector.
#[gpui::test]
async fn cpu_page_paints_one_cell_per_reported_core(cx: &mut TestAppContext) {
    let (win, view) = wrapped_root(cx);
    view.update(cx, |v, cx| {
        v.mark_telemetry_frame_ready();
        v.page = TopPage::Performance;
        v.selected = SelectedDevice::Cpu;
        cx.notify();
    });
    draw(cx, win);
    let mut vcx = VisualTestContext::from_window(win.into(), cx);
    assert!(vcx.debug_bounds("tm-perf-core:1").is_none());
    assert!(vcx.debug_bounds("tm-perf-core:0").is_some());

    view.update(cx, |v, cx| {
        v.system_snapshot_mut_for_test().cpu =
            CpuMetrics::from_observations(CpuScalarObservations {
                core_usage_group: ScalarObservationGroup::available(
                    vec![12.0, 55.0, 80.0, 30.0],
                    10,
                ),
                frequency_mhz: ScalarObservation::available(3_200, 10),
                temperature_c: ScalarObservation::available(47.0, 10),
                ..Default::default()
            });
        cx.notify();
    });
    vcx.update(|window, cx| window.draw(cx).clear(cx));
    for (index, selector) in [
        (0, "tm-perf-core:0"),
        (1, "tm-perf-core:1"),
        (2, "tm-perf-core:2"),
        (3, "tm-perf-core:3"),
    ] {
        let bounds = vcx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("core cell {index} must render"));
        assert!(bounds.size.height > px(20.0));
        assert!(bounds.size.width > px(0.0));
    }
    let first = vcx.debug_bounds("tm-perf-core:0").expect("cell 0");
    let third = vcx.debug_bounds("tm-perf-core:2").expect("cell 2");
    let plot = vcx
        .debug_bounds("tm-mini-graph-plot")
        .expect("a core has an inset plot");
    assert!(
        [
            "tm-perf-core:0",
            "tm-perf-core:1",
            "tm-perf-core:2",
            "tm-perf-core:3",
        ]
        .into_iter()
        .filter_map(|selector| vcx.debug_bounds(selector))
        .any(|cell| plot.left() > cell.left()
            && plot.right() < cell.right()
            && plot.top() > cell.top()
            && plot.bottom() < cell.bottom()),
        "the plot must stay inside its rounded core cell: plot={plot:?}"
    );
    assert!(third.origin.y > first.origin.y);
}

/// The dominant aggregate graph, simultaneous readouts, per-core matrix, and
/// details remain reachable without renderer selection state.
#[gpui::test]
async fn cpu_page_renders_dominant_graph_readouts_and_per_core_content(cx: &mut TestAppContext) {
    let (win, view) = wrapped_root(cx);
    cx.simulate_window_resize(win.into(), size(px(1180.0), px(780.0)));
    view.update(cx, |view, cx| {
        view.mark_telemetry_frame_ready();
        view.page = TopPage::Performance;
        view.selected = SelectedDevice::Cpu;
        view.system_snapshot_mut_for_test().cpu = cpu_with_all_metrics();
        cx.notify();
    });
    draw(cx, win);
    let mut vcx = VisualTestContext::from_window(win.into(), cx);
    let main_surface = vcx
        .debug_bounds("tm-perf-main-surface")
        .expect("shared Performance main surface");
    let stats_surface = vcx
        .debug_bounds("tm-perf-stats-surface")
        .expect("shared pinned stats surface");
    let utilization = vcx
        .debug_bounds("tm-perf-chart:cpu-headline-graph")
        .expect("dominant utilization graph");
    assert!(utilization.left() >= main_surface.left() - px(0.5));
    assert!(
        utilization.right() <= stats_surface.left() - px(11.0),
        "CPU graph content must keep its internal trailing inset before the pinned rail: graph={utilization:?}, stats={stats_surface:?}"
    );
    assert_eq!(
        main_surface.right(),
        stats_surface.left(),
        "the rail surface still owns the outer split seam"
    );
    let heading_leading = vcx
        .debug_bounds("tm-perf-title-text")
        .expect("CPU heading leading slot");
    let heading_trailing = vcx
        .debug_bounds("tm-perf-subtitle-text")
        .expect("CPU heading trailing slot");
    let title_action = vcx
        .debug_bounds("tm-perf-title-action")
        .expect("CPU title action slot");
    assert!(heading_trailing.left() > heading_leading.left());
    assert!(
        heading_trailing.right() <= title_action.left() - px(11.5),
        "the CPU model slot must yield to the title action without overlapping it: leading={heading_leading:?}, trailing={heading_trailing:?}, action={title_action:?}"
    );
    assert!(
        title_action.right() >= utilization.right() - px(1.0),
        "the title action must keep the heading's trailing edge: action={title_action:?}, graph={utilization:?}"
    );
    assert!(vcx.debug_bounds("tm-cpu-readouts").is_some());
    let first_core = vcx
        .debug_bounds("tm-perf-core:0")
        .expect("first per-core graph");
    let chart_surface = main_surface;
    assert!(
        utilization.size.height > first_core.size.height,
        "the aggregate graph ({:?}) must remain taller than a per-core graph ({:?})",
        utilization.size.height,
        first_core.size.height
    );
    let last_core = vcx
        .debug_bounds("tm-perf-core:3")
        .expect("last per-core graph");
    assert!(last_core.bottom() <= chart_surface.bottom() + px(0.5));
    assert!(stats_surface.size.height >= main_surface.size.height - px(1.0));
    let panel = vcx
        .debug_bounds("tm-cpu-details-panel")
        .expect("pinned CPU details");
    let details_viewport = vcx
        .debug_bounds("tm-cpu-details-scroll")
        .expect("CPU details must expose a bounded scroll viewport");
    let details_scrollbar = vcx
        .debug_bounds("tm-cpu-details-scrollbar")
        .expect("CPU details must expose its pinned scrollbar hit rail");
    assert!(
        details_viewport.left() >= stats_surface.left() - px(0.5)
            && details_viewport.right() <= stats_surface.right() + px(0.5),
        "CPU details viewport must stay inside the statistics rail: viewport={details_viewport:?}, stats={stats_surface:?}"
    );
    assert!(
        details_scrollbar.right() <= stats_surface.right() + px(0.5)
            && details_scrollbar.bottom() <= stats_surface.bottom() + px(0.5),
        "CPU details scrollbar must stay pinned inside the statistics rail: scrollbar={details_scrollbar:?}, stats={stats_surface:?}"
    );
    assert!(
        panel.right() <= stats_surface.right() - px(8.0),
        "CPU details must keep the shared trailing inset before the rail edge: panel={panel:?}, stats={stats_surface:?}"
    );
    let mut last_spec = None;
    for index in 0..32 {
        let selector: &'static str = Box::leak(format!("tm-cpu-spec:{index}").into_boxed_str());
        let Some(row) = vcx.debug_bounds(selector) else {
            break;
        };
        last_spec = Some(row);
    }
    let last_spec = last_spec.expect("CPU details must paint at least one specification row");
    assert!(
        last_spec.bottom() <= stats_surface.bottom() - px(4.0),
        "CPU specification rows must end inside the fixed statistics surface: last={last_spec:?}, stats={stats_surface:?}"
    );

    let (compact_win, compact_view) = wrapped_root(cx);
    cx.simulate_window_resize(compact_win.into(), size(px(720.0), px(480.0)));
    compact_view.update(cx, |view, cx| {
        view.mark_telemetry_frame_ready();
        view.page = TopPage::Performance;
        view.selected = SelectedDevice::Cpu;
        view.system_snapshot_mut_for_test().cpu = cpu_with_all_metrics();
        cx.notify();
    });
    draw(cx, compact_win);
    let mut vcx = VisualTestContext::from_window(compact_win.into(), cx);
    let compact_surface = vcx
        .debug_bounds("tm-perf-main-viewport")
        .expect("compact elastic CPU chart surface");
    let graph = vcx
        .debug_bounds("tm-perf-chart-card:cpu-headline-graph")
        .expect("compact dominant utilization graph");
    assert!(graph.left() >= compact_surface.left() - px(0.5));
    assert!(
        graph.right() <= compact_surface.right() - px(7.0),
        "rail-less ultra-compact CPU view must retain a real trailing page inset"
    );
    assert!(
        graph.size.height >= px(180.0),
        "the headline tier keeps its readable card floor under a compact budget: {graph:?}"
    );
    assert!(vcx.debug_bounds("tm-cpu-readouts").is_some());
    assert!(vcx.debug_bounds("tm-cpu-per-core-matrix").is_none());
    let compact_stats = vcx
        .debug_bounds("tm-perf-stats-surface")
        .expect("compact CPU details surface");
    let mut compact_last_spec = None;
    for index in 0..32 {
        let selector: &'static str = Box::leak(format!("tm-cpu-spec:{index}").into_boxed_str());
        let Some(row) = vcx.debug_bounds(selector) else {
            break;
        };
        compact_last_spec = Some(row);
    }
    let compact_last_spec =
        compact_last_spec.expect("compact CPU details must paint a specification row");
    assert!(
        compact_last_spec.bottom() <= compact_stats.bottom() - px(4.0),
        "compact CPU specification rows must end inside the fixed stats surface: last={compact_last_spec:?}, stats={compact_stats:?}"
    );
}

/// Width and height are independent layout axes: a panoramic, short window
/// keeps the horizontal sidebar/details composition but collapses the
/// height-hungry per-core matrix.
#[gpui::test]
async fn cpu_page_uses_wide_short_budget_without_reintroducing_compact_mode(
    cx: &mut TestAppContext,
) {
    let (win, view) = wrapped_root(cx);
    cx.simulate_window_resize(win.into(), size(px(2048.0), px(540.0)));
    view.update(cx, |view, cx| {
        view.mark_telemetry_frame_ready();
        view.page = TopPage::Performance;
        view.selected = SelectedDevice::Cpu;
        view.system_snapshot_mut_for_test().cpu = cpu_with_all_metrics();
        cx.notify();
    });
    draw(cx, win);
    let mut vcx = VisualTestContext::from_window(win.into(), cx);
    let main = vcx
        .debug_bounds("tm-perf-main-surface")
        .expect("wide-short layout retains the main split surface");
    let stats = vcx
        .debug_bounds("tm-perf-stats-surface")
        .expect("wide-short layout retains the pinned details surface");
    let graph = vcx
        .debug_bounds("tm-perf-chart-card:cpu-headline-graph")
        .expect("wide-short layout retains the dominant graph");
    assert!(vcx.debug_bounds("tm-cpu-per-core-matrix").is_none());
    assert_eq!(main.right(), stats.left());
    assert!(graph.right() <= stats.left() - px(11.0));
    assert!(
        graph.size.height >= px(180.0),
        "the headline tier keeps its readable card floor: {graph:?}"
    );
}

#[test]
fn cpu_matrix_headline_height_respects_the_shared_floor_and_cap() {
    assert_eq!(
        matrix_headline_height_from_available(139.9),
        None,
        "below the companion floor the matrix must stay hidden"
    );
    assert_eq!(
        matrix_headline_height_from_available(140.0),
        Some(140.0),
        "the shared companion floor is the inclusive admission boundary"
    );
    assert_eq!(
        matrix_headline_height_from_available(200.0),
        Some(200.0),
        "the companion headline may occupy its full stock cap"
    );
    assert_eq!(
        matrix_headline_height_from_available(200.1),
        Some(200.0),
        "surplus height goes to the lower band, never past the headline cap"
    );
}

/// A full readout band is taller than the minimum one-line band. With a
/// 16-core, three-class matrix the allocator must charge that real header
/// footprint and shrink the headline into the companion band, instead of
/// reserving the old fixed headline ceiling and cutting the final matrix row
/// behind the fixed viewport's `overflow_hidden`.
#[gpui::test]
async fn cpu_full_readouts_and_16_core_matrix_fit_without_clipping(cx: &mut TestAppContext) {
    let (win, view) = wrapped_root(cx);
    cx.simulate_window_resize(win.into(), size(px(1180.0), px(780.0)));
    view.update(cx, |view, cx| {
        view.mark_telemetry_frame_ready();
        view.page = TopPage::Performance;
        view.selected = SelectedDevice::Cpu;
        view.system_snapshot_mut_for_test().cpu =
            CpuMetrics::from_observations(CpuScalarObservations {
                global_usage_pct: ScalarObservation::available(42.0, 10),
                core_usage_group: ScalarObservationGroup::available(
                    (0..16).map(|index| index as f32).collect(),
                    10,
                ),
                frequency_mhz: ScalarObservation::available(3_200, 10),
                temperature_c: ScalarObservation::available(47.0, 10),
                power_w: ScalarObservation::available(18.5, 10),
                ..Default::default()
            });
        view.hardware_mut_for_test().cpu_types = (0..16)
            .map(|index| match index {
                0..=3 => CpuType::Performance,
                4..=11 => CpuType::Efficient,
                _ => CpuType::LowPower,
            })
            .collect();
        cx.notify();
    });
    draw(cx, win);
    let mut vcx = VisualTestContext::from_window(win.into(), cx);
    assert!(
        vcx.debug_bounds("tm-cpu-readouts").is_some(),
        "the full readout band must paint in the Charts runway"
    );
    assert!(
        vcx.debug_bounds("tm-cpu-per-core-matrix").is_some(),
        "the 16-core matrix must remain admitted when the complete footprint fits"
    );
    let viewport = vcx
        .debug_bounds("tm-perf-main-viewport")
        .expect("CPU fixed viewport");
    let headline = vcx
        .debug_bounds("tm-perf-chart-card:cpu-headline-graph")
        .expect("CPU headline beside the matrix");
    assert!(
        headline.size.height >= px(140.0) && headline.size.height <= px(200.0),
        "the headline must stay in the companion band: {headline:?}"
    );
    let last_core = vcx
        .debug_bounds("tm-perf-core:15")
        .expect("final 16-core matrix row");
    assert!(
        last_core.bottom() <= viewport.bottom() - px(8.0),
        "the matrix must retain the shared bottom safety band: last={last_core:?}, \
         headline={headline:?}, viewport={viewport:?}"
    );
}
