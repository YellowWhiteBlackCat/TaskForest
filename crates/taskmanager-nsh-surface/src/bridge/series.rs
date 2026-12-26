//! Selected-device series projections for the Performance page:
//! swap headline, per-core grid, battery/fan dynamic lanes, GPU
//! engine lanes, and the selected disk's aggregate throughput lane.
//! All samples come from generation-scoped correlated rings — gaps
//! stay `NaN`, never fabricated zeros.

use std::collections::BTreeSet;

use taskforest_contract::CapabilityId;
use taskforest_core::core::identity::DeviceId;
use taskforest_core::core::metrics::{GpuEngine, GpuEngineMetric, GpuMetrics, SystemSnapshot};
use taskmanager_shell::presentation::gpu_chart_metric::{
    GpuChartMetric, GpuChartMetricAvailability, GpuChartMetricProjection, gpu_chart_metric_history,
};
use taskmanager_shell::presentation::gpu_engine_rows::{
    GpuEngineRowsPresentation, present_gpu_engine_rows,
};
use taskmanager_shell::presentation::trend::{self, TrendSeries};
use taskmanager_shell::{ShellApp, gpu_chart_metric_gate};

use super::Session;
use taskmanager_shell::presentation::observed_percentage;

use super::devices::{
    DECIMAL_BYTES_PER_MEGABYTE, DynamicFamily, device_generation, dynamic_samples, f32_samples,
    matching, u64_samples,
};

/// Primary + companion dynamic series for the selected battery
/// (capacity % + power W) or fan (RPM + companion temperature °C).
/// Empty pairs when the selection names no such device or no
/// generation-scoped ring exists.
pub(super) fn selected_dynamic_series(
    shell: &ShellApp,
    selected: Option<&str>,
) -> (Vec<f32>, Vec<f32>) {
    let Some(key) = selected else {
        return (Vec::new(), Vec::new());
    };
    let store = shell.projection();
    if let Some(id) = key.strip_prefix("battery:") {
        let Some(battery) = store
            .power_supplies
            .as_ref()
            .and_then(|powers| powers.batteries.iter().find(|b| b.id == id))
        else {
            return (Vec::new(), Vec::new());
        };
        let generation = battery.device_generation.get();
        return (
            dynamic_samples(shell, DynamicFamily::BatteryCapacity, id, generation),
            dynamic_samples(shell, DynamicFamily::BatteryPower, id, generation),
        );
    }
    if let Some(id) = key.strip_prefix("fan:") {
        let Some(sensors) = store.sensors.as_ref() else {
            return (Vec::new(), Vec::new());
        };
        let Some(fan) = sensors.readings.iter().find(|reading| {
            reading.id() == id
                && reading.quantity() == &taskforest_core::core::sensors::SensorQuantity::FanSpeed
        }) else {
            return (Vec::new(), Vec::new());
        };
        let temperature = sensors.readings.iter().find(|reading| {
            reading.device_id() == fan.device_id()
                && reading.quantity()
                    == &taskforest_core::core::sensors::SensorQuantity::Temperature
        });
        return (
            dynamic_samples(
                shell,
                DynamicFamily::FanRpm,
                fan.id(),
                fan.device_generation().get(),
            ),
            temperature.map_or_else(Vec::new, |reading| {
                dynamic_samples(
                    shell,
                    DynamicFamily::FanTemperature,
                    reading.id(),
                    reading.device_generation().get(),
                )
            }),
        );
    }
    (Vec::new(), Vec::new())
}

/// Correlated swap-usage percentage series (the memory page's swap
/// headline lane).
pub(super) fn swap_series(shell: &ShellApp) -> Vec<f32> {
    let history = shell.history.store().system_history.swap_usage();
    f32_samples(&history.samples())
}

/// Per-logical-core utilization series (the CPU page's per-core grid).
pub(super) fn per_core_series(shell: &ShellApp) -> Vec<Vec<f32>> {
    shell
        .history
        .store()
        .system_history
        .cpu_core_usage()
        .iter()
        .map(|history| f32_samples(&history.samples()))
        .collect()
}

/// One GPU engine lane: display name, current-text readout, and the
/// generation-scoped utilization series.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuEngineLaneView {
    pub name: String,
    pub current: String,
    pub series: Vec<f32>,
}

/// Keep the GPU engine card inventory stable across a transient refresh. The
/// old GPUI engine grid uses the union of the visible snapshot, the
/// generation-scoped history and an accepted request payload; sorting the
/// identity set makes both hosts deterministic when a provider adds a lane.
fn merge_engine_names(snapshot: &[String], history: &[String], active: &[String]) -> Vec<String> {
    snapshot
        .iter()
        .chain(history)
        .chain(active)
        .filter(|name| !name.trim().is_empty())
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// An accepted request payload is the freshest current readout for the same
/// engine name; when the lane is not active, the snapshot value remains the
/// honest fallback. A non-finite accepted value stays missing rather than
/// silently borrowing an older snapshot value.
fn current_engine_value(
    name: &str,
    snapshot: &[GpuEngine],
    active: &[GpuEngineMetric],
) -> Option<f32> {
    active
        .iter()
        .find(|engine| engine.name == name)
        .map(|engine| engine.utilization_pct)
        .or_else(|| {
            snapshot
                .iter()
                .find(|engine| engine.name == name)
                .map(|engine| engine.usage_pct)
        })
}

/// Per-engine lanes for the selected GPU (GPUI's engine mini-grid
/// source): the union of snapshot, generation-scoped history and accepted
/// request identities, with the request payload winning the current value.
pub(super) fn gpu_engine_series(
    shell: &ShellApp,
    selected: Option<&str>,
    snapshot: Option<&SystemSnapshot>,
) -> Vec<GpuEngineLaneView> {
    let (Some(key), Some(snap)) = (selected, snapshot) else {
        return Vec::new();
    };
    let Some(gpu) = snap
        .gpu
        .iter()
        .find(|gpu| format!("gpu:{}", gpu.device_id) == key)
    else {
        return Vec::new();
    };
    let generation = gpu.device_generation.get();
    let device = DeviceId::new(gpu.device_id.clone());
    let points = matching(
        shell
            .history
            .store()
            .system_history
            .gpu_engine_metrics(&device),
        generation,
    );
    let capability = shell
        .projection()
        .capability_status(&CapabilityId::TELEMETRY_GPU_ENGINES);
    let active_engines: &[GpuEngineMetric] =
        match present_gpu_engine_rows(shell.gpu_engine_rows_state(), &device, capability) {
            GpuEngineRowsPresentation::Active(engines) => engines,
            _ => &[],
        };
    let snapshot_names = gpu
        .engines
        .iter()
        .map(|engine| engine.name.clone())
        .collect::<Vec<_>>();
    let history_names = points.as_ref().map_or_else(Vec::new, |points| {
        points
            .iter()
            .flat_map(|sample| {
                sample
                    .value
                    .as_ref()
                    .into_iter()
                    .flat_map(|point| point.engines.iter().map(|engine| engine.name.clone()))
            })
            .collect::<Vec<_>>()
    });
    let active_names = active_engines
        .iter()
        .map(|engine| engine.name.clone())
        .collect::<Vec<_>>();
    merge_engine_names(&snapshot_names, &history_names, &active_names)
        .into_iter()
        .map(|name| {
            let series = points.as_ref().map_or_else(Vec::new, |points| {
                points
                    .iter()
                    .map(
                        |sample| match (sample.measured_at_ms, sample.value.as_ref()) {
                            (Some(_), Some(point)) => point
                                .engines
                                .iter()
                                .find(|lane| lane.name == name)
                                .map_or(f32::NAN, |lane| lane.utilization_pct),
                            _ => f32::NAN,
                        },
                    )
                    .collect()
            });
            GpuEngineLaneView {
                current: observed_percentage(current_engine_value(
                    &name,
                    &gpu.engines,
                    active_engines,
                )),
                name,
                series,
            }
        })
        .collect()
}

/// Aggregate throughput lane (decimal MB/s) for the selected disk —
/// the summed lane under GPUI's read/write dual headline.
pub(super) fn selected_disk_aggregate_series(
    shell: &ShellApp,
    selected: Option<&str>,
    snapshot: Option<&SystemSnapshot>,
) -> Vec<f32> {
    let (Some(key), Some(snap)) = (selected, snapshot) else {
        return Vec::new();
    };
    let Some(generation) = device_generation(snap, key) else {
        return Vec::new();
    };
    let Some(id) = key.strip_prefix("disk:") else {
        return Vec::new();
    };
    let device = DeviceId::new(id.to_owned());
    matching(
        shell.history.store().system_history.storage_rate(&device),
        generation,
    )
    .map_or_else(Vec::new, |samples| {
        u64_samples(&samples, DECIMAL_BYTES_PER_MEGABYTE)
    })
}

/// GPUI's compact memory lane prefers the aggregate, then dedicated,
/// then shared. A partial pair or zero capacity is not a chartable metric.
pub(super) fn gpu_memory_metric(available: &GpuChartMetricAvailability) -> Option<GpuChartMetric> {
    [
        GpuChartMetric::Memory,
        GpuChartMetric::DedicatedMemory,
        GpuChartMetric::SharedMemory,
    ]
    .into_iter()
    .find(|metric| available.is_available(*metric))
}

impl Session {
    fn selected_gpu(&self) -> Option<&GpuMetrics> {
        let id = self.selected_device.as_deref()?.strip_prefix("gpu:")?;
        self.shell
            .projection()
            .snapshot
            .as_ref()?
            .gpu
            .iter()
            .find(|gpu| gpu.device_id == id)
    }

    /// Selection is owned by the shell. Reconcile on a new projection or
    /// device, not while building views or in per-pixel input handlers.
    pub(super) fn reconcile_gpu_metric(&mut self) {
        let gate = gpu_chart_metric_gate(self.selected_gpu());
        self.shell.reconcile_gpu_chart_metric(&gate);
    }

    /// The same availability gate drives clicks, terminal keys and paint.
    pub fn select_gpu_chart_metric(&mut self, metric: GpuChartMetric) -> bool {
        let gate = gpu_chart_metric_gate(self.selected_gpu());
        self.shell.select_gpu_chart_metric(metric, &gate)
    }

    pub fn cycle_gpu_chart_metric(&mut self) -> bool {
        let gate = gpu_chart_metric_gate(self.selected_gpu());
        self.shell.cycle_gpu_chart_metric(&gate)
    }

    pub(super) fn gpu_charts(&self) -> (Option<GpuChartMetricProjection>, Vec<f32>, Vec<f32>) {
        let history = &self.shell.history;
        let Some(gpu) = self.selected_gpu() else {
            // Never silently fall back to the host aggregate when a
            // selected adapter vanishes.
            let host = if self
                .selected_device
                .as_deref()
                .is_some_and(|key| key.starts_with("gpu:"))
            {
                Vec::new()
            } else {
                trend::window(history, TrendSeries::GpuUsagePercent)
            };
            return (None, host, Vec::new());
        };
        let gate = gpu_chart_metric_gate(Some(gpu));
        let selector = self.shell.gpu_chart_metric_projection(&gate);
        let read = |metric| {
            gpu_chart_metric_history(history, &gpu.device_id, gpu.device_generation.get(), metric)
        };
        let headline = if gate.availability.is_available(selector.selected) {
            read(selector.selected)
        } else {
            Vec::new()
        };
        let memory = gpu_memory_metric(&gate.availability).map_or_else(Vec::new, read);
        (Some(selector), headline, memory)
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_series_tests.rs"]
mod tests;
