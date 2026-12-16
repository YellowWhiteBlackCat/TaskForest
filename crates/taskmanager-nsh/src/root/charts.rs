//! Measured Performance workspace. The parent has already spent shell
//! chrome. Allocate only the three slots inside this component, once.

mod mini_grid;
mod paint;
mod plot;
mod window;

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{
    ChartKind, PerfDetailView, ProcRow, SharedSession, ViewModel, borrow_session,
};
use taskmanager_shell::presentation::gpu_chart_metric::{
    GpuChartMetricChoice, GpuChartMetricChoiceState,
};
use taskmanager_shell::presentation::missing_value;
use taskmanager_ui_contract::FrontendShape;
use taskmanager_ui_contract::presentation::{
    budget::{PerformancePageBudget, PerformanceSlotRequest},
    thresholds::bands,
    vocabulary::{
        DeviceNavigationPresentation, LayoutProfile, PERFORMANCE_STATS_STACK_HEIGHT,
        PerformanceChartInventory, PerformanceDetailsPresentation,
    },
};

use super::publish;
use super::sidebar::{device_sidebar, device_strip};
pub(super) use mini_grid::dashboard_charts;
use mini_grid::{
    directory_usage_panel, gpu_engine_rows, partition_panel, per_core_grid, smart_button,
};
use plot::{Slot, plot_view};
pub(super) use window::chart_window;

fn selected_kind(model: &ViewModel) -> &str {
    // An absent detail can mean a removed device. Never relabel CPU as it.
    model
        .perf_detail
        .as_ref()
        .and_then(|detail| detail.key.split(':').next())
        .unwrap_or_default()
}

fn detachable(model: &ViewModel) -> Option<ChartKind> {
    match selected_kind(model) {
        "cpu" => Some(ChartKind::Cpu),
        "memory" => Some(ChartKind::Memory),
        "disk" => Some(ChartKind::Disk),
        "network" => Some(ChartKind::Network),
        "gpu" => Some(ChartKind::Gpu),
        _ => None,
    }
}

fn page_budget(width: f32, height: f32, sidebar_width: f32) -> PerformancePageBudget {
    let profile = LayoutProfile::for_content_width(width);
    PerformancePageBudget::allocate(
        PerformanceSlotRequest {
            profile,
            workspace_width: width,
            content_height: height,
            page_padding: profile.page_padding(),
            sidebar_visible: true,
            persisted_sidebar_width: Some(sidebar_width),
        },
        &bands(FrontendShape::Nsh),
    )
}

pub(super) fn performance_charts(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    let measured = signal((0.0_f32, 0.0_f32));
    let budget = computed(move || {
        let (width, height) = measured.get();
        page_budget(width, height, model.with(|vm| vm.sidebar_width))
    });
    let rail_session = session.clone();
    let strip_session = session.clone();
    view()
        .test_id("nsh-performance-workspace")
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .w_full()
        .on_layout(move |bounds: &Bounds<Points>| {
            measured.set((bounds.size.width.0, bounds.size.height.0));
        })
        .child(when(
            move || budget.get().device_navigation == DeviceNavigationPresentation::Strip,
            move || device_strip(strip_session.clone(), model, rows, search),
        ))
        .child(
            view()
                .flex_row()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(when(
                    move || budget.get().device_navigation == DeviceNavigationPresentation::Sidebar,
                    move || device_sidebar(rail_session.clone(), model, rows, search, budget),
                ))
                .child(
                    view()
                        .flex_1()
                        .flex_col()
                        .min_w_0()
                        .min_h_0()
                        .pr(move || px(budget.get().main_trailing_inset))
                        .child(main_view(session, model, rows, search, budget))
                        .child(when(
                            move || budget.get().details == PerformanceDetailsPresentation::Stacked,
                            move || {
                                scroll()
                                    .h(px(PERFORMANCE_STATS_STACK_HEIGHT))
                                    .min_h_0()
                                    .child(detail_view(model))
                            },
                        )),
                )
                .child(when(
                    move || budget.get().details == PerformanceDetailsPresentation::Pinned,
                    move || {
                        scroll()
                            .test_id("nsh-performance-stats")
                            .min_h_0()
                            .flex_shrink_0()
                            .w(move || px(budget.get().stats_width))
                            .child(detail_view(model))
                    },
                )),
        )
}

fn main_view(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
    budget: Memo<PerformancePageBudget>,
) -> impl IntoElement {
    let full = move || budget.get().chart_inventory == PerformanceChartInventory::Full;
    let expanded = signal(false);
    let can_expand = move || {
        !full()
            && (budget.get().details == PerformanceDetailsPresentation::Hidden
                || model.with(has_supplement))
    };
    let more_session = session.clone();
    let selector_session = session.clone();
    view()
        .flex_1()
        .flex_col()
        .gap_2()
        .min_w_0()
        .min_h_0()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    text(move || {
                        model.with(|vm| {
                            vm.perf_detail.as_ref().map_or_else(
                                || t("empty.unavailable_title").to_owned(),
                                |detail| detail.title.clone(),
                            )
                        })
                    })
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(move || theme().foreground),
                )
                .child(when(can_expand, move || {
                    nsh_base::button()
                        .test_id("nsh-performance-detail-toggle")
                        .selected(move || expanded.get())
                        .on_press(move || expanded.set(!expanded.get_untracked()))
                        .child(
                            text(move || {
                                t(if expanded.get() {
                                    "common.close"
                                } else {
                                    "common.details"
                                })
                            })
                            .text_color(move || theme().foreground),
                        )
                }))
                .child(detach_button(session, model, rows, search)),
        )
        .child(
            when(
                move || can_expand() && expanded.get(),
                move || {
                    // On compact frames detail and secondary data take turns with
                    // the headline, rather than stealing the graph's last pixels.
                    scroll()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .child(when(
                            move || budget.get().details == PerformanceDetailsPresentation::Hidden,
                            move || detail_view(model),
                        ))
                        .child(supplement(more_session.clone(), model, rows, search))
                },
            )
            .otherwise(move || {
                let secondary_session = selector_session.clone();
                view()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .gap_2()
                    .flex_col()
                    .child(gpu_selector(selector_session.clone(), model, rows, search))
                    .child(plot_view(model, Slot::Headline, move || {
                        budget.get().vertical.carries_core_stack()
                    }))
                    .child(when(
                        move || full() && model.with(has_supplement),
                        move || {
                            scroll().flex_1().min_h_0().min_w_0().child(supplement(
                                secondary_session.clone(),
                                model,
                                rows,
                                search,
                            ))
                        },
                    ))
            }),
        )
}

fn has_supplement(vm: &ViewModel) -> bool {
    Slot::Companion.plot(vm).is_some()
        || match selected_kind(vm) {
            "cpu" => !vm.per_core_series.is_empty(),
            "gpu" => !vm.gpu_engine_series.is_empty(),
            "disk" => true,
            _ => false,
        }
}

fn supplement(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    view()
        .flex_col()
        .min_w_0()
        .w_full()
        .gap_2()
        .child(when(
            move || model.with(|vm| Slot::Companion.plot(vm).is_some()),
            move || {
                view()
                    .flex_col()
                    .w_full()
                    .h(px(144.0))
                    .flex_shrink_0()
                    .child(
                        text(move || {
                            model.with(|vm| {
                                Slot::Companion.plot(vm).map_or("", |plot| t(plot.label))
                            })
                        })
                        .text_color(move || theme().foreground),
                    )
                    .child(plot_view(model, Slot::Companion, || true))
            },
        ))
        .child(per_core_grid(model))
        .child(gpu_engine_rows(model))
        .child(partition_panel(model))
        .child(directory_usage_panel(session.clone(), model, rows, search))
        .child(smart_button(session, model, rows, search))
}

fn detach_button(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    let opened = move || model.with(|vm| vm.chart_dialog.is_some());
    when(
        move || opened() || model.with(|vm| detachable(vm).is_some()),
        move || {
            let button_session = session.clone();
            nsh_base::button()
                .test_id("nsh-detach-chart")
                .selected(opened)
                .on_press(move || {
                    if opened() {
                        borrow_session(&button_session).close_chart();
                    } else if let Some(kind) = model.with_untracked(detachable) {
                        borrow_session(&button_session).open_chart(kind);
                    }
                    publish(&button_session, model, rows, search);
                })
                .child(
                    text(move || {
                        t(if opened() {
                            "perf.chart.reattach"
                        } else {
                            "perf.chart.detach"
                        })
                    })
                    .text_color(move || theme().foreground),
                )
        },
    )
}

fn gpu_selector(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    when(
        move || model.with(|vm| vm.gpu_metric.is_some()),
        move || {
            let press = session.clone();
            scroll()
                .test_id("nsh-gpu-metrics")
                .horizontal()
                .flex_shrink_0()
                .min_w_0()
                .child(view().flex_row().items_center().gap_2().child(each(
                    move || {
                        model.with(|vm| {
                            vm.gpu_metric
                                .map_or_else(Vec::new, |gpu| gpu.choices.to_vec())
                        })
                    },
                    |choice: &GpuChartMetricChoice| choice.metric.id_stem().to_owned(),
                    move |item: ReadSignal<GpuChartMetricChoice>, _: ReadSignal<usize>| {
                        let select = press.clone();
                        let selected = move || {
                            matches!(
                                item.get().state,
                                GpuChartMetricChoiceState::Selected
                                    | GpuChartMetricChoiceState::SelectedUnavailable
                            )
                        };
                        let unavailable = move || {
                            matches!(
                                item.get().state,
                                GpuChartMetricChoiceState::Unavailable
                                    | GpuChartMetricChoiceState::SelectedUnavailable
                            )
                        };
                        nsh_base::button()
                            .test_id(&format!(
                                "nsh-gpu-{}",
                                item.get_untracked().metric.id_stem()
                            ))
                            .selected(selected)
                            .disabled(unavailable)
                            .on_press(move || {
                                let metric = item.get_untracked().metric;
                                let changed =
                                    borrow_session(&select).select_gpu_chart_metric(metric);
                                if changed {
                                    publish(&select, model, rows, search);
                                }
                            })
                            .child(
                                view()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(move || {
                                        if selected() {
                                            theme().secondary
                                        } else {
                                            theme().card
                                        }
                                    })
                                    .child(
                                        text(move || {
                                            let label = t(item.get().metric.label_key());
                                            if unavailable() {
                                                format!("{label} {}", missing_value())
                                            } else {
                                                label.to_owned()
                                            }
                                        })
                                        .text_color(
                                            move || {
                                                if unavailable() {
                                                    theme().muted_foreground
                                                } else {
                                                    theme().foreground
                                                }
                                            },
                                        ),
                                    ),
                            )
                    },
                )))
        },
    )
}

fn detail_view(model: Signal<ViewModel>) -> impl IntoElement {
    view()
        .flex_col()
        .min_w_0()
        .w_full()
        .gap_2()
        .p_2()
        .bg(move || theme().card)
        .child(
            text(move || {
                model.with(|vm| {
                    vm.perf_detail.as_ref().map_or_else(String::new, |detail| {
                        let mut heading = detail.title.clone();
                        if !detail.subtitle.is_empty() {
                            heading.push('\n');
                            heading.push_str(&detail.subtitle);
                        }
                        heading
                    })
                })
            })
            .selectable(true)
            .text_color(move || theme().foreground),
        )
        .child(when(
            move || model.with(|vm| vm.perf_detail.as_ref().is_some_and(|d| d.vital.is_some())),
            move || {
                text(move || {
                    model.with(|vm| {
                        vm.perf_detail
                            .as_ref()
                            .and_then(|d| d.vital.clone())
                            .unwrap_or_default()
                    })
                })
                .selectable(true)
                .text_color(move || theme().chart_1)
            },
        ))
        .child(each(
            move || model.with(|vm| vm.perf_detail.as_ref().map_or_else(Vec::new, stat_lines)),
            |(index, _, _)| index.to_string(),
            move |item: ReadSignal<(usize, String, String)>, _: ReadSignal<usize>| {
                view()
                    .flex_col()
                    .min_w_0()
                    .child(
                        text(move || item.with(|row| row.1.clone()))
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        text(move || item.with(|row| row.2.clone()))
                            .selectable(true)
                            .text_color(move || theme().foreground),
                    )
            },
        ))
        .child(
            text(move || {
                model.with(|vm| {
                    vm.perf_detail
                        .as_ref()
                        .and_then(|d| d.footer.clone())
                        .unwrap_or_default()
                })
            })
            .selectable(true)
            .text_color(move || theme().muted_foreground),
        )
}

fn stat_lines(detail: &PerfDetailView) -> Vec<(usize, String, String)> {
    detail
        .stats
        .iter()
        .enumerate()
        .map(|(index, row)| {
            (
                index,
                row.label().to_owned(),
                row.value().map_or_else(missing_value, str::to_owned),
            )
        })
        .collect()
}

#[cfg(test)]
#[path = "../../tests/headless/charts_tests.rs"]
mod tests;
