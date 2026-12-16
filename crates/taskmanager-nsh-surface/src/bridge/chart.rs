//! NSH chart display units and detached-window requests. A request freezes
//! the viewed device and metric, not the samples: each tick re-reads the
//! same bounded, generation-scoped history as the Performance page.

use taskforest_core::core::identity::DeviceId;
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::time::LocalTimeRulesObservation;
use taskforest_core::core::units::{QuantityFamily, UnitPreferences, format_quantity_f64};
use taskmanager_application::i18n::t;
use taskmanager_shell::gpu_chart_metric_gate;
use taskmanager_shell::presentation::gpu_chart_metric::{
    GpuChartMetric, GpuChartMetricUnit, gpu_chart_metric_history,
};
use taskmanager_shell::presentation::{
    fan_rpm, finite_max_floored, gpu_display_identity, local_timestamp, megahertz, missing_value,
    power_w, temperature_c,
};
use taskmanager_telemetry_store::live_graph::{ChartSeriesQuery, MetricSeries};

use super::Session;
use super::devices::{DECIMAL_BYTES_PER_MEGABYTE, device_generation};

/// Units of the series as stored, independent of any host's drawing API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartUnit {
    Percent,
    Watts,
    Celsius,
    Megahertz,
    Rpm,
    MegabytesPerSecond(QuantityFamily),
    BytesPerSecond(QuantityFamily),
}

impl ChartUnit {
    #[must_use]
    pub const fn gpu(metric: GpuChartMetric) -> Self {
        match metric.unit() {
            GpuChartMetricUnit::Percent => Self::Percent,
            GpuChartMetricUnit::Watts => Self::Watts,
            GpuChartMetricUnit::Celsius => Self::Celsius,
            GpuChartMetricUnit::Megahertz => Self::Megahertz,
        }
    }

    /// The preference ladder applies only after converting graph
    /// coordinates back to the family's physical bytes per second.
    #[must_use]
    pub fn format(self, value: f32, units: UnitPreferences) -> String {
        if !value.is_finite() {
            return missing_value();
        }
        match self {
            Self::Percent => precise_percent_text(value),
            Self::Watts => power_w(value),
            Self::Celsius => temperature_c(value),
            Self::Megahertz => megahertz(value),
            Self::Rpm => fan_rpm(value),
            Self::MegabytesPerSecond(family) => format_quantity_f64(
                f64::from(value) * DECIMAL_BYTES_PER_MEGABYTE,
                family,
                true,
                &units,
            ),
            Self::BytesPerSecond(family) => {
                format_quantity_f64(f64::from(value), family, true, &units)
            }
        }
    }

    #[must_use]
    pub fn peak(self, samples: &[f32]) -> f32 {
        match self {
            Self::Percent => 100.0,
            Self::Rpm => finite_max_floored(1000.0, samples),
            _ => finite_max_floored(1.0, samples),
        }
    }
}

/// A Performance headline that can be detached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartKind {
    Cpu,
    Memory,
    Gpu,
    Network,
    Disk,
}

/// A read-only view of one chart. Device throughput stays in bytes/s;
/// activity percentage is a separate, embedded disk chart.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartDialogInfo {
    pub kind: ChartKind,
    pub title: String,
    pub series: Vec<f32>,
    pub peak: f32,
    pub unit: ChartUnit,
    /// False when the bound generation vanished or its metric became
    /// unavailable; an empty window then does not mean "still collecting".
    pub target_available: bool,
    measured_at_ms: Vec<Option<u64>>,
    local_time_rules: LocalTimeRulesObservation,
}

impl ChartDialogInfo {
    /// Only an actual observation can supply a hover timestamp. Never label
    /// a completion time, index or elapsed estimate as the measured instant.
    #[must_use]
    pub fn measured_time(&self, index: usize) -> Option<String> {
        let stamp = (*self.measured_at_ms.get(index)?)?;
        self.local_time_rules.rules()?;
        Some(local_timestamp(stamp, &self.local_time_rules))
    }
}

/// Device incarnation tracked by the one open native window.
pub(super) struct BoundDevice {
    key: String,
    id: DeviceId,
    generation: u64,
    title: String,
}

pub(super) enum ChartTarget {
    Cpu,
    Memory,
    Gpu(BoundDevice, GpuChartMetric),
    Network(BoundDevice),
    Disk(BoundDevice),
}

impl BoundDevice {
    fn matches(&self, snapshot: Option<&SystemSnapshot>) -> bool {
        snapshot.and_then(|snap| device_generation(snap, &self.key)) == Some(self.generation)
    }
}

impl Session {
    /// The existing window must be returned before another chart can
    /// detach. A stale click cannot claim a different kind of device.
    pub fn open_chart(&mut self, kind: ChartKind) {
        if self.chart.is_none() {
            self.chart = self.chart_target(kind);
        }
    }

    pub fn close_chart(&mut self) {
        self.chart = None;
    }

    fn chart_target(&self, kind: ChartKind) -> Option<ChartTarget> {
        match kind {
            ChartKind::Cpu => return Some(ChartTarget::Cpu),
            ChartKind::Memory => return Some(ChartTarget::Memory),
            ChartKind::Disk | ChartKind::Network | ChartKind::Gpu => {}
        }
        let snapshot = self.shell.projection().snapshot.as_ref()?;
        let key = self.selected_device.as_deref()?;
        let (family, id) = key.split_once(':')?;
        let generation = device_generation(snapshot, key).filter(|generation| *generation != 0)?;
        let bind = |title: &str| BoundDevice {
            key: key.to_owned(),
            id: DeviceId::new(id),
            generation,
            title: if title.trim().is_empty() { id } else { title }.to_owned(),
        };
        match (kind, family) {
            (ChartKind::Disk, "disk") => {
                let disk = snapshot.disks.iter().find(|disk| disk.device_id == id)?;
                Some(ChartTarget::Disk(bind(&disk.name)))
            }
            (ChartKind::Network, "network") => {
                let adapter = snapshot
                    .networks
                    .iter()
                    .find(|net| net.device_id.as_ref() == id)?;
                Some(ChartTarget::Network(bind(&adapter.interface_name)))
            }
            (ChartKind::Gpu, "gpu") => {
                let gpu = snapshot.gpu.iter().find(|gpu| gpu.device_id == id)?;
                let title = gpu_display_identity(gpu).headline.unwrap_or(id);
                Some(ChartTarget::Gpu(
                    bind(title),
                    self.shell.gpu_chart_metric_selected(),
                ))
            }
            _ => None,
        }
    }

    pub(super) fn chart_dialog(&self) -> Option<ChartDialogInfo> {
        let target = self.chart.as_ref()?;
        let snapshot = self.shell.projection().snapshot.as_ref();
        let history = &self.shell.history;
        let target_available = match target {
            ChartTarget::Cpu | ChartTarget::Memory => true,
            ChartTarget::Disk(device) | ChartTarget::Network(device) => device.matches(snapshot),
            ChartTarget::Gpu(device, metric) => {
                let gpu = snapshot.and_then(|snap| {
                    snap.gpu
                        .iter()
                        .find(|gpu| gpu.device_id == device.id.as_str())
                });
                let gate = gpu_chart_metric_gate(gpu);
                gate.generation == device.generation && gate.availability.is_available(*metric)
            }
        };
        let mut measured_at_ms = Vec::new();
        let mut samples = |query| {
            let points = history.resolve_series_samples(query).unwrap_or_default();
            measured_at_ms = points.iter().map(|point| point.measured_at_ms()).collect();
            points
                .iter()
                .map(|point| point.value().unwrap_or(f32::NAN))
                .collect::<Vec<_>>()
        };
        let (kind, title, unit, series) = match target {
            ChartTarget::Cpu => (
                ChartKind::Cpu,
                t("common.cpu").to_owned(),
                ChartUnit::Percent,
                samples(ChartSeriesQuery::host(MetricSeries::CpuUsagePercent)),
            ),
            ChartTarget::Memory => (
                ChartKind::Memory,
                t("common.memory").to_owned(),
                ChartUnit::Percent,
                samples(ChartSeriesQuery::host(MetricSeries::MemoryUsagePercent)),
            ),
            ChartTarget::Gpu(device, metric) => (
                ChartKind::Gpu,
                format!("{} · {}", device.title, t(metric.label_key())),
                ChartUnit::gpu(*metric),
                if target_available {
                    gpu_chart_metric_history(
                        history,
                        device.id.as_str(),
                        device.generation,
                        *metric,
                    )
                } else {
                    Vec::new()
                },
            ),
            ChartTarget::Network(device) | ChartTarget::Disk(device) => {
                let (kind, metric, family) = match target {
                    ChartTarget::Disk(_) => (
                        ChartKind::Disk,
                        MetricSeries::DiskBytesPerSec,
                        QuantityFamily::Drive,
                    ),
                    _ => (
                        ChartKind::Network,
                        MetricSeries::NetworkBytesPerSec,
                        QuantityFamily::Network,
                    ),
                };
                let series = if target_available {
                    samples(ChartSeriesQuery::device(
                        metric,
                        &device.id,
                        device.generation,
                    ))
                } else {
                    Vec::new()
                };
                (
                    kind,
                    device.title.clone(),
                    ChartUnit::BytesPerSecond(family),
                    series,
                )
            }
        };
        Some(ChartDialogInfo {
            kind,
            title,
            unit,
            peak: unit.peak(&series),
            target_available,
            series,
            measured_at_ms,
            local_time_rules: self.local_time_rules.clone(),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_charts_tests.rs"]
mod tests;
