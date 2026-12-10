//! Per-core and GPU-engine mini-chart grids for the CPU/GPU pages.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::missing_value;

use super::paint::{MINI_CHART_H, MINI_CHART_W, draw_series};
use super::publish;
use super::selected_kind;
use crate::bridge::ViewModel;
use crate::bridge::{ProcRow, SharedSession, borrow_session};

/// Per-core mini-chart grid (CPU page): one small canvas per logical
/// core under its GPUI cell label.
pub(super) fn per_core_grid(bar_model: Signal<ViewModel>) -> impl IntoElement {
    let grid_model = bar_model;
    when(move || selected_kind(&grid_model.get()) == "cpu", {
        move || {
            view().flex_col().gap_2().child(each(
                move || {
                    grid_model
                        .get()
                        .per_core_series
                        .iter()
                        .enumerate()
                        .map(|(index, series)| (index, series.clone()))
                        .collect::<Vec<(usize, Vec<f32>)>>()
                },
                |(index, _series)| index.to_string(),
                move |item: ReadSignal<(usize, Vec<f32>)>, _index: ReadSignal<usize>| {
                    let cell_model = grid_model;
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(move || {
                                let (index, _series) = item.get();
                                let label = cell_model
                                    .get()
                                    .perf_detail
                                    .as_ref()
                                    .and_then(|detail| detail.core_labels.get(index))
                                    .cloned()
                                    .unwrap_or_else(missing_value);
                                format!("{} {}: {label}", t("common.cores"), index + 1)
                            })
                            .text_color(move || theme().foreground),
                        )
                        .child(
                            canvas(move || {
                                let (_index, series) = item.get();
                                draw_series(&series, 100.0, MINI_CHART_W, MINI_CHART_H)
                            })
                            .w(px(MINI_CHART_W))
                            .h(px(MINI_CHART_H))
                            .bg(move || theme().card)
                            .text_color(move || theme().chart_1),
                        )
                },
            ))
        }
    })
}

/// GPU engine mini rows: name + current readout + one small canvas per
/// engine lane.
pub(super) fn gpu_engine_rows(bar_model: Signal<ViewModel>) -> impl IntoElement {
    let grid_model = bar_model;
    when(move || selected_kind(&grid_model.get()) == "gpu", {
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(text(t("gpu.per_engine_title")).text_color(move || theme().foreground))
                .child(each(
                    move || grid_model.get().gpu_engine_series.clone(),
                    |lane| lane.name.clone(),
                    move |item: ReadSignal<crate::bridge::GpuEngineLaneView>,
                          _index: ReadSignal<usize>| {
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                text(move || {
                                    let lane = item.get();
                                    format!("{}  {}", lane.name, lane.current)
                                })
                                .text_color(move || theme().foreground),
                            )
                            .child(
                                canvas(move || {
                                    let lane = item.get();
                                    draw_series(&lane.series, 100.0, MINI_CHART_W, MINI_CHART_H)
                                })
                                .w(px(MINI_CHART_W))
                                .h(px(MINI_CHART_H))
                                .bg(move || theme().card)
                                .text_color(move || theme().chart_3),
                            )
                    },
                ))
        }
    })
}

/// Disk partition panel (GPUI lower band): header plus the bounded
/// partition body lines projected by the bridge.
pub(super) fn partition_panel(bar_model: Signal<ViewModel>) -> impl IntoElement {
    let panel_model = bar_model;
    when(
        move || {
            selected_kind(&panel_model.get()) == "disk"
                && !panel_model.get().disk_partition_lines.is_empty()
        },
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(text(t("disk.partitions")).text_color(move || theme().foreground))
                .child(
                    text(move || panel_model.get().disk_partition_lines.join("\n"))
                        .text_color(move || theme().foreground),
                )
        },
    )
}

/// Directory-usage panel: header plus the projected scan body lines
/// (mounts, status, totals, bounded entries).
pub(super) fn directory_usage_panel(bar_model: Signal<ViewModel>) -> impl IntoElement {
    let panel_model = bar_model;
    when(
        move || {
            selected_kind(&panel_model.get()) == "disk"
                && !panel_model.get().disk_usage_lines.is_empty()
        },
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(text(t("disk.usage_analysis")).text_color(move || theme().foreground))
                .child(
                    text(move || panel_model.get().disk_usage_lines.join("\n"))
                        .text_color(move || theme().foreground),
                )
        },
    )
}

/// SMART details affordance under the disk panels (GPUI's disk footer
/// action): opens the shared SMART dialog bar for the selected disk.
pub(super) fn smart_button(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let button_model = bar_model;
    when(
        move || selected_kind(&button_model.get()) == "disk" && button_model.get().smart_visible,
        move || {
            nsh_base::button()
                .on_press({
                    let press_session = bar_session.clone();
                    move || {
                        {
                            let mut guard = borrow_session(&press_session);
                            guard.open_smart_details();
                        }
                        publish(&press_session, bar_model, bar_rows, bar_search);
                    }
                })
                .child(text(t("disk.smart_health")).text_color(move || theme().foreground))
        },
    )
}
