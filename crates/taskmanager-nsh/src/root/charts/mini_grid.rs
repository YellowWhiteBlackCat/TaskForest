//! Per-core and GPU-engine mini-chart grids for the CPU/GPU pages.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::{
    SystemHistoryWindow, TimelineMetric, TimelineSelection, TimelineStatistic,
};
use taskmanager_shell::presentation::missing_value;
use taskmanager_ui_contract::presentation::dashboard::MetricPaging;

use super::paint::{Traces, draw_series};
use super::publish;
use super::selected_kind;
use taskmanager_nsh_surface::bridge::{
    PageKind, ProcRow, SharedSession, UsageEntryView, ViewModel, borrow_session,
};

const MINI_CHART_H: f32 = 48.0;
const DASHBOARD_CHART_H: f32 = 64.0;

#[derive(Clone, Copy, PartialEq)]
enum RowKind {
    Core,
    Engine,
}

impl RowKind {
    fn count(self, vm: &ViewModel) -> usize {
        match (self, selected_kind(vm)) {
            (Self::Core, "cpu") => vm.per_core_series.len(),
            (Self::Engine, "gpu") => vm.gpu_engine_series.len(),
            _ => 0,
        }
    }

    fn label(self, vm: &ViewModel, index: usize) -> String {
        match self {
            Self::Core => {
                let value = vm
                    .perf_detail
                    .as_ref()
                    .and_then(|detail| detail.core_labels.get(index))
                    .cloned()
                    .unwrap_or_else(missing_value);
                format!("{} {}: {value}", t("common.cores"), index + 1)
            }
            Self::Engine => vm
                .gpu_engine_series
                .get(index)
                .map_or_else(missing_value, |lane| {
                    format!("{}  {}", lane.name, lane.current)
                }),
        }
    }

    fn samples(self, vm: &ViewModel, index: usize) -> &[f32] {
        match self {
            Self::Core => vm.per_core_series.get(index).map_or(&[], Vec::as_slice),
            Self::Engine => vm
                .gpu_engine_series
                .get(index)
                .map_or(&[], |lane| &lane.series),
        }
    }
}

/// Each row borrows just its lane from the current frame, never cloning
/// the full process and hardware model once per logical CPU.
fn mini_rows(model: Signal<ViewModel>, kind: RowKind) -> impl IntoElement {
    when(
        move || model.with(|vm| kind.count(vm) > 0),
        move || {
            view()
                .flex_col()
                .w_full()
                .min_w_0()
                .gap_2()
                .child(when(
                    move || kind == RowKind::Engine,
                    || text(t("gpu.per_engine_title")).text_color(move || theme().foreground),
                ))
                .child(each(
                    move || model.with(|vm| (0..kind.count(vm)).collect::<Vec<_>>()),
                    |index: &usize| index.to_string(),
                    move |item: ReadSignal<usize>, _: ReadSignal<usize>| {
                        let width = signal(0.0_f32);
                        view()
                            .flex_row()
                            .items_center()
                            .w_full()
                            .min_w_0()
                            .gap_2()
                            .child(
                                text(move || model.with(|vm| kind.label(vm, item.get())))
                                    .min_w_0()
                                    .flex_1()
                                    .truncate()
                                    .text_color(move || theme().foreground),
                            )
                            .child(
                                canvas(move || {
                                    model.with(|vm| {
                                        Traces::single(kind.samples(vm, item.get())).draw(
                                            100.0,
                                            width.get(),
                                            MINI_CHART_H,
                                            vm.chart_capacity,
                                            None,
                                        )
                                    })
                                })
                                .flex_1()
                                .min_w_0()
                                .h(px(MINI_CHART_H))
                                .on_layout(move |bounds: &Bounds<Points>| {
                                    width.set(bounds.size.width.0)
                                })
                                .bg(move || theme().card)
                                .text_color(move || match kind {
                                    RowKind::Core => theme().chart_1,
                                    RowKind::Engine => theme().chart_3,
                                }),
                            )
                    },
                ))
        },
    )
}

pub(super) fn per_core_grid(model: Signal<ViewModel>) -> impl IntoElement {
    mini_rows(model, RowKind::Core)
}

pub(super) fn gpu_engine_rows(model: Signal<ViewModel>) -> impl IntoElement {
    mini_rows(model, RowKind::Engine)
}

/// System Dashboard history block (GPUI `render_dashboard` text-form
/// counterpart): window pills (1m/5m/15m/60m), the coverage readout,
/// and a 2×2 grid of per-metric history canvases. Readout selection,
/// metric paging, and the event-center panels stay deferred.
pub(crate) fn dashboard_charts(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let chart_model = bar_model;
    when(
        move || {
            let bound = chart_model.get();
            bound.page == PageKind::System && bound.system_section == "dashboard"
        },
        {
            let window_session = bar_session.clone();
            let window_model = bar_model;
            let window_rows = bar_rows;
            let window_search = bar_search;
            let grid_model = bar_model;
            let coverage_model = bar_model;
            let paging_session = bar_session.clone();
            let paging_model = bar_model;
            let paging_rows = bar_rows;
            let paging_search = bar_search;
            move || {
                view()
                    .flex_col()
                    .gap_2()
                    .child(
                        view()
                            .flex_row()
                            .gap_2()
                            .child(
                                text(t("dashboard.history"))
                                    .text_color(move || theme().foreground),
                            )
                            .child(each(
                                move || SystemHistoryWindow::ALL.to_vec(),
                                |window| window.id().to_owned(),
                                {
                                    let press_session = window_session.clone();
                                    move |item: ReadSignal<SystemHistoryWindow>,
                                          _index: ReadSignal<usize>| {
                                        let press_session = press_session.clone();
                                        nsh_base::button()
                                            .on_press({
                                                let press_session = press_session.clone();
                                                move || {
                                                    let window = item.get();
                                                    {
                                                        let mut guard =
                                                            borrow_session(&press_session);
                                                        guard.set_dashboard_window(window);
                                                    }
                                                    publish(
                                                        &press_session,
                                                        window_model,
                                                        window_rows,
                                                        window_search,
                                                    );
                                                }
                                            })
                                            .child(
                                                text(move || {
                                                    let window = item.get();
                                                    let marker = if grid_model.get().dashboard_window
                                                        == window.id()
                                                    {
                                                        "\u{25b8} "
                                                    } else {
                                                        ""
                                                    };
                                                    format!("{marker}{}", window.label())
                                                })
                                                .text_color(move || theme().foreground),
                                            )
                                    }
                                },
                            ))
                            .child(
                                text(move || coverage_model.get().dashboard_coverage.clone())
                                    .text_color(move || theme().foreground),
                            ),
                    )
                    .child(
                        view()
                            .flex_row()
                            .gap_2()
                            .child(each(
                                move || grid_model.get().dashboard_visible_metrics.clone(),
                                |token: &String| token.clone(),
                                {
                                    let cell_session = bar_session.clone();
                                    let cell_model = bar_model;
                                    let cell_rows = bar_rows;
                                    let cell_search = bar_search;
                                    move |item: ReadSignal<String>,
                                          _index: ReadSignal<usize>| {
                                        dashboard_cell(
                                            item.get(),
                                            cell_session.clone(),
                                            cell_model,
                                            cell_rows,
                                            cell_search,
                                        )
                                    }
                                },
                            ))
                            .child(
                                view()
                                    .flex_col()
                                    .gap_2()
                                    .child(paging_button(
                                        true,
                                        paging_session.clone(),
                                        paging_model,
                                        paging_rows,
                                        paging_search,
                                    ))
                                    .child(paging_button(
                                        false,
                                        paging_session.clone(),
                                        paging_model,
                                        paging_rows,
                                        paging_search,
                                    )),
                            ),
                    )
            }
        },
    )
}

fn paging_button(
    previous: bool,
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let enabled_model = bar_model;
    nsh_base::button()
        .on_press({
            let press_session = bar_session.clone();
            move || {
                {
                    let mut guard = borrow_session(&press_session);
                    guard.page_dashboard_metrics(if previous {
                        MetricPaging::Previous
                    } else {
                        MetricPaging::Next
                    });
                }
                publish(&press_session, bar_model, bar_rows, bar_search);
            }
        })
        .child(
            text(move || {
                let (key, enabled) = if previous {
                    (
                        "dashboard.previous_metrics",
                        enabled_model.get().dashboard_can_page_previous,
                    )
                } else {
                    (
                        "dashboard.next_metrics",
                        enabled_model.get().dashboard_can_page_next,
                    )
                };
                let marker = if enabled { "" } else { "· " };
                format!("{marker}{}", t(key))
            })
            .text_color(move || theme().foreground),
        )
}

fn selection_pill(
    metric: TimelineMetric,
    statistic: TimelineStatistic,
    label_key: &'static str,
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let active_model = bar_model;
    nsh_base::button()
        .on_press({
            let press_session = bar_session.clone();
            move || {
                {
                    let mut guard = borrow_session(&press_session);
                    guard.set_dashboard_selection(TimelineSelection::new(metric, statistic));
                }
                publish(&press_session, bar_model, bar_rows, bar_search);
            }
        })
        .child(
            text(move || {
                let bound = active_model.get();
                let active = bound.dashboard_selection_metric == metric.id()
                    && bound.dashboard_selection_latest == (statistic == TimelineStatistic::Latest);
                let marker = if active { "\u{25b8} " } else { "" };
                format!("{marker}{}", t(label_key))
            })
            .text_color(move || theme().foreground),
        )
}

fn dashboard_cell(
    token: String,
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let (metric, label_key, peak): (TimelineMetric, &'static str, f32) = match token.as_str() {
        "memory" => (TimelineMetric::Memory, "common.memory", 100.0),
        "disk" => (TimelineMetric::Disk, "dashboard.disk_io", 0.0),
        "network" => (TimelineMetric::Network, "dashboard.network_io", 0.0),
        _ => (TimelineMetric::Cpu, "common.cpu", 100.0),
    };
    let width = signal(0.0_f32);
    view()
        .flex_col()
        .min_w_0()
        .flex_1()
        .gap_2()
        .child(text(t(label_key)).text_color(move || theme().foreground))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(selection_pill(
                    metric,
                    TimelineStatistic::Latest,
                    "dashboard.latest",
                    bar_session.clone(),
                    bar_model,
                    bar_rows,
                    bar_search,
                ))
                .child(selection_pill(
                    metric,
                    TimelineStatistic::Peak,
                    "dashboard.peak",
                    bar_session.clone(),
                    bar_model,
                    bar_rows,
                    bar_search,
                )),
        )
        .child(
            canvas(move || {
                bar_model.with(|bound| {
                    let samples = match metric {
                        TimelineMetric::Cpu => &bound.dashboard_cpu_series,
                        TimelineMetric::Memory => &bound.dashboard_memory_series,
                        TimelineMetric::Disk => &bound.dashboard_disk_series,
                        TimelineMetric::Network => &bound.dashboard_network_series,
                    };
                    draw_series(samples, peak, width.get(), DASHBOARD_CHART_H)
                })
            })
            .w_full()
            .min_w_0()
            .on_layout(move |bounds: &Bounds<Points>| width.set(bounds.size.width.0))
            .h(px(DASHBOARD_CHART_H))
            .bg(move || theme().card)
            .text_color(move || theme().chart_3),
        )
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

fn scan_button(
    label: String,
    root: String,
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    nsh_base::button()
        .on_press({
            let press_session = bar_session.clone();
            move || {
                {
                    let mut guard = borrow_session(&press_session);
                    guard.start_directory_scan(root.clone());
                }
                publish(&press_session, bar_model, bar_rows, bar_search);
            }
        })
        .child(text(label).text_color(move || theme().foreground))
}

/// Directory-usage panel: header plus the projected scan body lines
/// (mounts, status, totals, bounded entries), mount scan pills, the
/// cancel pill while scanning, and per-entry drill buttons (GPUI
/// `directory_usage_panel` interaction parity in text form).
pub(super) fn directory_usage_panel(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let panel_model = bar_model;
    when(
        move || {
            selected_kind(&panel_model.get()) == "disk"
                && !panel_model.get().disk_usage_lines.is_empty()
        },
        {
            let mounts_session = bar_session.clone();
            let mounts_model = bar_model;
            let mounts_rows = bar_rows;
            let mounts_search = bar_search;
            let cancel_session = bar_session.clone();
            let cancel_model = bar_model;
            let cancel_rows = bar_rows;
            let cancel_search = bar_search;
            let drill_session = bar_session.clone();
            let drill_model = bar_model;
            let drill_rows = bar_rows;
            let drill_search = bar_search;
            let lines_model = bar_model;
            move || {
                let mounts_model_inner = mounts_model;
                view()
                    .flex_col()
                    .gap_2()
                    .child(text(t("disk.usage_analysis")).text_color(move || theme().foreground))
                    .child(
                        text(move || lines_model.get().disk_usage_lines.join("\n"))
                            .text_color(move || theme().foreground),
                    )
                    .child(each(
                        move || mounts_model_inner.get().disk_usage_mounts.clone(),
                        |mount: &String| mount.clone(),
                        {
                            let press_session = mounts_session.clone();
                            move |item: ReadSignal<String>, _index: ReadSignal<usize>| {
                                let mount = item.get();
                                scan_button(
                                    mount.clone(),
                                    mount,
                                    press_session.clone(),
                                    mounts_model,
                                    mounts_rows,
                                    mounts_search,
                                )
                            }
                        },
                    ))
                    .child(when(move || cancel_model.get().disk_usage_scanning, {
                        let press_session = cancel_session.clone();
                        move || {
                            nsh_base::button()
                                .on_press({
                                    let press_session = press_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.cancel_directory_scan();
                                        }
                                        publish(
                                            &press_session,
                                            cancel_model,
                                            cancel_rows,
                                            cancel_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("disk.usage_cancel"))
                                        .text_color(move || theme().foreground),
                                )
                        }
                    }))
                    .child(each(
                        move || {
                            drill_model
                                .get()
                                .disk_usage_entries
                                .into_iter()
                                .filter(|entry| entry.drill_root.is_some())
                                .collect::<Vec<UsageEntryView>>()
                        },
                        |entry: &UsageEntryView| entry.drill_root.clone().unwrap_or_default(),
                        {
                            let press_session = drill_session.clone();
                            move |item: ReadSignal<UsageEntryView>, _index: ReadSignal<usize>| {
                                let entry = item.get();
                                scan_button(
                                    format!("▸ {}", entry.label),
                                    entry.drill_root.clone().unwrap_or_default(),
                                    press_session.clone(),
                                    drill_model,
                                    drill_rows,
                                    drill_search,
                                )
                            }
                        },
                    ))
            }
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
