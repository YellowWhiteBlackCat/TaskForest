//! Column-visibility bar (GPUI columns dropdown, text form): one
//! checkable toggle per contract column, visible columns carrying
//! the active marker; the identity column and policy-hidden Swap
//! stay disabled through the session guard.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::publish;
use crate::bridge::{ColumnToggleView, ProcRow, SharedSession, ViewModel, borrow_session};

/// Column toggles + close, visible while the columns bar is open.
pub(crate) fn columns_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let list_model = bar_model;
    when(move || bar_model.get().column_toggles.is_some(), {
        let toggle_session_outer = bar_session.clone();
        let close_session_outer = bar_session.clone();
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(text(t("proc.choose_columns")).text_color(move || theme().foreground))
                .child(view().flex_row().gap_2().child(each(
                    move || list_model.get().column_toggles.clone().unwrap_or_default(),
                    |toggle: &ColumnToggleView| toggle.token.to_owned(),
                    {
                        let toggle_session = toggle_session_outer.clone();
                        move |item: ReadSignal<ColumnToggleView>, _index: ReadSignal<usize>| {
                            let press_session = toggle_session.clone();
                            nsh_base::button()
                                .on_press({
                                    let press_session = press_session.clone();
                                    move || {
                                        let token = item.get().token;
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.toggle_column(token);
                                        }
                                        publish(&press_session, bar_model, bar_rows, bar_search);
                                    }
                                })
                                .child(
                                    text(move || {
                                        let toggle = item.get();
                                        let marker = if toggle.hidden { "" } else { "▸ " };
                                        format!("{marker}{}", toggle.label)
                                    })
                                    .text_color(move || theme().foreground),
                                )
                        }
                    },
                )))
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = close_session_outer.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.close_columns();
                                }
                                publish(&press_session, bar_model, bar_rows, bar_search);
                            }
                        })
                        .child(text(t("common.close")).text_color(move || theme().foreground)),
                )
        }
    })
}
