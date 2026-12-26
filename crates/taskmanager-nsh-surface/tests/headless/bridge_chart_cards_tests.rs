use super::{ChartCursor, ChartId, ChartRow, ChartUnit, Lane, PerformanceCharts, render_trace};
use crate::bridge::Session;
use taskmanager_application::{AppAction, AppPage};
use unicode_width::UnicodeWidthStr;

fn viewed(prefix: &str) -> Session {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    let key = session
        .view_model()
        .sidebar_devices
        .into_iter()
        .find(|row| row.key.starts_with(prefix))
        .expect("fixture device")
        .key;
    session.select_device(&key);
    session
}

#[test]
fn desktop_and_cell_cards_share_disk_lanes_units_and_page_order() {
    use taskmanager_application::i18n::t;

    let vm = viewed("disk:").view_model();
    let charts = PerformanceCharts::new(&vm);
    assert_eq!(charts.ids(), [ChartId::Headline, ChartId::DiskActivity]);
    let main = charts.card(ChartId::Headline).expect("disk throughput");
    let companion = charts.card(ChartId::DiskActivity).expect("disk activity");
    assert!(main.peak >= main.traces.aggregate.last().copied().expect("total"));
    let summary = main.readout(None);
    assert!(summary.contains(t("common.latest")));
    assert!(summary.contains(t("common.avg")));
    assert!(summary.contains(t("common.peak")));
    assert_eq!(companion.unit, ChartUnit::Percent);
    let desktop = main.readout(Some(0));
    let rows = crate::snapshot::frame_rows(&vm, 104, 32);
    let plotted = rows
        .iter()
        .filter_map(|r| r.chart.map(|chart| (chart, r)))
        .collect::<Vec<_>>();
    assert_eq!(
        plotted.iter().map(|(chart, _)| *chart).collect::<Vec<_>>(),
        [
            ChartRow::main(ChartId::Headline),
            ChartRow {
                card: ChartId::Headline,
                lane: Some(Lane::Primary)
            },
            ChartRow {
                card: ChartId::Headline,
                lane: Some(Lane::Secondary)
            },
            ChartRow::main(ChartId::DiskActivity),
        ]
    );
    for (_, row) in &plotted {
        assert!(row.target.is_none());
        assert!(row.text.width() <= 104);
    }
    for (lane, raw) in [Lane::Primary, Lane::Secondary]
        .into_iter()
        .zip(main.traces.at(0))
    {
        let text = main.format_value(raw);
        assert!(desktop.contains(main.lane_label(lane)) && desktop.contains(&text));
        let cells = ChartRow {
            card: ChartId::Headline,
            lane: Some(lane),
        }
        .resolve(&vm, 40);
        assert!(cells.heading.contains(main.lane_label(lane)) && cells.heading.contains(&text));
        assert!(cells.trace.chars().any(|ch| ch != ' '));
        assert!(cells.text().width() <= 40);
    }
}

#[test]
fn real_gpu_engine_inventory_precedes_memory_and_keeps_its_unit() {
    use taskforest_core::core::metrics::{GpuEngine, GpuScalarObservations, ScalarObservation};
    use taskmanager_shell::fixture::{
        ProjectionSeedFact, record_demo_history_frame, seed_projection_fact,
    };
    use taskmanager_shell::presentation::gpu_chart_metric::GpuChartMetric;
    let mut session = viewed("gpu:");
    let mut snapshot = session
        .shell
        .projection()
        .snapshot
        .clone()
        .expect("fixture");
    snapshot.timestamp_ms += 1_000_000;
    let at = snapshot.timestamp_ms;
    snapshot.gpu[0].engines = vec![
        GpuEngine {
            name: "Render".to_owned(),
            usage_pct: 43.0,
            ..GpuEngine::default()
        },
        GpuEngine {
            name: "Video".to_owned(),
            usage_pct: 0.0,
            ..GpuEngine::default()
        },
    ];
    snapshot.gpu[0].apply_scalar_observations(GpuScalarObservations {
        utilization_pct: ScalarObservation::available(56.0, at),
        temperature_c: ScalarObservation::available(49.0, at),
        dedicated_vram_used_bytes: ScalarObservation::available(25, at),
        dedicated_vram_total_bytes: ScalarObservation::available(100, at),
        ..GpuScalarObservations::default()
    });
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Snapshot(Box::new(Some(snapshot.clone()))),
    );
    record_demo_history_frame(&mut session.shell, &snapshot, None, None);
    assert!(session.select_gpu_chart_metric(GpuChartMetric::Temperature));
    let vm = session.view_model();
    let charts = PerformanceCharts::new(&vm);
    assert_eq!(
        charts.ids(),
        [
            ChartId::Headline,
            ChartId::GpuEngine(0),
            ChartId::GpuEngine(1),
            ChartId::GpuMemory,
        ]
    );
    for (id, unit, sample) in [
        (ChartId::Headline, ChartUnit::Celsius, 49.0),
        (ChartId::GpuEngine(0), ChartUnit::Percent, 43.0),
        (ChartId::GpuEngine(1), ChartUnit::Percent, 0.0),
        (ChartId::GpuMemory, ChartUnit::Percent, 25.0),
    ] {
        let card = charts.card(id).expect("shared card");
        assert_eq!(card.unit, unit);
        assert_eq!(card.traces.at(0)[0], Some(sample), "{id:?}");
    }
}

#[test]
fn actual_window_never_uses_completion_time_or_labels_a_gap() {
    use super::ChartClock;
    use taskforest_core::core::{
        metrics::MetricSample,
        time::{LocalTimeRules, LocalTimeRulesObservation},
    };
    use taskmanager_shell::presentation::{local_timestamp, missing_value};
    let rules = LocalTimeRulesObservation::current(LocalTimeRules::utc(), 0);
    let first = 1_785_292_800_000;
    let next = first + 17_000;
    let completion = next + 480_000;
    let mut vm = Session::demo().view_model();
    vm.cpu_series = vec![12.0, 20.0, f32::NAN];
    vm.headline_clock = ChartClock::measured(
        &[
            MetricSample::measured(12.0, first, first + 1_000),
            MetricSample::measured(20.0, next, completion),
            MetricSample::gap(completion + 1_000),
        ],
        &rules,
    );
    let card = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("host chart");
    assert_eq!(card.measured_span().as_deref(), Some("17s"));
    let hovered = card.readout(Some(1));
    assert!(hovered.contains(&local_timestamp(next, &rules)));
    assert!(!hovered.contains(&local_timestamp(completion, &rules)));
    assert_eq!(card.readout(Some(0)), missing_value());
    assert!(
        ChartRow::main(ChartId::Headline)
            .resolve(&vm, 100)
            .heading
            .contains("17s")
    );
}

#[test]
fn wide_cpu_cell_row_reuses_the_shared_graph_summary() {
    use taskmanager_application::i18n::t;

    let session = viewed("cpu");
    let mut vm = session.view_model();
    vm.cpu_series = vec![10.0, 20.0, 30.0];
    let heading = ChartRow::main(ChartId::Headline).resolve(&vm, 100).heading;
    assert!(heading.contains(t("common.latest")));
    assert!(heading.contains(t("common.avg")));
    assert!(heading.contains(t("common.peak")));
}

/// The card's vertical domain is the window's own range while the window is
/// short of the frame's capacity: a quiet core that moves between 30% and
/// 60% must not draw as a line hugging the baseline of a `0..100` scale.
/// A window that has filled its capacity keeps the declared scale.
#[test]
fn a_short_percent_window_scales_to_its_own_range() {
    let session = viewed("cpu");
    let mut vm = session.view_model();
    vm.chart_capacity = 120;
    vm.cpu_series = vec![30.0, 50.0, 42.0, 60.0];
    let card = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("CPU headline");
    let [low, high] = card.axis();
    assert!(
        low >= 0.0,
        "a non-negative window keeps the baseline at zero"
    );
    assert!(
        low < 30.0 && high > 60.0,
        "the axis brackets the window's range with margin: {low}..{high}"
    );
    assert!(
        high < 100.0,
        "the window's own range replaces the declared full scale: {high}"
    );

    // A window that has filled the frame reads against the declared scale.
    vm.chart_capacity = 4;
    let full = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("CPU headline");
    assert_eq!(full.traces.span(), full.capacity);
    assert_eq!(full.axis(), [0.0, full.peak]);
}

/// A window without two distinct finite observations keeps the declared
/// scale: the domain never invents amplitude out of a flat or absent window.
#[test]
fn a_flat_or_absent_window_keeps_the_declared_scale() {
    let session = viewed("cpu");
    let mut vm = session.view_model();
    vm.chart_capacity = 120;
    vm.cpu_series = vec![40.0, 40.0, 40.0];
    let flat = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("CPU headline");
    assert_eq!(flat.axis(), [0.0, flat.peak]);
    vm.cpu_series = vec![f32::NAN, f32::NAN];
    let absent = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("CPU headline");
    assert_eq!(absent.axis(), [0.0, absent.peak]);
}

/// A unit that declares its own scale keeps it: only a percentage window
/// re-scales, so a rate or a temperature never moves its ceiling.
#[test]
fn a_declared_rate_ceiling_is_never_overridden() {
    let session = viewed("disk:");
    let mut vm = session.view_model();
    vm.chart_capacity = 120;
    vm.disk_read_series = vec![1.0, 2.0, 3.0];
    vm.disk_write_series = vec![1.0, 2.0, 3.0];
    vm.disk_lane_peak = 100.0;
    let card = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("disk throughput");
    assert_eq!(card.axis(), [0.0, 100.0]);
}

#[test]
fn shared_cpu_cursor_keeps_sample_index_label_and_gap_absence() {
    let session = viewed("cpu");
    let mut vm = session.view_model();
    vm.cpu_series = vec![10.0, 20.0, f32::NAN];
    let row = ChartRow::main(ChartId::Headline);

    let selected = row.resolve_at(&vm, 100, ChartCursor::Sample(1));
    let sample = selected.sample.as_ref().expect("finite selected sample");
    assert_eq!(sample.index, 1);
    assert_eq!(sample.total, 3);
    assert!(selected.heading.contains("2/3"));
    assert!(selected.heading.contains("20.0%"));
    assert!(selected.readout.contains("20.0%"));
    assert!(selected.cursor_text(24).chars().count() <= 24);

    let gap = row.resolve_at(&vm, 100, ChartCursor::Sample(2));
    assert!(gap.sample.is_none(), "a gap has no sample label");
    assert!(gap.readout.contains('—'));

    let stale = row.resolve_at(&vm, 100, ChartCursor::Sample(99));
    let live = row.resolve(&vm, 100);
    assert_eq!(stale.sample, None);
    assert_eq!(stale.heading, live.heading);
}

#[test]
fn shared_cursor_steps_from_live_and_stays_bounded() {
    assert_eq!(ChartCursor::Live.step(1, true), ChartCursor::Live);
    assert_eq!(ChartCursor::Live.step(3, true), ChartCursor::Sample(1));
    assert_eq!(ChartCursor::Live.step(3, false), ChartCursor::Sample(2));
    assert_eq!(ChartCursor::Sample(0).step(3, true), ChartCursor::Sample(0));
    assert_eq!(
        ChartCursor::Sample(2).step(3, false),
        ChartCursor::Sample(2)
    );
    assert_eq!(ChartCursor::Sample(1).offset(3), Some(1));
    assert_eq!(ChartCursor::Sample(4).offset(3), None);
}

#[test]
fn terminal_trace_does_not_connect_finite_samples_across_a_gap() {
    let trace = render_trace(&[10.0, f32::NAN, 30.0], 3, 3, [0.0, 30.0], 2);
    let mut cells = trace.chars();
    assert!(cells.next().is_some_and(|cell| cell != ' '));
    assert_eq!(cells.next(), Some(' '));
}

#[test]
fn terminal_trace_keeps_compressed_continuous_samples_visible() {
    let trace = render_trace(&[10.0, 20.0, 30.0], 3, 3, [0.0, 30.0], 2);
    assert_eq!(trace.chars().count(), 2);
    assert!(trace.chars().all(|cell| cell != ' '));
}
