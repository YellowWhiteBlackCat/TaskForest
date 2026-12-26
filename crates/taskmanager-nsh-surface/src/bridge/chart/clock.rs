//! Actual sampling instants of the selected chart, never clock estimates.
use taskforest_core::core::{metrics::MetricSample, time::LocalTimeRulesObservation};
use taskmanager_shell::presentation::{MISSING_VALUE, cpu_time_compact, local_timestamp};
use taskmanager_telemetry_store::live_graph::{ChartSeriesQuery, MetricSeries};

use super::super::devices::matching;
use super::{ChartKind, ChartTarget, Session};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ChartClock {
    times: Vec<Option<u64>>,
    rules: Option<LocalTimeRulesObservation>,
}

impl ChartClock {
    pub(super) fn measured(points: &[MetricSample], rules: &LocalTimeRulesObservation) -> Self {
        Self {
            times: points.iter().map(MetricSample::measured_at_ms).collect(),
            rules: Some(rules.clone()),
        }
    }

    pub(super) fn measured_time(&self, index: usize) -> Option<String> {
        let stamp = (*self.times.get(index)?)?;
        let rules = self.rules.as_ref()?;
        rules.rules()?;
        let text = local_timestamp(stamp, rules);
        (text != MISSING_VALUE).then_some(text)
    }

    pub(super) fn offset_time(&self, offset: usize) -> Option<String> {
        let index = self.times.len().checked_sub(offset.saturating_add(1))?;
        self.measured_time(index)
    }

    pub(super) fn measured_span(&self) -> Option<String> {
        let mut measured = self.times.iter().flatten().copied();
        let start = measured.next()?;
        let (first, last) =
            measured.fold((start, start), |(min, max), at| (min.min(at), max.max(at)));
        let seconds = last.saturating_sub(first) / 1_000;
        (seconds > 0).then(|| cpu_time_compact(seconds))
    }
}

impl Session {
    pub(super) fn target_points(&self, target: &ChartTarget) -> Vec<MetricSample> {
        if !target.available(self.shell.projection().snapshot.as_ref()) {
            return Vec::new();
        }
        let history = &self.shell.history;
        let query = match target {
            ChartTarget::Cpu => ChartSeriesQuery::host(MetricSeries::CpuUsagePercent),
            ChartTarget::Memory => ChartSeriesQuery::host(MetricSeries::MemoryUsagePercent),
            ChartTarget::Disk(device) => ChartSeriesQuery::device(
                MetricSeries::DiskBytesPerSec,
                &device.id,
                device.generation,
            ),
            ChartTarget::Network(device) => ChartSeriesQuery::device(
                MetricSeries::NetworkBytesPerSec,
                &device.id,
                device.generation,
            ),
            ChartTarget::Gpu(device, metric) => {
                // Same generation and metric as gpu_chart_metric_history.
                let Some(points) = matching(
                    history.store().system_history.gpu_metrics(&device.id),
                    device.generation,
                ) else {
                    return Vec::new();
                };
                return points
                    .iter()
                    .skip(points.len().saturating_sub(history.capacity()))
                    .map(|sample| {
                        let completed = sample.stamp.completed_at_ms();
                        let value = sample.value.as_ref().and_then(|point| metric.value(point));
                        match (sample.measured_at_ms, value) {
                            (Some(at), Some(value)) => MetricSample::measured(value, at, completed),
                            _ => MetricSample::gap(completed),
                        }
                    })
                    .collect();
            }
        };
        history.resolve_series_samples(query).unwrap_or_default()
    }

    pub(in crate::bridge) fn headline_clock(&self) -> ChartClock {
        if self.shell.projection().snapshot.is_none() {
            return ChartClock::default();
        }
        let kind = match self
            .selected_device
            .as_deref()
            .unwrap_or("cpu")
            .split(':')
            .next()
        {
            Some("cpu") => ChartKind::Cpu,
            Some("memory") => ChartKind::Memory,
            Some("disk") => ChartKind::Disk,
            Some("network") => ChartKind::Network,
            Some("gpu") => ChartKind::Gpu,
            _ => return ChartClock::default(),
        };
        self.chart_target(kind)
            .map_or_else(ChartClock::default, |target| {
                ChartClock::measured(&self.target_points(&target), &self.local_time_rules)
            })
    }
}
