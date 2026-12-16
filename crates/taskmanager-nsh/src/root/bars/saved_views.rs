//! Saved-views bar (GPUI dashboard SavedViews panel, text form):
//! preset review rows with Apply/Remove, save-current, and the
//! clipboard JSON import/export transfer lane.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_shell::saved_views::SavedViewTransferFeedback;

use super::publish;
use taskmanager_nsh_surface::bridge::{
    ProcRow, SavedViewRowView, SharedSession, ViewModel, borrow_session,
};

/// The four bar signals every control republishes through.
#[derive(Clone)]
struct ViewSignals {
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
}

fn preset_row(row: SavedViewRowView, signals: ViewSignals) -> impl IntoElement {
    let id = row.id;
    let apply_signals = signals.clone();
    let mut controls = view().flex_row().flex_wrap().gap_2().child(
        crate::root::action_button()
            .on_press({
                let press_session = apply_signals.session.clone();
                move || {
                    {
                        let mut guard = borrow_session(&press_session);
                        guard.apply_saved_view(id);
                    }
                    publish(
                        &press_session,
                        apply_signals.model,
                        apply_signals.rows,
                        apply_signals.search,
                    );
                }
            })
            .child(text(t("common.apply")).text_color(move || theme().foreground)),
    );
    if !row.built_in {
        controls = controls.child(
            crate::root::action_button()
                .on_press({
                    let press_session = signals.session.clone();
                    move || {
                        {
                            let mut guard = borrow_session(&press_session);
                            guard.remove_saved_view(id);
                        }
                        publish(&press_session, signals.model, signals.rows, signals.search);
                    }
                })
                .child(text(t("common.remove")).text_color(move || theme().foreground)),
        );
    }
    view()
        .flex_col()
        .gap_2()
        .child(text(row.title).text_color(move || theme().foreground))
        .child(text(row.detail).text_color(move || theme().foreground))
        .child(text(row.hidden_text).text_color(move || theme().foreground))
        .child(controls)
}

/// Saved-views bar: help line, transfer/save actions, feedback and
/// notice lines, then one control block per preset.
pub(crate) fn saved_views_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let signals = ViewSignals {
        session: bar_session.clone(),
        model: bar_model,
        rows: bar_rows,
        search: bar_search,
    };
    when(move || bar_model.get().saved_views.is_some(), {
        let list_model = bar_model;
        let action_signals = signals.clone();
        let close_signals = signals.clone();
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(text(t("saved_views.help")).text_color(move || theme().foreground))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = action_signals.session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.save_current_saved_view();
                                        }
                                        publish(
                                            &press_session,
                                            action_signals.model,
                                            action_signals.rows,
                                            action_signals.search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("saved_views.save_current"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = action_signals.session.clone();
                                    move || {
                                        let done_session = press_session.clone();
                                        let done_model = action_signals.model;
                                        let done_rows = action_signals.rows;
                                        let done_search = action_signals.search;
                                        spawn(async move {
                                            let text = clipboard_text().await;
                                            {
                                                let mut guard = borrow_session(&done_session);
                                                if text.trim().is_empty() {
                                                    guard.record_saved_view_transfer_feedback(
                                                        SavedViewTransferFeedback::ClipboardEmpty,
                                                    );
                                                } else {
                                                    guard.import_saved_views_text(&text);
                                                }
                                            }
                                            publish(
                                                &done_session,
                                                done_model,
                                                done_rows,
                                                done_search,
                                            );
                                        });
                                    }
                                })
                                .child(
                                    text(t("common.import")).text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = action_signals.session.clone();
                                    move || {
                                        let exported = {
                                            let guard = borrow_session(&press_session);
                                            guard.export_saved_views_text()
                                        };
                                        match exported {
                                            Ok(text) => {
                                                let done_session = press_session.clone();
                                                let done_model = action_signals.model;
                                                let done_rows = action_signals.rows;
                                                let done_search = action_signals.search;
                                                spawn(async move {
                                                    let _ = set_clipboard_text(text).await;
                                                    {
                                                        let mut guard =
                                                            borrow_session(&done_session);
                                                        guard.record_saved_view_export(true);
                                                    }
                                                    publish(
                                                        &done_session,
                                                        done_model,
                                                        done_rows,
                                                        done_search,
                                                    );
                                                });
                                            }
                                            Err(_) => {
                                                {
                                                    let mut guard = borrow_session(&press_session);
                                                    guard.record_saved_view_export(false);
                                                }
                                                publish(
                                                    &press_session,
                                                    action_signals.model,
                                                    action_signals.rows,
                                                    action_signals.search,
                                                );
                                            }
                                        }
                                    }
                                })
                                .child(
                                    text(t("common.export")).text_color(move || theme().foreground),
                                ),
                        )
                        .child(when(
                            move || {
                                action_signals
                                    .model
                                    .get()
                                    .saved_view_transfer_feedback
                                    .is_some()
                            },
                            {
                                let shown_model = action_signals.model;
                                move || {
                                    text(move || {
                                        shown_model
                                            .get()
                                            .saved_view_transfer_feedback
                                            .clone()
                                            .unwrap_or_default()
                                    })
                                    .text_color(move || theme().foreground)
                                }
                            },
                        ))
                        .child(when(
                            move || action_signals.model.get().saved_view_notice.is_some(),
                            {
                                let shown_model = action_signals.model;
                                move || {
                                    text(move || {
                                        shown_model
                                            .get()
                                            .saved_view_notice
                                            .clone()
                                            .unwrap_or_default()
                                    })
                                    .text_color(move || theme().foreground)
                                }
                            },
                        )),
                )
                .child(each(
                    move || list_model.get().saved_views.clone().unwrap_or_default(),
                    |row: &SavedViewRowView| row.id.to_string(),
                    {
                        let row_signals = signals.clone();
                        move |item: ReadSignal<SavedViewRowView>, _index: ReadSignal<usize>| {
                            preset_row(item.get(), row_signals.clone())
                        }
                    },
                ))
                .child(
                    crate::root::action_button()
                        .on_press({
                            let press_session = close_signals.session.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.close_saved_views();
                                }
                                publish(
                                    &press_session,
                                    close_signals.model,
                                    close_signals.rows,
                                    close_signals.search,
                                );
                            }
                        })
                        .child(text(t("common.close")).text_color(move || theme().foreground)),
                )
        }
    })
}
