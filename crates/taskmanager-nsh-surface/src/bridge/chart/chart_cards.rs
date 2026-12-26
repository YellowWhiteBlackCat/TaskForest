//! The 0.6.2 Performance card inventory projected once for both NSH
//! hosts. Paint and viewport capabilities do not choose a device metric.
use std::borrow::Cow;
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::gpu_chart_metric::{
    GpuChartMetric, GpuChartMetricChoiceState,
};
use taskmanager_shell::presentation::{
    ChartSlots, graph_summary, graph_summary_text, missing_value,
};

use super::{ChartClock, ChartKind, ChartUnit};
use crate::bridge::{SessionStatus, ViewModel};

#[path = "cards/cells.rs"]
mod cells;
pub use cells::{ChartRow, ChartRowText, ChartSample};
pub(crate) use cells::{render_replay_trace, render_trace};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartId {
    Headline,
    Swap,
    DiskActivity,
    BatteryPower,
    FanTemperature,
    GpuMemory,
    CpuCore(usize),
    GpuEngine(usize),
    Detached,
}

impl ChartId {
    #[must_use]
    pub const fn tier(self) -> ChartTier {
        match self {
            Self::Headline | Self::Detached => ChartTier::Headline,
            Self::GpuMemory => ChartTier::Compact,
            Self::CpuCore(_) | Self::GpuEngine(_) => ChartTier::Mini,
            _ => ChartTier::Secondary,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartTier {
    Headline,
    Secondary,
    Compact,
    Mini,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lane {
    Primary,
    Secondary,
    Aggregate,
}

impl Lane {
    pub const ALL: [Self; 3] = [Self::Primary, Self::Secondary, Self::Aggregate];

    #[must_use]
    pub const fn mark(self) -> &'static str {
        match self {
            Self::Primary => "━",
            Self::Secondary => "┄",
            Self::Aggregate => "···",
        }
    }
}

/// A bounded cursor over the actual samples in a chart. `Live` follows the
/// newest observation; a sample index counts from the oldest point, matching
/// the graph's x-axis and the historical TUI cursor contract. Hosts may keep
/// this transient state locally, but the bounds and stepping rules stay in the
/// shared chart owner rather than in a terminal keymap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChartCursor {
    #[default]
    Live,
    Sample(usize),
}

impl ChartCursor {
    /// Resolve a cursor against the current series span. A stale index is
    /// deliberately dropped to live mode instead of being remapped to a new
    /// sample after a refresh or device switch.
    #[must_use]
    pub const fn sample_index(self, span: usize) -> Option<usize> {
        match self {
            Self::Live => None,
            Self::Sample(index) if index < span => Some(index),
            Self::Sample(_) => None,
        }
    }

    /// Resolve a sample index to the backwards offset used by [`Traces`].
    #[must_use]
    pub const fn offset(self, span: usize) -> Option<usize> {
        let Some(index) = self.sample_index(span) else {
            return None;
        };
        Some(span - 1 - index)
    }

    /// Move one measured sample older (`older = true`) or newer. The first
    /// move opens the cursor at the corresponding edge; moving past either
    /// edge clamps rather than wrapping.
    #[must_use]
    pub const fn step(self, span: usize, older: bool) -> Self {
        if span <= 1 {
            return Self::Live;
        }
        let last = span - 1;
        let index = match self {
            Self::Live => {
                if older {
                    last.saturating_sub(1)
                } else {
                    last
                }
            }
            Self::Sample(index) => {
                let clamped = if index > last { last } else { index };
                if older {
                    clamped.saturating_sub(1)
                } else {
                    let next = clamped.saturating_add(1);
                    if next > last { last } else { next }
                }
            }
        };
        Self::Sample(index)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Traces<'a> {
    pub primary: &'a [f32],
    pub secondary: &'a [f32],
    pub aggregate: &'a [f32],
}

impl<'a> Traces<'a> {
    #[must_use]
    pub const fn single(samples: &'a [f32]) -> Self {
        Self {
            primary: samples,
            secondary: &[],
            aggregate: &[],
        }
    }

    #[must_use]
    pub const fn lane(self, lane: Lane) -> &'a [f32] {
        match lane {
            Lane::Primary => self.primary,
            Lane::Secondary => self.secondary,
            Lane::Aggregate => self.aggregate,
        }
    }

    #[must_use]
    pub fn span(self) -> usize {
        self.primary
            .len()
            .max(self.secondary.len())
            .max(self.aggregate.len())
    }

    #[must_use]
    pub fn at(self, offset: usize) -> [Option<f32>; 3] {
        Lane::ALL.map(|lane| {
            let samples = self.lane(lane);
            let index = samples.len().checked_sub(offset.saturating_add(1))?;
            samples
                .get(index)
                .copied()
                .filter(|sample| sample.is_finite())
        })
    }

    #[must_use]
    pub fn offset_at(self, x: f32, width: f32, capacity: usize) -> Option<usize> {
        let span = self.span();
        let index = ChartSlots::new(span, capacity, width).index_at(x)?;
        Some(span - 1 - index)
    }

    #[must_use]
    pub fn status_key(self) -> Option<&'static str> {
        let finite = self
            .primary
            .iter()
            .chain(self.secondary)
            .chain(self.aggregate)
            .filter(|sample| sample.is_finite())
            .take(2)
            .count();
        match finite {
            0 if self.span() > 0 => Some("dashboard.unavailable"),
            0 | 1 => Some("common.collecting_telemetry"),
            _ => None,
        }
    }
}

pub struct ChartCard<'a> {
    pub id: ChartId,
    pub title: Cow<'a, str>,
    pub traces: Traces<'a>,
    pub unit: ChartUnit,
    pub peak: f32,
    pub capacity: usize,
    pub accent: Option<ChartKind>,
    labels: Option<(&'static str, &'static str)>,
    available: bool,
    clock: Option<&'a ChartClock>,
    units: UnitPreferences,
}

impl<'a> ChartCard<'a> {
    fn single(
        vm: &'a ViewModel,
        id: ChartId,
        title: Cow<'a, str>,
        samples: &'a [f32],
        unit: ChartUnit,
        accent: Option<ChartKind>,
    ) -> Self {
        Self {
            id,
            title,
            traces: Traces::single(samples),
            unit,
            peak: unit.peak(samples),
            capacity: vm.chart_capacity,
            accent,
            labels: None,
            available: vm.status != SessionStatus::Failed,
            clock: (id == ChartId::Headline).then_some(&vm.headline_clock),
            units: vm.chart_units,
        }
    }

    /// The vertical domain `[low, high]` this card's drawn window maps onto.
    ///
    /// A percentage is the one unit with a declared full scale (`0..100`), and
    /// a window that has not yet filled the frame's capacity is normally a
    /// small slice of it: a core idling in the teens would draw as a flat line
    /// pinned to the baseline no matter how much it moves. Such a window is
    /// therefore scaled to its own observed range with a 15% margin, so its
    /// variation fills the plot, and the lower bound never drops below zero
    /// for a non-negative window. Once the history fills the frame the
    /// declared scale takes over, so a settled chart reads against a stable,
    /// comparable axis. Every other unit already scales to its own window
    /// (`ChartUnit::peak`) or to a ceiling the user declared (a network link
    /// speed), and those ceilings are never overridden. Provider gaps are
    /// ignored, and a window without two distinct finite observations keeps
    /// the declared scale instead of inventing amplitude.
    ///
    /// This is the single owner of the card's y-domain: the desktop canvas,
    /// the SVG export and the terminal cells all consume it, so a hover
    /// marker, an exported curve and a cell glyph can never disagree about
    /// where a sample sits vertically.
    #[must_use]
    pub fn axis(&self) -> [f32; 2] {
        let declared = if self.peak.is_finite() && self.peak > 0.0 {
            self.peak
        } else {
            1.0
        };
        if self.unit == ChartUnit::Percent
            && self.traces.span() >= 2
            && self.traces.span() < self.capacity
        {
            let mut low = f32::INFINITY;
            let mut high = f32::NEG_INFINITY;
            for lane in [
                self.traces.primary,
                self.traces.secondary,
                self.traces.aggregate,
            ] {
                for &sample in lane {
                    if sample.is_finite() {
                        low = low.min(sample);
                        high = high.max(sample);
                    }
                }
            }
            let variation = high - low;
            if low.is_finite() && high.is_finite() && variation > 0.0 {
                let margin = variation * 0.15;
                let axis_low = if low >= 0.0 {
                    (low - margin).max(0.0)
                } else {
                    low - margin
                };
                let axis_high = high + margin;
                if axis_low.is_finite() && axis_high.is_finite() && axis_high > axis_low {
                    return [axis_low, axis_high];
                }
            }
        }
        [0.0, declared]
    }

    /// The card's current value alone, without the window summary. A compact
    /// cell shows this beside its proportion bar: the reader wants "how busy
    /// is this core now", not a six-fact sentence.
    #[must_use]
    pub fn current_value(&self) -> String {
        if !self.available {
            return missing_value().to_owned();
        }
        match self.traces.at(0)[0] {
            Some(value) => self.format_value(Some(value)),
            None => missing_value().to_owned(),
        }
    }

    /// The newest observed share of the card's scale, as a fraction.
    ///
    /// A percentage is measured against its own full scale (100%), never
    /// against the window peak: scaling to the peak would paint a quiet core
    /// as full merely because it was the busiest sample in its own short
    /// window. Other units fall back to the window peak, which is the only
    /// scale they declare. A card without an observation has no share: the
    /// caller draws no bar rather than an empty one.
    #[must_use]
    pub fn utilization_share(&self) -> Option<f32> {
        if !self.available {
            return None;
        }
        let newest = self.traces.at(0)[0]?;
        if !newest.is_finite() {
            return None;
        }
        let full_scale = match self.unit {
            ChartUnit::Percent => 100.0,
            _ => self.peak,
        };
        if full_scale <= 0.0 {
            return None;
        }
        Some((newest / full_scale).clamp(0.0, 1.0))
    }

    #[must_use]
    pub fn status_key(&self) -> Option<&'static str> {
        if self.available {
            self.traces.status_key()
        } else {
            Some("dashboard.unavailable")
        }
    }

    #[must_use]
    pub fn format_value(&self, value: Option<f32>) -> String {
        value.map_or_else(missing_value, |sample| self.unit.format(sample, self.units))
    }

    #[must_use]
    pub fn is_dual(&self) -> bool {
        self.labels.is_some()
    }

    #[must_use]
    pub fn lane_label(&self, lane: Lane) -> &str {
        match (self.labels, lane) {
            (Some((first, _)), Lane::Primary) => t(first),
            (Some((_, second)), Lane::Secondary) => t(second),
            _ => &self.title,
        }
    }

    /// Elapsed window of actual observations, not configured capacity × tick.
    #[must_use]
    pub fn measured_span(&self) -> Option<String> {
        self.clock.and_then(ChartClock::measured_span)
    }

    /// Label an actual sample for a shared cursor/readout. The label comes
    /// only from the provider's measured timestamp; gaps and estimated
    /// completion times stay unlabeled.
    #[must_use]
    pub fn sample_label(&self, offset: usize) -> Option<String> {
        self.clock.and_then(|clock| clock.offset_time(offset))
    }

    #[must_use]
    pub fn readout(&self, hover: Option<usize>) -> String {
        let dual_readout = |[first, second, aggregate]: [Option<f32>; 3]| {
            format!(
                "{} {} {}   {} {} {}   {} ∑ {}",
                Lane::Primary.mark(),
                self.lane_label(Lane::Primary),
                self.format_value(first),
                Lane::Secondary.mark(),
                self.lane_label(Lane::Secondary),
                self.format_value(second),
                Lane::Aggregate.mark(),
                self.format_value(aggregate)
            )
        };
        let text = if self.is_dual() && hover.is_none() {
            graph_summary(self.traces.aggregate).map_or_else(
                || dual_readout(self.traces.at(0)),
                |summary| {
                    graph_summary_text(&summary, None, "  ·  ", |value| {
                        self.format_value(Some(value))
                    })
                },
            )
        } else {
            let [first, second, aggregate] = self.traces.at(hover.unwrap_or(0));
            if self.is_dual() {
                dual_readout([first, second, aggregate])
            } else if hover.is_some() {
                self.format_value(first)
            } else {
                graph_summary(self.traces.primary).map_or_else(missing_value, |summary| {
                    graph_summary_text(&summary, None, "  ·  ", |value| {
                        self.format_value(Some(value))
                    })
                })
            }
        };
        match hover {
            None => {
                if let Some(span) = self.measured_span() {
                    return format!("{text}  ·  {span}");
                }
            }
            Some(offset)
                if self
                    .traces
                    .at(offset)
                    .into_iter()
                    .any(|value| value.is_some()) =>
            {
                if let Some(instant) = self.clock.and_then(|clock| clock.offset_time(offset)) {
                    return format!("{instant}  ·  {text}");
                }
            }
            _ => {}
        }
        text
    }
}

/// Keep the detail owner's authoritative identity when a device disappears.
#[must_use]
pub fn selected_family(vm: &ViewModel) -> &str {
    vm.perf_detail
        .as_ref()
        .and_then(|d| d.key.split(':').next())
        .unwrap_or_default()
}

#[derive(Clone, Copy)]
pub struct PerformanceCharts<'a> {
    vm: &'a ViewModel,
}

impl<'a> PerformanceCharts<'a> {
    #[must_use]
    pub const fn new(vm: &'a ViewModel) -> Self {
        Self { vm }
    }

    /// GPU engines precede the flat memory strip; CPU cores follow logical
    /// index order. Shorter viewports cut or page the same sequence.
    #[must_use]
    pub fn ids(self) -> Vec<ChartId> {
        use ChartId::*;
        let mut ids = vec![Headline];
        match selected_family(self.vm) {
            "cpu" => ids.extend((0..self.vm.per_core_series.len()).map(CpuCore)),
            "memory" => ids.push(Swap),
            "gpu" => {
                ids.extend((0..self.vm.gpu_engine_series.len()).map(GpuEngine));
                ids.push(GpuMemory);
            }
            "disk" => ids.push(DiskActivity),
            "battery" => ids.push(BatteryPower),
            "fan" => ids.push(FanTemperature),
            _ => {}
        }
        ids.retain(|id| self.card(*id).is_some());
        ids
    }

    #[must_use]
    pub fn detach_kind(self) -> Option<ChartKind> {
        match selected_family(self.vm) {
            "cpu" => Some(ChartKind::Cpu),
            "memory" => Some(ChartKind::Memory),
            "gpu" => Some(ChartKind::Gpu),
            "disk" => Some(ChartKind::Disk),
            "network" => Some(ChartKind::Network),
            _ => None,
        }
    }

    #[must_use]
    pub fn card(self, id: ChartId) -> Option<ChartCard<'a>> {
        use ChartId::*;
        let vm = self.vm;
        let family = selected_family(vm);
        let single = |samples: &'a [f32], key, unit, tone| {
            ChartCard::single(vm, id, Cow::Borrowed(t(key)), samples, unit, tone)
        };
        match id {
            Headline => Some(self.headline()),
            Swap if family == "memory" && vm.has_swap => Some(single(
                &vm.swap_series,
                "mem.swap",
                ChartUnit::Percent,
                Some(ChartKind::Memory),
            )),
            DiskActivity if family == "disk" => Some(single(
                &vm.disk_series,
                "disk.active_time",
                ChartUnit::Percent,
                Some(ChartKind::Disk),
            )),
            BatteryPower if family == "battery" && !vm.battery_power_series.is_empty() => {
                Some(single(
                    &vm.battery_power_series,
                    "battery.power_graph",
                    ChartUnit::Watts,
                    None,
                ))
            }
            FanTemperature if family == "fan" && !vm.fan_temperature_series.is_empty() => {
                Some(single(
                    &vm.fan_temperature_series,
                    "fan.temperature_graph",
                    ChartUnit::Celsius,
                    None,
                ))
            }
            GpuMemory if family == "gpu" && !vm.gpu_memory_series.is_empty() => Some(single(
                &vm.gpu_memory_series,
                "gpu.graph_memory",
                ChartUnit::Percent,
                Some(ChartKind::Gpu),
            )),
            CpuCore(index) if family == "cpu" => {
                let samples = vm.per_core_series.get(index)?;
                let title = vm
                    .perf_detail
                    .as_ref()
                    .and_then(|d| d.core_labels.get(index))
                    .map_or_else(|| format!("C{}", index + 1), Clone::clone);
                Some(ChartCard::single(
                    vm,
                    id,
                    Cow::Owned(title),
                    samples,
                    ChartUnit::Percent,
                    Some(ChartKind::Cpu),
                ))
            }
            GpuEngine(index) if family == "gpu" => {
                let lane = vm.gpu_engine_series.get(index)?;
                let title = Cow::Owned(format!("{}  {}", lane.name, lane.current));
                Some(ChartCard::single(
                    vm,
                    id,
                    title,
                    &lane.series,
                    ChartUnit::Percent,
                    Some(ChartKind::Gpu),
                ))
            }
            Detached => {
                let dialog = vm.chart_dialog.as_ref()?;
                let mut card = ChartCard::single(
                    vm,
                    id,
                    Cow::Borrowed(&dialog.title),
                    &dialog.series,
                    dialog.unit,
                    Some(dialog.kind),
                );
                card.peak = dialog.peak;
                card.available = dialog.target_available;
                card.clock = Some(&dialog.clock);
                Some(card)
            }
            _ => None,
        }
    }

    fn headline(self) -> ChartCard<'a> {
        let vm = self.vm;
        let id = ChartId::Headline;
        let single = |samples: &'a [f32], title, unit, tone| {
            ChartCard::single(vm, id, Cow::Borrowed(t(title)), samples, unit, tone)
        };
        let dual = |title, traces, unit, peak, accent, labels| ChartCard {
            id,
            title: Cow::Borrowed(t(title)),
            traces,
            unit,
            peak,
            capacity: vm.chart_capacity,
            accent,
            labels: Some(labels),
            available: true,
            clock: Some(&vm.headline_clock),
            units: vm.chart_units,
        };
        match selected_family(vm) {
            "cpu" => single(
                &vm.cpu_series,
                "common.utilization",
                ChartUnit::Percent,
                Some(ChartKind::Cpu),
            ),
            "memory" => single(
                &vm.mem_series,
                "mem.usage_rate",
                ChartUnit::Percent,
                Some(ChartKind::Memory),
            ),
            "gpu" => {
                let metric = vm
                    .gpu_metric
                    .map_or(GpuChartMetric::Utilization, |p| p.selected);
                let mut card = single(
                    &vm.gpu_series,
                    metric.label_key(),
                    ChartUnit::gpu(metric),
                    Some(ChartKind::Gpu),
                );
                card.available = vm.gpu_metric.is_some_and(|selector| {
                    !selector.choices.iter().any(|choice| {
                        choice.state == GpuChartMetricChoiceState::SelectedUnavailable
                    })
                });
                card
            }
            "disk" => dual(
                "disk.throughput",
                Traces {
                    primary: &vm.disk_read_series,
                    secondary: &vm.disk_write_series,
                    aggregate: &vm.disk_aggregate_series,
                },
                ChartUnit::MegabytesPerSecond(QuantityFamily::Drive),
                vm.disk_lane_peak,
                Some(ChartKind::Disk),
                ("disk.read", "disk.write"),
            ),
            "network" => dual(
                "net.throughput",
                Traces {
                    primary: &vm.net_rx_series,
                    secondary: &vm.net_tx_series,
                    aggregate: &vm.net_series,
                },
                ChartUnit::MegabytesPerSecond(QuantityFamily::Network),
                vm.net_lane_peak,
                Some(ChartKind::Network),
                ("net.receive", "net.send"),
            ),
            "battery" => single(
                &vm.battery_series,
                "common.battery",
                ChartUnit::Percent,
                None,
            ),
            "fan" => single(&vm.fan_series, "common.fan", ChartUnit::Rpm, None),
            _ => {
                let mut card = single(&[], "common.cpu", ChartUnit::Percent, None);
                card.available = vm.status == SessionStatus::Waiting;
                if !card.available {
                    card.title = Cow::Borrowed(t("empty.unavailable_title"));
                }
                card
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/bridge_chart_cards_tests.rs"]
mod tests;
