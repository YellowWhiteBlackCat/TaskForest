//! The main plot, its companion and a detached window share one renderer.
//! Pointer position is local to each canvas: it never republishes a full
//! model or points at a different window's current sample.

use nsh_base::theme;
use nsh_core::MouseEvent;
use nsh_core::prelude::*;
use taskforest_core::core::units::QuantityFamily;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{ChartKind, ChartUnit, ViewModel};
use taskmanager_shell::presentation::{graph_summary, graph_summary_text, missing_value};

use super::paint::Traces;
use super::selected_kind;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Slot {
    Headline,
    Companion,
    Detached,
}

pub(super) struct Plot<'a> {
    pub(super) traces: Traces<'a>,
    pub(super) unit: ChartUnit,
    peak: f32,
    lanes: Option<(&'static str, &'static str)>,
    pub(super) label: &'static str,
}

impl<'a> Plot<'a> {
    fn single(samples: &'a [f32], unit: ChartUnit, label: &'static str) -> Self {
        Self {
            traces: Traces::single(samples),
            unit,
            peak: unit.peak(samples),
            lanes: None,
            label,
        }
    }

    fn headline(vm: &'a ViewModel) -> Option<Self> {
        match selected_kind(vm) {
            "cpu" => Some(Self::single(
                &vm.cpu_series,
                ChartUnit::Percent,
                "common.cpu",
            )),
            "memory" => Some(Self::single(
                &vm.mem_series,
                ChartUnit::Percent,
                "common.memory",
            )),
            "gpu" => {
                let metric = vm.gpu_metric?.selected;
                Some(Self::single(
                    &vm.gpu_series,
                    ChartUnit::gpu(metric),
                    metric.label_key(),
                ))
            }
            "disk" => Some(Self {
                traces: Traces {
                    primary: &vm.disk_read_series,
                    secondary: &vm.disk_write_series,
                    aggregate: &vm.disk_aggregate_series,
                },
                unit: ChartUnit::MegabytesPerSecond(QuantityFamily::Drive),
                peak: vm.disk_lane_peak,
                lanes: Some(("disk.read", "disk.write")),
                label: "common.disk",
            }),
            "network" => Some(Self {
                traces: Traces {
                    primary: &vm.net_rx_series,
                    secondary: &vm.net_tx_series,
                    aggregate: &vm.net_series,
                },
                unit: ChartUnit::MegabytesPerSecond(QuantityFamily::Network),
                peak: vm.net_lane_peak,
                lanes: Some(("net.receive", "net.send")),
                label: "common.network",
            }),
            "battery" => Some(Self::single(
                &vm.battery_series,
                ChartUnit::Percent,
                "common.battery",
            )),
            "fan" => Some(Self::single(&vm.fan_series, ChartUnit::Rpm, "common.fan")),
            _ => None,
        }
    }

    fn companion(vm: &'a ViewModel) -> Option<Self> {
        let plot = match selected_kind(vm) {
            "memory" if vm.has_swap => {
                Self::single(&vm.swap_series, ChartUnit::Percent, "mem.swap")
            }
            "gpu" => Self::single(
                &vm.gpu_memory_series,
                ChartUnit::Percent,
                "gpu.graph_memory",
            ),
            "disk" => Self::single(&vm.disk_series, ChartUnit::Percent, "disk.active_time"),
            "battery" => Self::single(
                &vm.battery_power_series,
                ChartUnit::Watts,
                "battery.power_graph",
            ),
            "fan" => Self::single(
                &vm.fan_temperature_series,
                ChartUnit::Celsius,
                "fan.temperature_graph",
            ),
            _ => return None,
        };
        (!plot.traces.primary.is_empty()).then_some(plot)
    }

    pub(super) fn readout(&self, vm: &ViewModel, slot: Slot, offset: Option<usize>) -> String {
        let format = |value| self.unit.format(value, vm.chart_units);
        let field = |value: Option<f32>| value.map_or_else(missing_value, format);
        let [primary, secondary, aggregate] = self.traces.at(offset.unwrap_or(0));
        if let Some((first, second)) = self.lanes {
            return format!(
                "━ {} {}   ┄ {} {}   ··· ∑ {}",
                t(first),
                field(primary),
                t(second),
                field(secondary),
                field(aggregate)
            );
        }
        if let Some(offset) = offset {
            let value = field(primary);
            if slot == Slot::Detached
                && primary.is_some()
                && let Some(index) = self
                    .traces
                    .primary
                    .len()
                    .checked_sub(offset.saturating_add(1))
                && let Some(instant) = vm
                    .chart_dialog
                    .as_ref()
                    .and_then(|info| info.measured_time(index))
            {
                return format!("{instant}  ·  {value}");
            }
            return value;
        }
        graph_summary(self.traces.primary).map_or_else(missing_value, |summary| {
            graph_summary_text(&summary, None, "  ·  ", format)
        })
    }
}

impl Slot {
    pub(super) fn plot(self, vm: &ViewModel) -> Option<Plot<'_>> {
        match self {
            Self::Headline => Plot::headline(vm),
            Self::Companion => Plot::companion(vm),
            Self::Detached => {
                let dialog = vm.chart_dialog.as_ref()?;
                Some(Plot {
                    traces: Traces::single(&dialog.series),
                    unit: dialog.unit,
                    peak: dialog.peak,
                    lanes: None,
                    label: "",
                })
            }
        }
    }

    fn status_key(self, vm: &ViewModel) -> Option<&'static str> {
        use taskmanager_nsh_surface::bridge::SessionStatus;
        use taskmanager_shell::presentation::gpu_chart_metric::GpuChartMetricChoiceState;
        let unavailable = match self {
            Self::Detached => vm
                .chart_dialog
                .as_ref()
                .is_some_and(|info| !info.target_available),
            Self::Headline => vm.gpu_metric.is_some_and(|selector| {
                selector
                    .choices
                    .iter()
                    .any(|choice| choice.state == GpuChartMetricChoiceState::SelectedUnavailable)
            }),
            Self::Companion => false,
        };
        if unavailable || vm.status == SessionStatus::Failed {
            return Some("dashboard.unavailable");
        }
        match self.plot(vm) {
            Some(plot) => plot.traces.status_key(),
            None if vm.status == SessionStatus::Waiting => Some("common.collecting_telemetry"),
            None => Some("dashboard.unavailable"),
        }
    }

    fn color(self, vm: &ViewModel) -> AdaptiveColor {
        let kind = if self == Self::Detached {
            vm.chart_dialog.as_ref().map(|info| info.kind)
        } else {
            super::detachable(vm)
        };
        match kind {
            Some(ChartKind::Memory) => theme().chart_2,
            Some(ChartKind::Gpu) => theme().chart_3,
            Some(ChartKind::Network) => theme().chart_4,
            Some(ChartKind::Disk) => theme().chart_5,
            _ => theme().chart_1,
        }
    }
}

pub(super) fn plot_view(
    model: Signal<ViewModel>,
    slot: Slot,
    with_summary: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let frame = signal((0.0_f32, 0.0_f32));
    let pointer = signal(None::<f32>);
    let summary = computed(with_summary);
    let status = computed(move || model.with(|vm| slot.status_key(vm)));
    // Only a change of sample repaints. Re-resolve a stationary pointer
    // after a resize, a capacity change or a new sample.
    let hover = computed(move || {
        let x = pointer.get()?;
        let width = frame.get().0;
        model.with(|vm| slot.plot(vm)?.traces.offset_at(x, width, vm.chart_capacity))
    });
    let readout = move || {
        model.with(|vm| {
            slot.plot(vm)
                .map_or_else(missing_value, |plot| plot.readout(vm, slot, hover.get()))
        })
    };
    view()
        .relative()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .w_full()
        .child(
            canvas(move || {
                let (width, height) = frame.get();
                model.with(|vm| {
                    slot.plot(vm).map_or_else(Painter::new, |plot| {
                        plot.traces
                            .draw(plot.peak, width, height, vm.chart_capacity, hover.get())
                    })
                })
            })
            .test_id(match slot {
                Slot::Headline => "nsh-chart-headline",
                Slot::Companion => "nsh-chart-companion",
                Slot::Detached => "nsh-chart-detached",
            })
            .flex_1()
            .w_full()
            .min_h_0()
            .min_w_0()
            .bg(move || theme().card)
            .text_color(move || model.with(|vm| slot.color(vm)))
            .on_layout(move |bounds: &Bounds<Points>| {
                frame.set((bounds.size.width.0, bounds.size.height.0));
            })
            .on_mouse_move(move |event: &MouseEvent| pointer.set(Some(event.position.x.0)))
            .on_mouse_leave(move |_: &MouseEvent| pointer.set(None)),
        )
        .child(when(
            move || status.get().is_some(),
            move || {
                view()
                    .absolute()
                    .inset_0()
                    .pointer_events(PointerEvents::None)
                    .items_center()
                    .justify_center()
                    .child(
                        text(move || status.get().map_or("", t))
                            .text_color(move || theme().muted_foreground),
                    )
            },
        ))
        .child(when(
            move || summary.get(),
            move || {
                scroll()
                    .horizontal()
                    .flex_shrink_0()
                    .min_w_0()
                    .child(text(readout).text_color(move || theme().foreground))
            },
        ))
        // At the floor there is no permanently reserved summary row.
        // An overlay keeps the pointer target stable at the bottom edge.
        .child(when(
            move || !summary.get() && hover.get().is_some(),
            move || {
                view()
                    .absolute()
                    .top_0()
                    .w_full()
                    .min_w_0()
                    .pointer_events(PointerEvents::None)
                    .bg(move || theme().card)
                    .child(text(readout).text_color(move || theme().foreground))
            },
        ))
}
