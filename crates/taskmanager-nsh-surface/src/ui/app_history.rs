//! The 0.6.x history page as one NSH component. The host only supplies
//! the compact-column policy and line metrics, not a second replay UI.

use std::rc::Rc;
use std::sync::Arc;

use nsh_base::theme;
use nsh_core::prelude::*;
use taskforest_core::core::history::HistoryWindow;
use taskmanager_application::i18n::{history_window_label, t};

use crate::bridge::app_history::{HistoryAction, HistoryRowView, HistoryView};

#[derive(Clone, Copy)]
enum Column {
    Application,
    Cpu,
    Memory,
    Count,
    Trend,
}

impl Column {
    const ALL: [Self; 5] = [
        Self::Application,
        Self::Cpu,
        Self::Memory,
        Self::Count,
        Self::Trend,
    ];

    fn label(self) -> &'static str {
        t(match self {
            Self::Application => "common.name",
            Self::Cpu => "history.application.peak_cpu",
            Self::Memory => "history.application.peak_memory",
            Self::Count => "history.application.peak_processes",
            Self::Trend => "history.application.cpu_trend",
        })
    }

    fn value(self, row: &HistoryRowView) -> String {
        match self {
            Self::Application => format!("{} · {}", row.name, row.identity_label),
            Self::Cpu => row.peak_cpu.clone(),
            Self::Memory => row.peak_memory.clone(),
            Self::Count => row.peak_processes.clone(),
            Self::Trend => row.trend.clone(),
        }
    }
}

/// Text export does not define another layout vocabulary or column order.
#[must_use]
pub fn record_text(row: &HistoryRowView) -> String {
    Column::ALL
        .into_iter()
        .map(|col| match col {
            Column::Application => col.value(row),
            _ => format!("{}: {}", col.label(), col.value(row)),
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

#[derive(Clone, Copy)]
pub struct HistoryLayout {
    pub compact: Memo<bool>,
    pub cell_height: Option<Points>,
}

type Apply = Rc<dyn Fn(HistoryAction)>;

pub fn app_history(
    model: Memo<Arc<HistoryView>>,
    layout: HistoryLayout,
    apply: impl Fn(HistoryAction) + 'static,
) -> impl IntoElement {
    let apply: Apply = Rc::new(apply);
    let windows = HistoryWindow::ALL.map(|window| {
        let compact = layout.compact;
        let label = move || {
            if compact.get() {
                window.compact_token()
            } else {
                history_window_label(window)
            }
        };
        let choose = control(
            window.i18n_key(),
            label,
            layout,
            apply.clone(),
            HistoryAction::SelectWindow(window),
        );
        choose
            .selected(move || model.with(|vm| vm.window == window))
            .disabled(move || !model.with(|vm| vm.replay_enabled))
            .bg(move || {
                if model.with(|vm| vm.window == window) {
                    theme().secondary
                } else {
                    theme().card
                }
            })
    });
    scroll()
        .test_id("nsh-history-page")
        .flex_1()
        .min_h_0()
        .min_w_0()
        .child(
            view()
                .flex_col()
                .min_w_0()
                .child(text(t("history.application.title")).text_color(move || theme().foreground))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_1()
                        .children(windows)
                        .child(
                            control(
                                "nsh-history-refresh",
                                || t("perf.replay.refresh"),
                                layout,
                                apply.clone(),
                                HistoryAction::Refresh,
                            )
                            .disabled(move || !model.with(|vm| vm.replay_enabled)),
                        ),
                )
                .child(when(
                    move || model.with(|vm| vm.refreshing),
                    move || {
                        text(move || model.with(|vm| vm.refreshing_label()))
                            .text_color(move || theme().muted_foreground)
                    },
                ))
                .child(when(
                    move || model.with(|vm| vm.notice.is_some()),
                    move || {
                        text(move || model.with(|vm| vm.notice.clone().unwrap_or_default()))
                            .text_color(move || theme().muted_foreground)
                    },
                ))
                .child(page_controls(model, layout, apply))
                .child(when(
                    move || !layout.compact.get() && model.with(|vm| !vm.rows.is_empty()),
                    move || column_line(|col| col.label().to_owned(), layout, true),
                ))
                .child(each(
                    move || model.with(|vm| vm.rows.clone()),
                    |row: &HistoryRowView| row.id.clone(),
                    move |row: ReadSignal<HistoryRowView>, _| {
                        view().min_w_0().child(
                            when(
                                move || layout.compact.get(),
                                move || {
                                    text(move || row.with(record_text))
                                        .text_color(move || theme().foreground)
                                        .selectable(true)
                                },
                            )
                            .otherwise(move || {
                                column_line(move |col| row.with(|vm| col.value(vm)), layout, false)
                            }),
                        )
                    },
                )),
        )
}

fn control(
    id: &str,
    label: impl Fn() -> &'static str + 'static,
    layout: HistoryLayout,
    apply: Apply,
    action: HistoryAction,
) -> nsh_base::ButtonElement {
    let button = nsh_base::button()
        .test_id(id)
        .min_w_0()
        .bg(move || theme().card)
        .rounded(move || theme().radius)
        .hover(|s| s.bg(move || theme().muted))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
        .on_press(move || apply(action))
        .child(
            text(label)
                .number_of_lines(1)
                .text_color(move || theme().foreground),
        );
    if let Some(height) = layout.cell_height {
        button.h(height)
    } else {
        button.px_2().py_1()
    }
}

fn page_controls(
    model: Memo<Arc<HistoryView>>,
    layout: HistoryLayout,
    apply: Apply,
) -> impl IntoElement {
    when(
        move || model.with(|vm| vm.page_count > 1),
        move || {
            view()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .child(
                    control(
                        "nsh-history-prev",
                        || t("prop.previous_page"),
                        layout,
                        apply.clone(),
                        HistoryAction::PreviousPage,
                    )
                    .disabled(move || model.with(|vm| vm.current_page == 0)),
                )
                .child(
                    text(move || {
                        model.with(|vm| format!("{}/{}", vm.current_page + 1, vm.page_count))
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(
                    control(
                        "nsh-history-next",
                        || t("prop.next_page"),
                        layout,
                        apply.clone(),
                        HistoryAction::NextPage,
                    )
                    .disabled(move || {
                        model.with(|vm| vm.current_page.saturating_add(1) >= vm.page_count)
                    }),
                )
        },
    )
}

fn column_line(
    label: impl Fn(Column) -> String + Copy + 'static,
    layout: HistoryLayout,
    header: bool,
) -> impl IntoElement {
    let row = view()
        .flex_row()
        .gap_1()
        .min_w_0()
        .children(Column::ALL.map(|col| {
            text(move || label(col))
                .flex_1()
                .min_w_0()
                .number_of_lines(1)
                .selectable(!header)
                .text_color(move || {
                    if header {
                        theme().muted_foreground
                    } else {
                        theme().foreground
                    }
                })
        }));
    if let Some(height) = layout.cell_height {
        row.h(height)
    } else {
        row.py_1()
    }
}
