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
    ContainerRow, ContainerSurface, SystemChoice, SystemGroup, SystemIntent, SystemPlan, SystemRow,
    SystemTone, ViewModel,
};
use crate::snapshot::cells::{clip, wrap};
use crate::text::one_line;
use crate::ui::performance::chart_ink;
use crate::ui::primitives::{
    FACT_ICON_GLYPH, FACT_ICON_SLOT, FACT_ROW_HEIGHT, FACT_ROW_TEST_ID, fact_tone_color,
    font_weight, icon_glyph, icon_row, style_pill_button, surface_card,
};
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, FONT_WEIGHT_MEDIUM};
use taskmanager_ui_contract::{FactTone, IconId};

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
        RowSpace::Flow => style_pill_button(button, selected),
        RowSpace::Cells(height) => button.h(height).flex_shrink_0(),
    };
    let label_text = move || {
        item.with(|choice| match space {
            RowSpace::Flow => match &choice.value {
                Some(value) => format!("{} {value}", choice.label),
                None => choice.label.clone(),
            },
            RowSpace::Cells(_) => choice.text(),
        })
    };
    button.child(
        text(label_text)
            .number_of_lines(1)
            .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
            .text_color(move || {
                if matches!(space, RowSpace::Flow) && selected() {
                    return theme().primary_foreground;
                }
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

/// The System page's own navigation band, mounted in the shared header
/// line beside the page title.
///
/// The tabs are the page's OWN navigation, so they belong on the same line
/// as the page title: a page that spends a second row on its own tabs
/// pushes its content down by a whole line on every window size. The
/// shared chrome mounts this band; the page body never repeats it.
pub fn system_navigation_band(
    plan: Memo<SystemPlan>,
    apply: impl Fn(SystemIntent) + 'static,
) -> impl IntoElement {
    let apply: Apply = Rc::new(apply);
    let navigation = computed(move || plan.with(|plan| plan.navigation.clone()));
    system_row(
        navigation,
        RowSpace::Flow,
        apply,
        Rc::new(|_| view().into_element()),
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

/// The System Health panel: the owner's typed groups as icon-led rows.
///
/// The panel used to flatten every group into one text blob, so a reader
/// had to parse a paragraph to find one filesystem's status. The typed
/// groups already separate the title from its facts, so the panel shows
/// them as a list: a mark per fact family, the fact's label, and its
/// value on a shared right edge.
pub fn health_panel(groups: Memo<Vec<SystemGroup>>) -> impl IntoElement {
    view()
        .test_id("nsh-health")
        .min_w_0()
        .min_h_0()
        .flex_1()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .flex_shrink_0()
                .child(
                    view()
                        .flex_shrink_0()
                        .w(px(20.0))
                        .h(px(20.0))
                        .rounded_full()
                        .bg(move || fact_tone_color(FactTone::Health).opacity(0.16))
                        .items_center()
                        .justify_center()
                        .child(icon_glyph(
                            IconId::Health,
                            || px(12.0),
                            || fact_tone_color(FactTone::Health),
                        )),
                )
                .child(
                    text(t("health.title"))
                        .font_weight(font_weight(FONT_WEIGHT_HEADER))
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            view()
                .test_id("nsh-health-body")
                .min_w_0()
                .min_h_0()
                .flex_1()
                .children(groups.get().into_iter().map(health_group)),
        )
}

/// The Containers panel: the owner's typed rows as icon-led rows.
///
/// Each container is one row: its runtime's mark, its name, and its
/// measured facts on a shared right edge. The panel used to flatten
/// every container into one separated text line, so a reader had to
/// know the field order to read it.
pub fn containers_panel(surface: Memo<Option<ContainerSurface>>) -> impl IntoElement {
    view()
        .test_id("nsh-containers")
        .min_w_0()
        .min_h_0()
        .flex_1()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .flex_shrink_0()
                .child(
                    view()
                        .flex_shrink_0()
                        .w(px(20.0))
                        .h(px(20.0))
                        .rounded_full()
                        .bg(move || fact_tone_color(FactTone::Process).opacity(0.16))
                        .items_center()
                        .justify_center()
                        .child(icon_glyph(
                            IconId::Docker,
                            || px(12.0),
                            || fact_tone_color(FactTone::Process),
                        )),
                )
                .child(
                    text(t("tab.containers"))
                        .font_weight(font_weight(FONT_WEIGHT_HEADER))
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            view()
                .test_id("nsh-containers-body")
                .min_w_0()
                .min_h_0()
                .flex_1()
                .child(
                    view()
                        .flex_col()
                        .min_w_0()
                        .gap_2()
                        .child(when(
                            move || {
                                surface.with(|surface| {
                                    surface
                                        .as_ref()
                                        .is_some_and(|surface| !surface.state.is_empty())
                                })
                            },
                            move || {
                                text(move || {
                                    surface.with(|surface| {
                                        surface
                                            .as_ref()
                                            .map(|surface| surface.state.clone())
                                            .unwrap_or_default()
                                    })
                                })
                                .min_w_0()
                                .text_color(move || theme().muted_foreground)
                            },
                        ))
                        .child(each(
                            move || {
                                surface.with(|surface| {
                                    surface
                                        .as_ref()
                                        .map(|surface| surface.rows.clone())
                                        .unwrap_or_default()
                                })
                            },
                            |row: &ContainerRow| row.key.clone(),
                            |item: ReadSignal<ContainerRow>, _| container_row(item),
                        )),
                ),
        )
}

/// One container: its runtime's mark, its name and its measured facts.
fn container_row(row: ReadSignal<ContainerRow>) -> impl IntoElement {
    view()
        .test_id(FACT_ROW_TEST_ID)
        .h(px(FACT_ROW_HEIGHT))
        .flex_row()
        .items_center()
        .gap_2()
        .min_w_0()
        .w_full()
        .child(
            view()
                .flex_shrink_0()
                .w(px(FACT_ICON_SLOT))
                .h(px(FACT_ICON_SLOT))
                .rounded_full()
                .bg(move || fact_tone_color(FactTone::Process).opacity(0.16))
                .items_center()
                .justify_center()
                .child(icon_glyph(
                    IconId::Docker,
                    || px(FACT_ICON_GLYPH),
                    || fact_tone_color(FactTone::Process),
                )),
        )
        .child(
            text(move || row.with(|row| row.name.clone()))
                .min_w_0()
                .truncate()
                .number_of_lines(1)
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().foreground),
        )
        .child(
            text(move || row.with(|row| row.runtime.clone().unwrap_or_default()))
                .min_w_0()
                .truncate()
                .number_of_lines(1)
                .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || row.with(|row| row.cpu.clone()))
                .min_w_0()
                .truncate()
                .number_of_lines(1)
                .tabular_nums()
                .text_color(move || theme().foreground),
        )
        .child(
            text(move || row.with(|row| row.memory.clone()))
                .min_w_0()
                .truncate()
                .number_of_lines(1)
                .tabular_nums()
                .text_color(move || theme().foreground),
        )
        .child(
            text(move || row.with(|row| row.quota.clone()))
                .min_w_0()
                .flex_1()
                .truncate()
                .number_of_lines(1)
                .text_color(move || theme().muted_foreground),
        )
}

/// One health group: its title and its facts, each fact on ONE line.
fn health_group(group: SystemGroup) -> impl IntoElement {
    let title = group.title.clone();
    let rows = group.rows.clone();
    view()
        .flex_col()
        .min_w_0()
        .gap_1()
        .child(
            text(title.unwrap_or_default())
                .min_w_0()
                .truncate()
                .number_of_lines(1)
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .flex_col()
                .min_w_0()
                .gap_1()
                .children(rows.into_iter().map(health_fact)),
        )
}

/// One health fact: its label and its value, on one 22pt icon-led row.
fn health_fact(row: SystemRow) -> impl IntoElement {
    let (label, value, tone) = match row {
        SystemRow::Fact { label, value, tone } => (label, value, tone),
        SystemRow::Note { text, tone } => (text, String::new(), tone),
        SystemRow::Choices(_) | SystemRow::Plot(_) => {
            (String::new(), String::new(), SystemTone::Quiet)
        }
    };
    let tone = match tone {
        SystemTone::Normal => FactTone::Health,
        SystemTone::Quiet => FactTone::Load,
        SystemTone::Warning => FactTone::Health,
        SystemTone::Danger => FactTone::Health,
    };
    icon_row(
        Some(IconId::Health),
        Some(tone),
        move || label.clone(),
        move || value.clone(),
    )
    .test_id(FACT_ROW_TEST_ID)
}

fn card(group: Memo<SystemGroup>, apply: Apply, plot: Plot) -> impl IntoElement {
    let is_metric = group.with_untracked(|g| g.metric.is_some());
    let shell = surface_card().w_full().p_3().gap(px(6.0));
    let title = when(
        move || group.with(|group| group.title.is_some()),
        move || {
            text(move || group.with(|group| group.title.clone().unwrap_or_default()))
                .font_weight(font_weight(FONT_WEIGHT_HEADER))
                .text_color(move || theme().foreground)
        },
    );
    let rows = each(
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
    );
    if is_metric {
        shell.child(title).child(rows)
    } else {
        // Keep summary/control groups on compact horizontal lines so the
        // historical metric charts remain the dominant focus of the viewport.
        shell.p_2().child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(title)
                .child(rows),
        )
    }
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
        [0.0, card.y_ceiling()],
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
