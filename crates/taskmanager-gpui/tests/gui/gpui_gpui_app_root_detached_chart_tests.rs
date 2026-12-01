use crate::detached_chart_window::DetachedChartKey;
use crate::gpui_app::detached_chart::DetachedChartScale;
use crate::gpui_app::root::RootView;
use crate::gpui_app::sidebar::SelectedDevice;
use gpui::{AppContext, TestAppContext, WindowId};
use taskmanager_telemetry_store::live_graph::MetricSeries;
use taskmanager_theme::Theme;

fn root(cx: &mut TestAppContext) -> gpui::Entity<RootView> {
    cx.new(|cx| RootView::new(Theme::dark(), cx))
}

#[gpui::test]
async fn host_pages_map_to_their_host_series(cx: &mut TestAppContext) {
    let root = root(cx);
    root.update(cx, |view, _cx| {
        view.selected = SelectedDevice::Cpu;
        assert!(view.can_detach_performance_chart());
        let request = view.detachable_chart().expect("cpu chart is detachable");
        assert_eq!(request.series, MetricSeries::CpuUsagePercent);
        assert_eq!(request.device, None);
        assert_eq!(request.scale, DetachedChartScale::Percent);
        assert_eq!(request.title.as_ref(), "CPU");

        view.selected = SelectedDevice::Memory;
        let request = view.detachable_chart().expect("memory chart is detachable");
        assert_eq!(request.series, MetricSeries::MemoryUsagePercent);
        assert_eq!(request.device, None);
    });
}

#[gpui::test]
async fn pages_without_a_metric_series_advertise_no_detach(cx: &mut TestAppContext) {
    let root = root(cx);
    root.update(cx, |view, _cx| {
        for selected in [SelectedDevice::Battery(0), SelectedDevice::Fan(0)] {
            view.selected = selected;
            assert!(!view.can_detach_performance_chart());
            assert!(view.detachable_chart().is_none());
        }
    });
}

#[gpui::test]
async fn an_active_session_removes_the_detach_affordance(cx: &mut TestAppContext) {
    let root = root(cx);
    root.update(cx, |view, _cx| {
        view.selected = SelectedDevice::Cpu;
        assert!(view.can_detach_performance_chart());
        view.detached_chart
            .grant(
                DetachedChartKey::new("performance", "cpu-usage").expect("key"),
                crate::detached_chart_window::ChartWindowDetachMode::SeparateWindow,
                WindowId::from(11),
            )
            .expect("grant");
        assert!(view.detached_chart.is_detached());
        assert!(!view.can_detach_performance_chart());
    });
}

#[gpui::test]
async fn a_foreign_window_close_leaves_the_session_intact(cx: &mut TestAppContext) {
    let root = root(cx);
    root.update(cx, |view, _cx| {
        view.detached_chart
            .grant(
                DetachedChartKey::new("performance", "cpu-usage").expect("key"),
                crate::detached_chart_window::ChartWindowDetachMode::SeparateWindow,
                WindowId::from(21),
            )
            .expect("grant");
        assert_eq!(
            view.detached_chart.release_window(WindowId::from(22)),
            Err(crate::detached_chart_window::DetachedChartWindowError::ForeignWindow)
        );
        assert!(view.detached_chart.is_detached());
    });
}
