//! Root-owned entry points for the detached Performance chart window.
//!
//! The decision state lives in `crate::detached_chart_window` and the real
//! window adapter in `crate::gpui_app::detached_chart`. This module only maps
//! the current device selection to a typed chart request, so the render path
//! never has to know the adapter or the series authority.

use gpui::{Context, Subscription};
use taskforest_core::core::identity::DeviceId;
use taskmanager_application::i18n;
use taskmanager_shell::presentation::gpu_display_identity;
use taskmanager_telemetry_store::live_graph::MetricSeries;

use super::RootView;
use crate::detached_chart_window::DetachedChartKey;
use crate::gpui_app::detached_chart::{
    DetachedChartRequest, DetachedChartScale, DetachedChartWindow, open_detached_chart,
};
use crate::gpui_app::formatting::GraphUnit;
use crate::gpui_app::sidebar::SelectedDevice;

impl RootView {
    /// Whether the current Performance selection has a live series that can be
    /// hosted in its own window. Battery/fan pages have no `MetricSeries`
    /// authority, so no detach affordance is advertised for them.
    #[must_use]
    pub(crate) fn can_detach_performance_chart(&self) -> bool {
        !self.detached_chart.is_detached() && self.detachable_chart().is_some()
    }

    /// Detach the current Performance headline chart into a real second window.
    ///
    /// A failed window open leaves the embedded state untouched; only the
    /// adapter's granted handle moves the state machine out of `Embedded`.
    pub(crate) fn detach_performance_chart(&mut self, cx: &mut Context<Self>) {
        if self.detached_chart.is_detached() {
            return;
        }
        let Some(request) = self.detachable_chart() else {
            return;
        };
        if let Ok(window) = open_detached_chart(cx, &mut self.detached_chart, request) {
            self.detached_chart_window = Some(window);
        }
        cx.notify();
    }

    /// Close the detached chart window and return the chart to the page.
    pub(crate) fn reattach_performance_chart(&mut self, cx: &mut Context<Self>) {
        if let Some(window) = self.detached_chart_window.take() {
            crate::gpui_app::detached_chart::close_detached_chart(
                cx,
                &mut self.detached_chart,
                window,
            );
        }
        cx.notify();
    }

    /// Reconcile the typed session when a window closes outside our own close
    /// path. A user closing the detached window must return the chart to the
    /// page; closing any other window leaves the session untouched.
    pub(crate) fn install_detached_chart_close_subscription(&mut self, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        self.detached_chart_close_subscription = Some(cx.on_window_closed(
            move |app: &mut gpui::App, window_id: gpui::WindowId| {
                let _ = weak.update(app, |view: &mut RootView, cx| {
                    if view
                        .detached_chart_window
                        .as_ref()
                        .is_some_and(|window| window.window_id() == window_id)
                    {
                        view.detached_chart_window = None;
                        let _ = view.detached_chart.release_window(window_id);
                        cx.notify();
                    }
                });
            },
        ));
    }

    /// Map the selected device to the series, title, unit and scale of its
    /// headline chart. `None` means this page has no detachable series.
    pub(crate) fn detachable_chart(&self) -> Option<DetachedChartRequest> {
        let theme = self.theme;
        let units = self.display_units();
        let settings = self.performance_settings();
        let (series, device, generation, title, color, unit, scale) = match self.selected {
            SelectedDevice::Cpu => (
                MetricSeries::CpuUsagePercent,
                None,
                0,
                i18n::t("common.cpu").to_owned(),
                theme.cpu,
                GraphUnit::Percent,
                DetachedChartScale::Percent,
            ),
            SelectedDevice::Memory => (
                MetricSeries::MemoryUsagePercent,
                None,
                0,
                i18n::t("common.memory").to_owned(),
                theme.memory,
                GraphUnit::Percent,
                DetachedChartScale::Percent,
            ),
            SelectedDevice::Disk(index) => {
                let disk = self.system_snapshot().disks.get(index)?;
                (
                    MetricSeries::DiskBytesPerSec,
                    Some(DeviceId::new(disk.device_id.clone())),
                    disk.device_generation.get(),
                    display_or(&disk.name, i18n::t("common.disk")),
                    theme.disk,
                    GraphUnit::DriveRate(units),
                    DetachedChartScale::Dynamic,
                )
            }
            SelectedDevice::Nic(index) => {
                let network = self.system_snapshot().networks.get(index)?;
                (
                    MetricSeries::NetworkBytesPerSec,
                    Some(DeviceId::new(network.device_id.to_string())),
                    network.device_generation.get(),
                    display_or(&network.interface_name, i18n::t("common.network")),
                    theme.network,
                    GraphUnit::NetworkRate(units),
                    DetachedChartScale::Dynamic,
                )
            }
            SelectedDevice::Gpu(index) => {
                let gpu = self.system_snapshot().gpu.get(index)?;
                let identity = gpu_display_identity(gpu);
                (
                    MetricSeries::GpuUsagePercent,
                    Some(DeviceId::new(gpu.device_id.clone())),
                    gpu.device_generation.get(),
                    identity
                        .headline
                        .map_or_else(|| i18n::t("common.gpu").to_owned(), str::to_owned),
                    theme.gpu,
                    GraphUnit::Percent,
                    DetachedChartScale::Percent,
                )
            }
            SelectedDevice::Battery(_) | SelectedDevice::Fan(_) => return None,
        };
        let key = DetachedChartKey::new("performance", series_key(series)).ok()?;
        Some(DetachedChartRequest {
            key,
            series,
            device,
            generation,
            title: title.into(),
            color,
            unit,
            scale,
            theme,
            history: self.live_graph_history.clone(),
            settings,
        })
    }
}

fn display_or(value: &str, fallback: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

const fn series_key(series: MetricSeries) -> &'static str {
    match series {
        MetricSeries::CpuUsagePercent => "cpu-usage",
        MetricSeries::MemoryUsagePercent => "memory-usage",
        MetricSeries::DiskBytesPerSec => "disk-throughput",
        MetricSeries::NetworkBytesPerSec => "network-throughput",
        MetricSeries::GpuUsagePercent => "gpu-usage",
        MetricSeries::CpuTemperatureC => "cpu-temperature",
        MetricSeries::CpuFrequencyMhz => "cpu-frequency",
        MetricSeries::CpuPowerW => "cpu-power",
        MetricSeries::DiskActiveTimePct => "disk-active-time",
        MetricSeries::NpuUsagePercent => "npu-usage",
    }
}

/// The window handle kept by the root view. This alias keeps the field type
/// readable at the root struct without exposing adapter internals.
pub(crate) type DetachedChartWindowHandle = DetachedChartWindow;

/// The close subscription type retained by the root view.
pub(crate) type DetachedChartCloseSubscription = Subscription;
