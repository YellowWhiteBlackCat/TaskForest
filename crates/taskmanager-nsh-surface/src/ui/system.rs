//! One NSH System composition. Only measured layout and plot ink come
//! from the host; facts, choices, notices and accessibility live here.
use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::cell_size;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::{SystemPageSection, TimelineMetric};
use unicode_width::UnicodeWidthStr;

use crate::bridge::chart_cards::{Traces, render_trace};
use crate::bridge::{
    SystemChoice, SystemGroup, SystemIntent, SystemPlan, SystemRow, SystemTone, ViewModel,
};
use crate::snapshot::cells::{clip, wrap};
use crate::text::one_line;
use crate::ui::performance::chart_ink;

type Apply = Rc<dyn Fn(SystemIntent)>;
type Plot = Rc<dyn Fn(TimelineMetric) -> AnyElement>;

#[derive(Clone, Copy)]
enum RowSpace {
    Flow,
    Cells(Points),
}

fn ink(tone: SystemTone) -> AdaptiveColor {
    match tone {
        SystemTone::Normal => theme().foreground,
        SystemTone::Quiet => theme().muted_foreground,
        SystemTone::Warning => theme().chart_4,
        SystemTone::Danger => theme().destructive,
    }
}

/// A single native button definition across hosts. Only the box size
/// changes, so clicks and focus speak the very same selection state.
fn choice(item: ReadSignal<SystemChoice>, space: RowSpace, apply: Apply) -> impl IntoElement {
    let selected = move || item.with(|choice| choice.selected);
    let button = nsh_base::button()
        .test_id(&format!(
            "nsh-system-{}",
            item.with_untracked(|choice| choice.id.clone())
        ))
        .selected(selected)
        .disabled(move || !item.with(|choice| choice.enabled))
        .bg(move || {
            if selected() {
                theme().secondary
            } else {
                theme().card
            }
        })
        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
        .on_press(move || {
            item.with_untracked(|choice| {
                if choice.enabled {
                    apply(choice.intent.clone());
                }
            });
        });
    let button = match space {
        RowSpace::Flow => button.px_2().py_1().rounded(move || theme().radius),
        RowSpace::Cells(height) => button.h(height).flex_shrink_0(),
    };
    button.child(
        text(move || item.with(SystemChoice::text))
            .number_of_lines(1)
            .text_color(move || {
                item.with(|choice| {
                    ink(if choice.enabled {
                        choice.tone
                    } else {
                        SystemTone::Quiet
                    })
                })
            }),
    )
}

fn system_row(row: Memo<SystemRow>, space: RowSpace, apply: Apply, plot: Plot) -> impl IntoElement {
    let shell = match space {
        RowSpace::Flow => view().min_w_0(),
        RowSpace::Cells(height) => view().h(height).min_w_0().w_full().flex_shrink_0(),
    };
    let controls = move || row.with(|row| matches!(row, SystemRow::Choices(_)));
    let metric = move || {
        row.with(|row| match row {
            SystemRow::Plot(metric) => Some(*metric),
            _ => None,
        })
    };
    shell
        .child(when(controls, move || {
            let choices = view().flex_row().min_w_0().items_center();
            let choices = match space {
                RowSpace::Flow => choices.flex_wrap().gap_2(),
                RowSpace::Cells(_) => {
                    choices.gap(cell_size().map_or(Points(0.0), |size| size.width * 2.0))
                }
            };
            let apply = apply.clone();
            choices.child(each(
                move || {
                    row.with(|r| match r {
                        SystemRow::Choices(choices) => choices.clone(),
                        _ => Vec::new(),
                    })
                },
                |choice: &SystemChoice| choice.id.clone(),
                move |item: ReadSignal<SystemChoice>, _: ReadSignal<usize>| {
                    choice(item, space, apply.clone())
                },
            ))
        }))
        .child(dynamic(move || metric().map(|metric| plot(metric))))
        .child(when(
            move || !controls() && metric().is_none(),
            move || {
                let copy = text(move || row.with(SystemRow::text))
                    .min_w_0()
                    .text_color(move || {
                        row.with(|row| match row {
                            SystemRow::Note { tone, .. } | SystemRow::Fact { tone, .. } => {
                                ink(*tone)
                            }
                            _ => ink(SystemTone::Normal),
                        })
                    });
                match space {
                    RowSpace::Flow => copy.selectable(true),
                    RowSpace::Cells(height) => copy.h(height).number_of_lines(1),
                }
            },
        ))
}

fn card(group: Memo<SystemGroup>, apply: Apply, plot: Plot) -> impl IntoElement {
    view()
        .flex_col()
        .min_w_0()
        .w_full()
        .gap_1()
        .p_2()
        .bg(move || theme().card)
        .rounded(move || theme().radius)
        .child(when(
            move || group.with(|group| group.title.is_some()),
            move || {
                system_row(
                    computed(move || SystemRow::Note {
                        text: group.with(|group| group.title.clone().unwrap_or_default()),
                        tone: SystemTone::Normal,
                    }),
                    RowSpace::Flow,
                    Rc::new(|_| {}),
                    Rc::new(|_| view().into_element()),
                )
            },
        ))
        .child(each(
            move || group.with(|vm| vm.rows.iter().cloned().enumerate().collect::<Vec<_>>()),
            |(index, row)| (*index, row.key()),
            move |item: ReadSignal<(usize, SystemRow)>, _: ReadSignal<usize>| {
                system_row(
                    computed(move || item.with(|(_, row)| row.clone())),
                    RowSpace::Flow,
                    apply.clone(),
                    plot.clone(),
                )
            },
        ))
}

/// Points/scroll adapter. The card list itself, all controls and an
/// optional graph for each metric come from the same shared System plan.
pub fn system_page(
    plan: Memo<SystemPlan>,
    columns: Memo<u16>,
    actions: impl IntoElement + 'static,
    plot: impl Fn(TimelineMetric) -> AnyElement + 'static,
    apply: impl Fn(SystemIntent) + 'static,
) -> impl IntoElement {
    let apply: Apply = Rc::new(apply);
    let plot: Plot = Rc::new(plot);
    view()
        .test_id("nsh-system")
        .min_w_0()
        .min_h_0()
        .flex_1()
        .gap_2()
        .child(system_row(
            computed(move || plan.with(|plan| plan.navigation.clone())),
            RowSpace::Flow,
            apply.clone(),
            plot.clone(),
        ))
        .child(
            scroll()
                .test_id("nsh-system-report")
                .flex_1()
                .min_h_0()
                .min_w_0()
                .child(
                    view()
                        .flex_col()
                        .w_full()
                        .min_w_0()
                        .gap_2()
                        .child(actions)
                        .child(group_cards(plan, false, apply.clone(), plot.clone()))
                        .child(
                            view()
                                .grid()
                                .grid_cols(move || columns.get())
                                .gap_2()
                                .w_full()
                                .min_w_0()
                                .child(group_cards(plan, true, apply, plot)),
                        ),
                ),
        )
}

fn group_cards(
    plan: Memo<SystemPlan>,
    metrics: bool,
    apply: Apply,
    plot: Plot,
) -> impl IntoElement {
    each(
        move || {
            plan.with(|plan| {
                plan.groups
                    .iter()
                    .enumerate()
                    .filter(|(_, group)| group.metric.is_some() == metrics)
                    .map(|(index, group)| (plan.section, index, group.clone()))
                    .collect::<Vec<_>>()
            })
        },
        |(section, index, group)| (crate::bridge::section_token(*section), *index, group.metric),
        move |item: ReadSignal<(SystemPageSection, usize, SystemGroup)>, _: ReadSignal<usize>| {
            card(
                computed(move || item.with(|(_, _, group)| group.clone())),
                apply.clone(),
                plot.clone(),
            )
        },
    )
}

/// Admit only whole controls. An elided label remains informational so
/// a narrow terminal cannot trigger a hidden section or statistic.
pub(crate) fn cell_rows(row: &SystemRow, columns: usize) -> Vec<SystemRow> {
    match row {
        SystemRow::Choices(choices) => {
            let mut rows = Vec::new();
            let mut line = Vec::new();
            let mut used = 0;
            for choice in choices {
                let label = choice.text();
                let width = one_line(&label).width();
                if used + width + usize::from(!line.is_empty()) * 2 > columns && !line.is_empty() {
                    rows.push(SystemRow::Choices(std::mem::take(&mut line)));
                    used = 0;
                }
                if width > columns {
                    rows.push(SystemRow::Note {
                        text: clip(&label, columns).into_owned(),
                        tone: SystemTone::Quiet,
                    });
                    continue;
                }
                used += width + usize::from(!line.is_empty()) * 2;
                let mut choice = choice.clone();
                choice.label = one_line(&choice.label).into_owned();
                choice.value = choice.value.map(|v| one_line(&v).into_owned());
                line.push(choice);
            }
            if !line.is_empty() {
                rows.push(SystemRow::Choices(line));
            }
            rows
        }
        SystemRow::Plot(_) => vec![row.clone()],
        SystemRow::Fact { tone, .. } | SystemRow::Note { tone, .. } => wrap(&row.text(), columns)
            .map(|text| SystemRow::Note { text, tone: *tone })
            .collect(),
    }
}

#[must_use]
pub(crate) fn screen_text(vm: &ViewModel, row: &SystemRow, columns: usize) -> String {
    if let SystemRow::Plot(metric) = row {
        return plot_cells(vm, *metric, columns);
    }
    clip(&row.text(), columns).into_owned()
}

fn plot_cells(vm: &ViewModel, metric: TimelineMetric, columns: usize) -> String {
    let Some(card) = vm
        .dashboard
        .as_ref()
        .and_then(|dashboard| dashboard.card(metric))
    else {
        return clip(t("dashboard.unavailable"), columns).into_owned();
    };
    let traces = Traces::single(&card.samples);
    if let Some(key) = traces.status_key() {
        return clip(t(key), columns).into_owned();
    }
    render_trace(
        &card.samples,
        traces.span(),
        traces.span(),
        card.y_ceiling(),
        columns.min(72),
    )
}

pub fn terminal_system_row(
    model: Signal<Rc<ViewModel>>,
    row: Memo<SystemRow>,
    columns: impl Fn() -> usize + 'static,
    height: Points,
    apply: impl Fn(SystemIntent) + 'static,
) -> impl IntoElement {
    let columns = Rc::new(columns);
    let plot: Plot = Rc::new(move |metric| {
        let columns = columns.clone();
        text(move || model.with(|vm| plot_cells(vm, metric, columns())))
            .h(height)
            .number_of_lines(1)
            .text_color(move || {
                chart_ink(model.with(|vm| {
                    vm.dashboard
                        .as_ref()
                        .and_then(|d| d.card(metric))
                        .map(|card| card.ink())
                }))
            })
            .into_element()
    });
    system_row(row, RowSpace::Cells(height), Rc::new(apply), plot)
}
