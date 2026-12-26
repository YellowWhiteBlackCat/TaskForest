//! Measured Performance workspace. The parent has already spent shell
//! chrome. Allocate only the three slots inside this component, once.

mod core_grid;
pub(crate) mod curve;
mod dashboard;
mod detail;
mod export;
mod mini_grid;
mod paint;
mod plot;
mod replay;
mod window;

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::chart_cards::{
    ChartId, ChartTier, PerformanceCharts, selected_family,
};
use taskmanager_nsh_surface::bridge::{
    ChartKind, ProcRow, SharedSession, ViewModel, borrow_session,
};
use taskmanager_shell::presentation::gpu_chart_metric::{
    GpuChartMetricChoice, GpuChartMetricChoiceState,
};
use taskmanager_shell::presentation::gpu_engine_rows::GpuEngineRowsAction;
use taskmanager_shell::presentation::missing_value;
use taskmanager_ui_contract::presentation::{
    budget::{PerformancePageBudget, PerformanceSlotRequest},
    card_width::{CardRowWidthSpec, card_row_columns},
    thresholds::bands,
    vocabulary::{
        DeviceNavigationPresentation, LayoutProfile, PERFORMANCE_STATS_STACK_HEIGHT,
        PerformanceChartInventory, PerformanceDetailsPresentation,
    },
};
use taskmanager_ui_contract::{FrontendShape, IconId};

use super::publish;
use super::sidebar::{device_sidebar, device_strip};
use core_grid::cpu_core_grid;
pub(super) use dashboard::dashboard_plot;
use detail::detail_view;
use mini_grid::{directory_usage_panel, partition_panel};
use plot::plot_view;
pub(super) use replay::replay_plot;
use taskmanager_nsh_surface::ui::performance::gpu_composition::{
    gpu_vram_composition, has_gpu_vram_composition,
};
use taskmanager_nsh_surface::ui::performance::gpu_engine_action_label;
use taskmanager_nsh_surface::ui::performance::memory_composition::{
    has_memory_composition, memory_composition,
};
use taskmanager_nsh_surface::ui::primitives::{
    chrome_metrics_context, font_weight, icon_glyph, read_metrics, scaled_extent,
    style_pill_button, surface_card,
};
use taskmanager_theme::tokens::{FONT_WEIGHT_MEDIUM, FONT_WEIGHT_NORMAL, SPACE_8};
pub(super) use window::chart_window;

fn detachable(model: &ViewModel) -> Option<ChartKind> {
    PerformanceCharts::new(model).detach_kind()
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
                                    .child(detail_view(model, true))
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
                            .child(detail_view(model, false))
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
    let live = borrow_session(&session).live_enabled();
    let preview = signal(None);
    let capture_preview = signal(!live && crate::capture::preview_svg());
    let can_expand = move || {
        !full()
            && (budget.get().details == PerformanceDetailsPresentation::Hidden
                || model.with(has_supplement))
    };
    let metrics = chrome_metrics_context();
    let more_session = session.clone();
    let selector_session = session.clone();
    // A headline with no lower band must own the whole main column; keeping
    // the split ratio when the second child never mounts leaves a dead band
    // under the chart (visible on Network and GPU pages).
    let show_supplement = move || full() && model.with(has_supplement);
    view()
        .on_layout(move |_: &Bounds<Points>| {
            if capture_preview.get_untracked() {
                capture_preview.set(false);
                preview.set(export::freeze(model, ChartId::Headline));
            }
        })
        .flex_1()
        .flex_col()
        .gap_2()
        .min_w_0()
        .min_h_0()
        .child(
            // The column's first card: the device and its context on the
            // left, the controls on the right, all on one line. The live
            // facts are not repeated here - the pinned rail already owns
            // them as cards - so the band spends one line and the charts
            // keep the rest.
            surface_card()
                .test_id("nsh-performance-header")
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .py(px(4.0))
                .child(
                    text(move || {
                        model.with(|vm| {
                            vm.perf_detail.as_ref().map_or_else(
                                || t("empty.unavailable_title").to_owned(),
                                |detail| detail.title.clone(),
                            )
                        })
                    })
                    .flex_shrink_0()
                    .number_of_lines(1)
                    .text_size(move || read_metrics(metrics).section_font)
                    .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                    .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        model.with(|vm| {
                            vm.perf_detail
                                .as_ref()
                                .map_or_else(String::new, |detail| detail.subtitle.clone())
                        })
                    })
                    .min_w_0()
                    .max_w(px(240.0))
                    .truncate()
                    .number_of_lines(1)
                    .text_size(move || read_metrics(metrics).caption_font)
                    .text_color(move || theme().muted_foreground),
                )
                .child(view().flex_1().min_w(px(4.0)))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .flex_shrink_0()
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
                                    .text_size(move || read_metrics(metrics).caption_font)
                                    .text_color(move || theme().foreground),
                                )
                        }))
                        .child(gpu_engine_toggle(session.clone(), model, rows, search))
                        .child(export::button(model, ChartId::Headline, preview))
                        .child(detach_button(session, model, rows, search)),
                ),
        )
        .child(when(
            move || preview.with(Option::is_some),
            move || export::panel(preview, live),
        ))
        .child(when(
            move || preview.with(Option::is_none),
            move || {
                let more_session = more_session.clone();
                let selector_session = selector_session.clone();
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
                                move || {
                                    budget.get().details == PerformanceDetailsPresentation::Hidden
                                },
                                move || detail_view(model, true),
                            ))
                            .child(supplement(
                                more_session.clone(),
                                model,
                                rows,
                                search,
                                budget,
                            ))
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
                        .child(
                            view()
                                .flex_col()
                                .flex_1()
                                .flex_grow(
                                    move || if show_supplement() { 0.68_f32 } else { 1.0_f32 },
                                )
                                .min_h_0()
                                .min_w_0()
                                .child(plot_view(model, ChartId::Headline, move || {
                                    budget.get().vertical.carries_core_stack()
                                })),
                        )
                        .child(when(show_supplement, move || {
                            scroll()
                                .flex_1()
                                .flex_grow(2.85)
                                .min_h_0()
                                .min_w_0()
                                .child(supplement(
                                    secondary_session.clone(),
                                    model,
                                    rows,
                                    search,
                                    budget,
                                ))
                        }))
                })
            },
        ))
}

fn has_supplement(vm: &ViewModel) -> bool {
    selected_family(vm) == "disk"
        || has_gpu_vram_composition(vm)
        || has_memory_composition(vm)
        || PerformanceCharts::new(vm).ids().len() > 1
}

fn supplement(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
    budget: Memo<PerformancePageBudget>,
) -> impl IntoElement {
    view()
        .flex_col()
        .min_w_0()
        .w_full()
        // The lower band takes the viewport's height, so a page whose
        // panels are short shows a taller curve instead of empty space.
        // Content taller than the viewport still scrolls: the children
        // never shrink, so they overflow the band and the scroll owns it.
        .h_full()
        .pb(px(SPACE_8.0))
        .gap_2()
        .child(chart_group(model, budget, true))
        .child(chart_group(model, budget, false))
        .child(memory_composition(model))
        .child(gpu_vram_composition(model))
        .child(partition_panel(model))
        .child(directory_usage_panel(session, model, rows, search))
}

fn chart_group(
    model: Signal<ViewModel>,
    budget: Memo<PerformancePageBudget>,
    mini: bool,
) -> impl IntoElement {
    let ids = computed(move || {
        model.with(|vm| {
            PerformanceCharts::new(vm)
                .ids()
                .into_iter()
                .filter(|id| {
                    id.tier() != ChartTier::Headline && (id.tier() == ChartTier::Mini) == mini
                })
                .collect::<Vec<_>>()
        })
    });
    let is_cpu_cores = computed(move || {
        mini && ids.with(|list| {
            list.first()
                .is_some_and(|id| matches!(id, ChartId::CpuCore(_)))
        })
    });
    when(
        move || ids.with(|ids| !ids.is_empty()),
        move || {
            when(
                move || is_cpu_cores.get(),
                move || cpu_core_grid(model, budget, ids),
            )
            .otherwise(move || {
                let grid = if mini {
                    view().grid().grid_cols(move || {
                        // NSH chrome measures its own card floor; the contract
                        // decides how many complete cards the shared slot admits.
                        let spec = CardRowWidthSpec::plain_grid(140.0, 320.0, 8.0, 4);
                        let count = card_row_columns(budget.get().main_width, spec);
                        ids.with(|ids| ids.len().min(count).max(1) as u16)
                    })
                } else {
                    view().flex_col()
                };
                let metrics = chrome_metrics_context();
                view()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .gap_2()
                    .child(when(
                        move || {
                            ids.with(|ids| {
                                ids.first()
                                    .is_some_and(|id| matches!(id, ChartId::GpuEngine(_)))
                            })
                        },
                        || text(t("gpu.per_engine_title")).text_color(move || theme().foreground),
                    ))
                    .child(grid.gap_2().w_full().flex_1().min_h_0().child(each(
                        move || ids.get(),
                        |id: &ChartId| *id,
                        move |item: ReadSignal<ChartId>, _: ReadSignal<usize>| {
                            let id = item.get_untracked();
                            let height = match id.tier() {
                                ChartTier::Mini => 58.0,
                                ChartTier::Compact => 96.0,
                                _ => 144.0,
                            };
                            // The secondary band is the page's ELASTIC slot:
                            // it keeps its floor, and takes the height the
                            // mandatory panels leave over. A page whose
                            // lower panels are short (Storage) therefore
                            // shows a taller curve instead of dead space.
                            view()
                                .flex_col()
                                .min_w_0()
                                .min_h(move || scaled_extent(metrics, height))
                                .flex_grow(1.0)
                                .flex_shrink_0()
                                .child(plot_view(model, id, move || {
                                    id.tier() == ChartTier::Secondary
                                }))
                        },
                    )))
            })
        },
    )
}

fn gpu_engine_toggle(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    when(
        move || model.with(|vm| vm.gpu_engine_rows_action().is_some()),
        move || {
            let press_session = session.clone();
            super::action_button()
                .test_id("nsh-gpu-engine-toggle")
                .selected(move || {
                    model.with(|vm| {
                        vm.gpu_engine_rows_action() == Some(GpuEngineRowsAction::Disable)
                    })
                })
                .on_press(move || {
                    let changed = borrow_session(&press_session).toggle_gpu_engine_rows();
                    if changed {
                        publish(&press_session, model, rows, search);
                    }
                })
                .child(
                    text(move || {
                        model.with(|vm| {
                            vm.gpu_engine_rows_action()
                                .and_then(gpu_engine_action_label)
                                .map_or_else(String::new, |key| t(key).to_owned())
                        })
                    })
                    .text_color(move || theme().foreground),
                )
        },
    )
}

fn detach_button(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    let metrics = chrome_metrics_context();
    let opened = move || model.with(|vm| vm.chart_dialog.is_some());
    when(
        move || opened() || model.with(|vm| detachable(vm).is_some()),
        move || {
            let button_session = session.clone();
            nsh_base::button()
                .test_id("nsh-detach-chart")
                .selected(opened)
                .px_3()
                .py(px(3.0))
                .flex_row()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(move || {
                    if opened() {
                        theme().primary
                    } else {
                        theme().muted.opacity(0.75)
                    }
                })
                .hover(|s| s.style_when(move || !opened(), |s| s.bg(move || theme().muted)))
                .focus_visible(|s| s.border_1().border_color(move || theme().ring))
                .on_press(move || {
                    if opened() {
                        borrow_session(&button_session).close_chart();
                    } else if let Some(kind) = model.with_untracked(detachable) {
                        borrow_session(&button_session).open_chart(kind);
                    }
                    publish(&button_session, model, rows, search);
                })
                .child(icon_glyph(
                    IconId::Focus,
                    || px(13.0),
                    move || {
                        if opened() {
                            theme().primary_foreground
                        } else {
                            theme().foreground
                        }
                    },
                ))
                .child(
                    text(move || {
                        t(if opened() {
                            "perf.chart.reattach"
                        } else {
                            "perf.chart.detach"
                        })
                    })
                    .text_size(move || read_metrics(metrics).caption_font)
                    .font_weight(font_weight(FONT_WEIGHT_NORMAL))
                    .text_color(move || {
                        if opened() {
                            theme().primary_foreground
                        } else {
                            theme().foreground
                        }
                    }),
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
    let metrics = chrome_metrics_context();
    when(
        move || model.with(|vm| vm.gpu_metric.is_some()),
        move || {
            let press = session.clone();
            view()
                .test_id("nsh-gpu-metrics")
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(5.0))
                .flex_shrink_0()
                .min_w_0()
                .child(each(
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
                        style_pill_button(
                            nsh_base::button()
                                .test_id(&format!(
                                    "nsh-gpu-{}",
                                    item.get_untracked().metric.id_stem()
                                ))
                                .selected(selected)
                                .disabled(unavailable)
                                .style_when(unavailable, |s| s.opacity(0.6))
                                .on_press(move || {
                                    let metric = item.get_untracked().metric;
                                    let changed =
                                        borrow_session(&select).select_gpu_chart_metric(metric);
                                    if changed {
                                        publish(&select, model, rows, search);
                                    }
                                }),
                            selected,
                        )
                        .px_2()
                        .py(px(2.0))
                        .child(
                            text(move || {
                                let label = t(item.get().metric.label_key());
                                if unavailable() {
                                    format!("{label} {}", missing_value())
                                } else {
                                    label.to_owned()
                                }
                            })
                            .text_size(move || read_metrics(metrics).caption_font)
                            .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                            .text_color(move || {
                                if selected() {
                                    theme().primary_foreground
                                } else if unavailable() {
                                    theme().muted_foreground
                                } else {
                                    theme().foreground
                                }
                            }),
                        )
                    },
                ))
        },
    )
}

#[cfg(test)]
#[path = "../../tests/headless/charts_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/headless/charts_amplitude_tests.rs"]
mod amplitude_tests;
