use super::{ChartKind, ChartUnit, GpuChartMetric, QuantityFamily, Session};
use crate::bridge::projections::sparkline;
use taskforest_core::core::time::{LocalTimeRules, LocalTimeRulesObservation};
use taskmanager_application::{AppAction, AppPage};
use taskmanager_shell::fixture::edit_snapshot;

fn select(session: &mut Session, prefix: &str) {
    let key = session
        .view_model()
        .sidebar_devices
        .into_iter()
        .find(|device| device.key.starts_with(prefix))
        .expect("demo device")
        .key;
    session.select_device(&key);
}

#[test]
fn detached_disk_follows_original_generation_and_measured_throughput() {
    let mut session = Session::demo();
    session.local_time_rules = LocalTimeRulesObservation::current(LocalTimeRules::utc(), 0);
    session.open_chart(ChartKind::Disk);
    assert!(session.view_model().chart_dialog.is_none());
    select(&mut session, "disk:");
    session.open_chart(ChartKind::Disk);
    let model = session.view_model();
    let dialog = model.chart_dialog.expect("detached disk");
    assert_eq!(
        dialog.unit,
        ChartUnit::BytesPerSecond(QuantityFamily::Drive)
    );
    let bytes = *dialog.series.last().expect("disk sample");
    assert_eq!(bytes, 115.0 * 1024.0 * 1024.0);
    assert_eq!(model.disk_series.last(), Some(&12.7));
    assert!(model.disk_lane_peak >= bytes / 1_000_000.0);
    assert_eq!(
        model.disk_aggregate_series.last(),
        Some(&(bytes / 1_000_000.0))
    );
    assert!(dialog.measured_time(dialog.series.len() - 1).is_some());
    assert_eq!(dialog.measured_time(dialog.series.len()), None);
    select(&mut session, "network:");
    session.open_chart(ChartKind::Network);
    let original = session.view_model().chart_dialog.expect("still disk");
    assert_eq!(original.title, dialog.title);
    assert_eq!(original.series.last(), Some(&bytes));
    edit_snapshot(&mut session.shell, |snapshot| {
        let disk = &mut snapshot.as_mut().expect("demo snapshot").disks[0];
        disk.device_generation = disk.device_generation.next();
    });
    let stale = session.view_model().chart_dialog.expect("original window");
    assert!(!stale.target_available);
    assert!(stale.series.is_empty());
    assert_eq!(stale.measured_time(0), None);
    session.close_chart();
    session.open_chart(ChartKind::Network);
    let net = session.view_model().chart_dialog.expect("new window");
    assert_eq!(net.unit, ChartUnit::BytesPerSecond(QuantityFamily::Network));
    assert_eq!(net.series.last(), Some(&(14.0 * 1024.0 * 1024.0)));
}

#[test]
fn gpu_keyboard_and_click_share_gate_and_detached_metric_is_stable() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    select(&mut session, "gpu:");
    assert!(!session.select_gpu_chart_metric(GpuChartMetric::Power));
    assert_eq!(session.view_model().gpu_series.last(), Some(&18.0));
    session.handle_key("g", false, false, false, false);
    let model = session.view_model();
    assert_eq!(
        model.gpu_metric.expect("selector").selected,
        GpuChartMetric::Temperature
    );
    assert_eq!(model.gpu_series.last(), Some(&48.0));
    session.open_chart(ChartKind::Gpu);
    assert!(session.select_gpu_chart_metric(GpuChartMetric::Frequency));
    let model = session.view_model();
    assert_eq!(model.gpu_series.last(), Some(&900.0));
    let dialog = model.chart_dialog.expect("temperature window");
    assert!(dialog.target_available);
    assert_eq!(dialog.unit, ChartUnit::Celsius);
    assert_eq!(dialog.series.last(), Some(&48.0));
    edit_snapshot(&mut session.shell, |snapshot| {
        let gpu = &mut snapshot.as_mut().expect("demo snapshot").gpu[0];
        gpu.device_generation = gpu.device_generation.next();
    });
    session.drain();
    let model = session.view_model();
    assert_eq!(
        model.gpu_metric.expect("new selector").selected,
        GpuChartMetric::Utilization
    );
    assert!(model.gpu_series.is_empty());
    assert!(model.chart_dialog.expect("old window").series.is_empty());
}

#[test]
fn history_capacity_tracks_owner_and_sparkline_retains_gaps() {
    let mut session = Session::demo();
    let mut config = (*session.config_snapshot).clone();
    config.graph_data_points = 120;
    session.apply_config_snapshot(std::sync::Arc::new(config));
    assert_eq!(session.view_model().chart_capacity, 120);
    assert_eq!(session.shell.history.capacity(), 120);
    assert_eq!(sparkline(&[0.0, f32::NAN, 1.0, f32::INFINITY]), "▁ █ ");
    assert!(sparkline(&[f32::NAN, f32::INFINITY]).is_empty());
}

#[test]
fn resize_starts_at_rendered_width_and_interruption_reverts_preview() {
    let mut session = Session::demo();
    let original = session.sidebar_width();
    session.begin_sidebar_drag_at(40.0, 232.0);
    session.drag_sidebar_to(56.0);
    assert_eq!(session.sidebar_width(), 248.0);
    session.drag_sidebar_to(f32::NAN);
    assert_eq!(session.sidebar_width(), 248.0);
    session.cancel_sidebar_drag();
    session.end_sidebar_drag();
    assert_eq!(session.sidebar_width(), original);
    assert_eq!(session.config_snapshot.sidebar_width, original);
}

#[test]
fn keyboard_sidebar_nudge_uses_the_same_clamp_and_persisted_owner() {
    let mut session = Session::demo();
    let original = session.sidebar_width();

    session.resize_sidebar_by(10.0);
    assert_eq!(session.sidebar_width(), original + 10.0);
    assert_eq!(session.config_snapshot.sidebar_width, original + 10.0);

    session.resize_sidebar_by(f32::NEG_INFINITY);
    assert_eq!(session.sidebar_width(), original + 10.0);
    session.resize_sidebar_by(f32::NAN);
    assert_eq!(session.sidebar_width(), original + 10.0);

    session.resize_sidebar_by(-10_000.0);
    assert_eq!(session.sidebar_width(), 200.0);
    assert_eq!(session.config_snapshot.sidebar_width, 200.0);
    session.resize_sidebar_by(10_000.0);
    assert_eq!(session.sidebar_width(), 460.0);
    assert_eq!(session.config_snapshot.sidebar_width, 460.0);
}
