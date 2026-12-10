//! Performance charts and the detached chart window of the NSH root.
//!
//! Selecting a chart opens a real separate OS window through the NSH
//! `window()` element (the GPUI host backend owns its native chrome),
//! mirroring GPUI's detached chart windows: same engine, same signals,
//! one series presented large. The Performance page itself is the
//! single selected-device page (GPUI parity): headline chart(s) for
//! the sidebar-selected device only, secondary lanes/panels under it,
//! and the pinned detail rail at the right. Closing the OS window clears the
//! bridge chart state through `on_open_change`.

use nsh_base::theme;
use nsh_core::MouseEvent;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::missing_value;

use super::publish;
use super::sidebar::device_sidebar;
use crate::bridge::{
    ChartKind, HoverTexts, PageKind, PerfDetailView, ProcRow, SharedSession, ViewModel,
    borrow_session,
};

fn hover_readout(model: &ViewModel, kind: ChartKind) -> Option<&str> {
    let texts = model.hover_texts.as_ref()?;
    Some(match kind {
        ChartKind::Cpu => texts.cpu.as_str(),
        ChartKind::Memory => texts.memory.as_str(),
        ChartKind::Gpu => texts.gpu.as_str(),
        ChartKind::Network => texts.network.as_str(),
        ChartKind::Disk => texts.disk.as_str(),
    })
}

fn chart_button(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
    label_key: &'static str,
    kind: ChartKind,
) -> impl IntoElement {
    nsh_base::button()
        .on_press(move || {
            {
                let mut guard = borrow_session(&bar_session);
                guard.open_chart(kind);
            }
            publish(&bar_session, bar_model, bar_rows, bar_search);
        })
        .child(text(t(label_key)).text_color(move || theme().foreground))
}

/// One performance chart's bindings: its label, peak and series
/// projections, visibility predicate, stroke color, and hover readout.
struct ChartSpec {
    label_key: &'static str,
    peak: fn(&ViewModel) -> f32,
    series: fn(&ViewModel) -> &Vec<f32>,
    visible: fn(&ViewModel) -> bool,
    stroke: fn() -> nsh_core::element::AdaptiveColor,
    /// Hover readout selector (lane blocks read their own lane text).
    readout: fn(&HoverTexts) -> &str,
    /// Detached-chart kind when the label opens a window; lane blocks
    /// share their family's main series dialog, so they carry `None`
    /// and render as a plain label.
    dialog: Option<ChartKind>,
}

fn chart_block(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
    spec: ChartSpec,
) -> impl IntoElement {
    let ChartSpec {
        label_key,
        peak,
        series,
        visible,
        stroke,
        readout,
        dialog,
    } = spec;
    let chart_model = bar_model;
    when(move || visible(&chart_model.get()), {
        let block_session = bar_session.clone();
        let block_model = bar_model;
        let block_rows = bar_rows;
        let block_search = bar_search;
        move || {
            let heading: AnyElement = match dialog {
                Some(dialog_kind) => chart_button(
                    block_session.clone(),
                    block_model,
                    block_rows,
                    block_search,
                    label_key,
                    dialog_kind,
                )
                .into_element(),
                None => text(t(label_key))
                    .text_color(move || theme().foreground)
                    .into_element(),
            };
            view().flex_col().gap_2().child(heading).child(
                canvas(move || {
                    let bound = chart_model.get();
                    draw_series_with_hover(
                        series(&bound),
                        peak(&bound),
                        CHART_W,
                        CHART_H,
                        bound.chart_hover,
                        bound.hover_texts.as_ref().map(readout),
                    )
                })
                .w(px(CHART_W))
                .h(px(CHART_H))
                .bg(move || theme().card)
                .text_color(stroke)
                .on_mouse_move({
                    let hover_session = block_session.clone();
                    move |event: &MouseEvent| {
                        let len = series(&block_model.get()).len();
                        let index = hover_index(event.position.x.0, CHART_W, len);
                        {
                            let mut guard = borrow_session(&hover_session);
                            guard.set_chart_hover(index);
                        }
                        publish(&hover_session, block_model, block_rows, block_search);
                    }
                })
                .on_mouse_leave({
                    let hover_session = block_session.clone();
                    move |_event: &MouseEvent| {
                        {
                            let mut guard = borrow_session(&hover_session);
                            guard.set_chart_hover(None);
                        }
                        publish(&hover_session, block_model, block_rows, block_search);
                    }
                }),
            )
        }
    })
}

mod dual;
mod mini_grid;
mod paint;
mod window;

pub(super) use window::chart_window;

use dual::{DualSpec, dual_block};
pub(super) use mini_grid::dashboard_charts;
use mini_grid::{
    directory_usage_panel, gpu_engine_rows, gpu_memory_chart, partition_panel, per_core_grid,
    smart_button,
};
use paint::{CHART_H, CHART_W, draw_series_with_hover, hover_index};

/// The selected sidebar device's kind (`cpu` when nothing is
/// selected, mirroring GPUI's default CPU device page).
fn selected_kind(model: &ViewModel) -> &'static str {
    let key = model
        .perf_detail
        .as_ref()
        .map_or("cpu", |detail| detail.key.as_str());
    match key.split(':').next() {
        Some("memory") => "memory",
        Some("disk") => "disk",
        Some("network") => "network",
        Some("gpu") => "gpu",
        Some("battery") => "battery",
        Some("fan") => "fan",
        _ => "cpu",
    }
}

pub(super) fn performance_charts(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    when(move || bar_model.get().page == PageKind::Performance, {
        move || {
            view()
                .flex_row()
                .gap_2()
                .child(device_sidebar(
                    bar_session.clone(),
                    bar_model,
                    bar_rows,
                    bar_search,
                ))
                .child(
                    scroll().flex_1().child(
                        view()
                            .flex_col()
                            .flex_1()
                            .gap_2()
                            .child(chart_block(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                                ChartSpec {
                                    label_key: "common.cpu",
                                    peak: |_| 100.0,
                                    series: |model| &model.cpu_series,
                                    visible: |model| selected_kind(model) == "cpu",
                                    stroke: || theme().chart_1,
                                    readout: |texts| &texts.cpu,
                                    dialog: Some(ChartKind::Cpu),
                                },
                            ))
                            .child(per_core_grid(bar_model))
                            .child(chart_block(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                                ChartSpec {
                                    label_key: "common.memory",
                                    peak: |_| 100.0,
                                    series: |model| &model.mem_series,
                                    visible: |model| selected_kind(model) == "memory",
                                    stroke: || theme().chart_2,
                                    readout: |texts| &texts.memory,
                                    dialog: Some(ChartKind::Memory),
                                },
                            ))
                            .child(chart_block(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                                ChartSpec {
                                    label_key: "mem.swap",
                                    peak: |_| 100.0,
                                    series: |model| &model.swap_series,
                                    visible: |model| {
                                        selected_kind(model) == "memory"
                                            && model.has_swap
                                            && !model.swap_series.is_empty()
                                    },
                                    stroke: || theme().chart_2,
                                    readout: |texts| &texts.swap,
                                    dialog: None,
                                },
                            ))
                            .child(chart_block(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                                ChartSpec {
                                    label_key: "common.gpu",
                                    peak: |_| 100.0,
                                    series: |model| &model.gpu_series,
                                    visible: |model| selected_kind(model) == "gpu",
                                    stroke: || theme().chart_3,
                                    readout: |texts| &texts.gpu,
                                    dialog: Some(ChartKind::Gpu),
                                },
                            ))
                            .child(gpu_engine_rows(bar_model))
                            .child(gpu_memory_chart(bar_model))
                            .child(dual_block(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                                DualSpec {
                                    label_key: "common.network",
                                    dialog: ChartKind::Network,
                                    peak: |model| model.net_lane_peak,
                                    primary: |model| &model.net_rx_series,
                                    secondary: |model| &model.net_tx_series,
                                    aggregate: |model| &model.net_series,
                                    visible: |model| selected_kind(model) == "network",
                                    stroke: || theme().chart_4,
                                    primary_label_key: "net.receive",
                                    secondary_label_key: "net.send",
                                    readout: |texts| {
                                        format!(
                                            "{} {} · {} {}",
                                            t("net.receive"),
                                            texts.net_rx,
                                            t("net.send"),
                                            texts.net_tx
                                        )
                                    },
                                },
                            ))
                            .child(dual_block(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                                DualSpec {
                                    label_key: "common.disk",
                                    dialog: ChartKind::Disk,
                                    peak: |model| model.disk_lane_peak,
                                    primary: |model| &model.disk_read_series,
                                    secondary: |model| &model.disk_write_series,
                                    aggregate: |model| &model.disk_aggregate_series,
                                    visible: |model| selected_kind(model) == "disk",
                                    stroke: || theme().chart_5,
                                    primary_label_key: "disk.read",
                                    secondary_label_key: "disk.write",
                                    readout: |texts| {
                                        format!(
                                            "{} {} · {} {}",
                                            t("disk.read"),
                                            texts.disk_read,
                                            t("disk.write"),
                                            texts.disk_write
                                        )
                                    },
                                },
                            ))
                            .child(chart_block(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                                ChartSpec {
                                    label_key: "disk.active_time",
                                    peak: |_| 100.0,
                                    series: |model| &model.disk_series,
                                    visible: |model| {
                                        selected_kind(model) == "disk"
                                            && !model.disk_series.is_empty()
                                    },
                                    stroke: || theme().chart_5,
                                    readout: |texts| &texts.disk,
                                    dialog: None,
                                },
                            ))
                            .child(partition_panel(bar_model))
                            .child(directory_usage_panel(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                            ))
                            .child(smart_button(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                            ))
                            .child(chart_block(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                                ChartSpec {
                                    label_key: "common.battery",
                                    peak: |_| 100.0,
                                    series: |model| &model.battery_series,
                                    visible: |model| selected_kind(model) == "battery",
                                    stroke: || theme().chart_1,
                                    readout: |texts| &texts.battery,
                                    dialog: None,
                                },
                            ))
                            .child(chart_block(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                                ChartSpec {
                                    label_key: "battery.power_graph",
                                    peak: |_| 0.0,
                                    series: |model| &model.battery_power_series,
                                    visible: |model| {
                                        selected_kind(model) == "battery"
                                            && !model.battery_power_series.is_empty()
                                    },
                                    stroke: || theme().chart_1,
                                    readout: |texts| &texts.battery_power,
                                    dialog: None,
                                },
                            ))
                            .child(chart_block(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                                ChartSpec {
                                    label_key: "common.fan",
                                    peak: |model| model.fan_peak,
                                    series: |model| &model.fan_series,
                                    visible: |model| selected_kind(model) == "fan",
                                    stroke: || theme().chart_1,
                                    readout: |texts| &texts.fan_rpm,
                                    dialog: None,
                                },
                            ))
                            .child(chart_block(
                                bar_session.clone(),
                                bar_model,
                                bar_rows,
                                bar_search,
                                ChartSpec {
                                    label_key: "fan.temperature_graph",
                                    peak: |_| 0.0,
                                    series: |model| &model.fan_temperature_series,
                                    visible: |model| {
                                        selected_kind(model) == "fan"
                                            && !model.fan_temperature_series.is_empty()
                                    },
                                    stroke: || theme().chart_1,
                                    readout: |texts| &texts.fan_temp,
                                    dialog: None,
                                },
                            )),
                    ),
                )
                .child(perf_detail_panel(bar_model))
        }
    })
}

/// Pinned right detail panel (GPUI's stats rail): the selected device's
/// title, subtitle, vital line, ordered stat rows, per-core labels, and
/// typed footer as one text surface.
fn perf_detail_panel(bar_model: Signal<ViewModel>) -> impl IntoElement {
    let panel_model = bar_model;
    when(
        move || panel_model.get().perf_detail.is_some(),
        move || {
            text(move || {
                panel_model
                    .get()
                    .perf_detail
                    .as_ref()
                    .map_or_else(String::new, perf_detail_text)
            })
            .w(px(320.0))
            .text_color(move || theme().foreground)
        },
    )
}

fn perf_detail_text(detail: &PerfDetailView) -> String {
    let mut out = detail.title.clone();
    if !detail.subtitle.is_empty() {
        out.push_str(&format!("\n{}", detail.subtitle));
    }
    if let Some(vital) = detail.vital.as_ref() {
        out.push_str(&format!("\n{vital}"));
    }
    let missing = missing_value();
    for row in &detail.stats {
        out.push_str(&format!(
            "\n{}: {}",
            row.label(),
            row.value().unwrap_or(missing.as_str())
        ));
    }
    for (index, label) in detail.core_labels.iter().enumerate() {
        out.push_str(&format!("\n{} {}: {label}", t("common.cores"), index + 1));
    }
    if let Some(footer) = detail.footer.as_ref() {
        out.push_str(&format!("\n{footer}"));
    }
    out
}

#[cfg(test)]
#[path = "../../tests/headless/charts_tests.rs"]
mod tests;
