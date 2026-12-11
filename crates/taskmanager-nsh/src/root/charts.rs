//! Performance charts and the detached chart window of the NSH root.
//!
//! Selecting a chart opens a real separate OS window through the NSH
//! `window()` element (the GPUI host backend owns its native chrome),
//! mirroring GPUI's detached chart windows: same engine, same signals,
//! one series presented large. Closing the OS window clears the
//! bridge chart state through `on_open_change`.

use nsh_base::theme;
use nsh_core::desktop::WindowKind;
use nsh_core::element::desktop::{OpenChange, window};
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{MouseEvent, SvgPaint};
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::missing_value;
use zhuge_ui_core::value::interval_fraction;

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
                                visible: |model| model.show_cpu,
                                stroke: || theme().chart_1,
                                readout: |texts| &texts.cpu,
                                dialog: Some(ChartKind::Cpu),
                            },
                        ))
                        .child(chart_block(
                            bar_session.clone(),
                            bar_model,
                            bar_rows,
                            bar_search,
                            ChartSpec {
                                label_key: "common.memory",
                                peak: |_| 100.0,
                                series: |model| &model.mem_series,
                                visible: |model| model.show_memory,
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
                                label_key: "common.gpu",
                                peak: |_| 100.0,
                                series: |model| &model.gpu_series,
                                visible: |model| model.show_gpus,
                                stroke: || theme().chart_3,
                                readout: |texts| &texts.gpu,
                                dialog: Some(ChartKind::Gpu),
                            },
                        ))
                        .child(chart_block(
                            bar_session.clone(),
                            bar_model,
                            bar_rows,
                            bar_search,
                            ChartSpec {
                                label_key: "common.network",
                                peak: |_| 0.0,
                                series: |model| &model.net_series,
                                visible: |model| model.show_network,
                                stroke: || theme().chart_4,
                                readout: |texts| &texts.network,
                                dialog: Some(ChartKind::Network),
                            },
                        ))
                        .child(chart_block(
                            bar_session.clone(),
                            bar_model,
                            bar_rows,
                            bar_search,
                            ChartSpec {
                                label_key: "net.receive",
                                peak: |model| model.net_lane_peak,
                                series: |model| &model.net_rx_series,
                                visible: |model| !model.net_rx_series.is_empty(),
                                stroke: || theme().chart_4,
                                readout: |texts| &texts.net_rx,
                                dialog: None,
                            },
                        ))
                        .child(chart_block(
                            bar_session.clone(),
                            bar_model,
                            bar_rows,
                            bar_search,
                            ChartSpec {
                                label_key: "net.send",
                                peak: |model| model.net_lane_peak,
                                series: |model| &model.net_tx_series,
                                visible: |model| !model.net_tx_series.is_empty(),
                                stroke: || theme().chart_4,
                                readout: |texts| &texts.net_tx,
                                dialog: None,
                            },
                        ))
                        .child(chart_block(
                            bar_session.clone(),
                            bar_model,
                            bar_rows,
                            bar_search,
                            ChartSpec {
                                label_key: "common.disk",
                                peak: |model| if model.disk_peak100 { 100.0 } else { 0.0 },
                                series: |model| &model.disk_series,
                                visible: |model| model.show_disks,
                                stroke: || theme().chart_5,
                                readout: |texts| &texts.disk,
                                dialog: Some(ChartKind::Disk),
                            },
                        ))
                        .child(chart_block(
                            bar_session.clone(),
                            bar_model,
                            bar_rows,
                            bar_search,
                            ChartSpec {
                                label_key: "disk.read",
                                peak: |model| model.disk_lane_peak,
                                series: |model| &model.disk_read_series,
                                visible: |model| !model.disk_read_series.is_empty(),
                                stroke: || theme().chart_5,
                                readout: |texts| &texts.disk_read,
                                dialog: None,
                            },
                        ))
                        .child(chart_block(
                            bar_session.clone(),
                            bar_model,
                            bar_rows,
                            bar_search,
                            ChartSpec {
                                label_key: "disk.write",
                                peak: |model| model.disk_lane_peak,
                                series: |model| &model.disk_write_series,
                                visible: |model| !model.disk_write_series.is_empty(),
                                stroke: || theme().chart_5,
                                readout: |texts| &texts.disk_write,
                                dialog: None,
                            },
                        )),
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

/// Detached chart window (the NSH equivalent of GPUI's detached chart
/// windows): a separate native panel window presenting one series.
pub(super) fn chart_window(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let shown_model = bar_model;
    let content_session = bar_session.clone();
    let content_model = bar_model;
    let content_rows = bar_rows;
    let content_search = bar_search;
    let close_session = bar_session.clone();
    window()
        .id("taskforest-chart")
        .kind(WindowKind::Panel)
        .title(move || {
            shown_model
                .get()
                .chart_dialog
                .map_or_else(String::new, |info| info.title)
        })
        .default_size(size(px(940.0), px(380.0)))
        .open(move || shown_model.get().chart_dialog.is_some())
        .on_open_change(move |change: &OpenChange| {
            if !change.open {
                {
                    let mut guard = borrow_session(&close_session);
                    guard.close_chart();
                }
                publish(&close_session, bar_model, bar_rows, bar_search);
            }
        })
        .content(move || {
            chart_window_content(
                content_session.clone(),
                content_model,
                content_rows,
                content_search,
            )
        })
}

fn chart_window_content(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let shown_model = bar_model;
    let close_session = bar_session.clone();
    view()
        .flex_col()
        .gap_2()
        .bg(move || theme().card)
        .child(
            text(move || {
                shown_model
                    .get()
                    .chart_dialog
                    .map_or_else(String::new, |info| info.title)
            })
            .text_color(move || theme().foreground),
        )
        .child(
            canvas(move || {
                let bound = shown_model.get();
                bound
                    .chart_dialog
                    .as_ref()
                    .map_or_else(Painter::new, |info| {
                        draw_series_with_hover(
                            &info.series,
                            info.peak,
                            880.0,
                            300.0,
                            bound.chart_hover,
                            hover_readout(&bound, info.kind),
                        )
                    })
            })
            .w(px(880.0))
            .h(px(300.0))
            .bg(move || theme().card)
            .text_color(
                move || match shown_model.get().chart_dialog.map(|info| info.kind) {
                    Some(ChartKind::Memory) => theme().chart_2,
                    Some(ChartKind::Gpu) => theme().chart_3,
                    Some(ChartKind::Network) => theme().chart_4,
                    Some(ChartKind::Disk) => theme().chart_5,
                    _ => theme().chart_1,
                },
            )
            .on_mouse_move({
                let hover_session = close_session.clone();
                move |event: &MouseEvent| {
                    let len = shown_model
                        .get()
                        .chart_dialog
                        .map_or(0, |info| info.series.len());
                    let index = hover_index(event.position.x.0, 880.0, len);
                    {
                        let mut guard = borrow_session(&hover_session);
                        guard.set_chart_hover(index);
                    }
                    publish(&hover_session, bar_model, bar_rows, bar_search);
                }
            })
            .on_mouse_leave({
                let hover_session = close_session.clone();
                move |_event: &MouseEvent| {
                    {
                        let mut guard = borrow_session(&hover_session);
                        guard.set_chart_hover(None);
                    }
                    publish(&hover_session, bar_model, bar_rows, bar_search);
                }
            }),
        )
        .child(
            nsh_base::button()
                .on_press(move || {
                    {
                        let mut guard = borrow_session(&close_session);
                        guard.close_chart();
                    }
                    publish(&close_session, bar_model, bar_rows, bar_search);
                })
                .child(text(t("common.close")).text_color(move || theme().foreground)),
        )
}

/// Performance canvas size in points (fixed chart viewport).
const CHART_W: f32 = 560.0;
const CHART_H: f32 = 120.0;

/// Stroke one 0–100% timeline series as a polyline across the chart
/// viewport. The stroke paint follows the canvas view's text color
/// (the bound chart token), so appearance switches need no redraw.
fn draw_series(samples: &[f32], peak: f32, width: f32, height: f32) -> Painter {
    let top = if peak > 0.0 {
        peak
    } else {
        samples.iter().copied().fold(0.0_f32, f32::max)
    };
    let mut drawing = Painter::new().begin_path();
    if samples.len() >= 2 {
        let step = width / (samples.len() - 1) as f32;
        let mut pen_down = false;
        for (index, sample) in samples.iter().enumerate() {
            if !sample.is_finite() {
                pen_down = false;
                continue;
            }
            let x = index as f32 * step;
            let level = interval_fraction(*sample, 0.0, top, 0.0);
            let y = height * (1.0 - level);
            drawing = if pen_down {
                drawing.line_to(x, y)
            } else {
                pen_down = true;
                drawing.move_to(x, y)
            };
        }
    }
    drawing
        .stroke_style_from_view(SvgPaint::CurrentColor)
        .line_width(2.0)
        .stroke()
}

/// Map a pointer x position inside a chart viewport to the nearest
/// sample index. Out-of-range positions clamp to the ends; fewer than
/// two samples have nothing to hover.
fn hover_index(x: f32, width: f32, len: usize) -> Option<usize> {
    if len < 2 || width <= 0.0 || !x.is_finite() {
        return None;
    }
    let fraction = interval_fraction(x, 0.0, width, 0.0);
    Some(((fraction * (len - 1) as f32).round() as usize).min(len - 1))
}

/// Draw a series plus, when a hover sample is active, a vertical
/// marker line and point at that sample (GPUI graph crosshair parity
/// in NSH painter form).
fn draw_series_with_hover(
    samples: &[f32],
    peak: f32,
    width: f32,
    height: f32,
    hover: Option<usize>,
    readout: Option<&str>,
) -> Painter {
    let mut drawing = draw_series(samples, peak, width, height);
    let Some(index) = hover.filter(|index| *index < samples.len() && samples.len() >= 2) else {
        return drawing;
    };
    let top = if peak > 0.0 {
        peak
    } else {
        samples.iter().copied().fold(0.0_f32, f32::max)
    };
    let step = width / (samples.len() - 1) as f32;
    let x = index as f32 * step;
    let y = height * (1.0 - interval_fraction(samples[index], 0.0, top, 0.0));
    drawing = drawing.fill_style_from_view(SvgPaint::CurrentColor);
    drawing = drawing.fill_rect(x - 0.5, 0.0, 1.0, height);
    drawing = drawing.fill_rect(x - 2.5, y - 2.5, 5.0, 5.0);
    if let Some(text) = readout {
        let text_x = (x + 6.0).min((width - 90.0).max(0.0));
        drawing = drawing.fill_text(text, text_x, 14.0);
    }
    drawing
}

#[cfg(test)]
#[path = "../../tests/headless/charts_tests.rs"]
mod tests;
