//! Alert event-center bar (GPUI dashboard Events panel, text form):
//! All/Active/Cleared filter pills, mark-all-read, clear, and the
//! reversed transition rows.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::publish;
use taskmanager_nsh_surface::bridge::{
    EventFilter, ProcRow, SharedSession, ViewModel, borrow_session,
};

/// Event-center bar: filters + mark/clear actions over the typed
/// transition rows, or the empty line when nothing matches.
pub(crate) fn alert_events_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let shown_model = bar_model;
    when(move || bar_model.get().alert_events.is_some(), {
        let list_model = bar_model;
        let mark_session = bar_session.clone();
        let mark_model = bar_model;
        let mark_rows = bar_rows;
        let mark_search = bar_search;
        move || {
            let press_session = mark_session.clone();
            view()
                .flex_col()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(each(
                            move || {
                                [EventFilter::All, EventFilter::Active, EventFilter::Cleared]
                                    .to_vec()
                            },
                            |filter| filter.token().to_owned(),
                            {
                                let filter_session = press_session.clone();
                                move |item: ReadSignal<EventFilter>, _index: ReadSignal<usize>| {
                                    let filter_session = filter_session.clone();
                                    crate::root::action_button()
                                        .on_press({
                                            let filter_session = filter_session.clone();
                                            move || {
                                                let filter = item.get();
                                                {
                                                    let mut guard = borrow_session(&filter_session);
                                                    guard.set_events_filter(filter);
                                                }
                                                publish(
                                                    &filter_session,
                                                    mark_model,
                                                    mark_rows,
                                                    mark_search,
                                                );
                                            }
                                        })
                                        .child(
                                            text(move || {
                                                let filter = item.get();
                                                let marker = if list_model.get().alert_events_filter
                                                    == filter.token()
                                                {
                                                    "▸ "
                                                } else {
                                                    ""
                                                };
                                                format!("{marker}{}", t(filter.label_key()))
                                            })
                                            .text_color(move || theme().foreground),
                                        )
                                }
                            },
                        ))
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = press_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.mark_all_events_read();
                                        }
                                        publish(&press_session, mark_model, mark_rows, mark_search);
                                    }
                                })
                                .child(
                                    text(t("events.mark_all_read"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = press_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.clear_alert_events();
                                        }
                                        publish(&press_session, mark_model, mark_rows, mark_search);
                                    }
                                })
                                .child(
                                    text(t("common.clear")).text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = press_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.close_alert_events();
                                        }
                                        publish(&press_session, mark_model, mark_rows, mark_search);
                                    }
                                })
                                .child(
                                    text(t("common.close")).text_color(move || theme().foreground),
                                ),
                        ),
                )
                .child(
                    text(move || {
                        let bound = shown_model.get();
                        match &bound.alert_events {
                            Some(rows) if rows.is_empty() => t("events.empty").to_owned(),
                            Some(rows) => rows.join("\n"),
                            None => String::new(),
                        }
                    })
                    .text_color(move || theme().foreground),
                )
        }
    })
}
