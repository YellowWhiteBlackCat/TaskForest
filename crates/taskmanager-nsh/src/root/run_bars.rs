//! Dialog, diagnostic, Run Task, and CPU-affinity bars of the NSH root.
//!
//! Both bars own a draft input bound to bridge state; submission goes
//! through the shared shell/platform seams only.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskforest_core::core::setup::SetupScriptAction;
use taskmanager_application::i18n::t;

use super::publish;
use crate::bridge::{ProcRow, SharedSession, ViewModel, borrow_session};

pub(super) fn run_task_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    when(move || bar_model.get().run_task_active, {
        let shown_model = bar_model;
        let draft = signal(shown_model.get().run_draft.clone());
        let input_session = bar_session.clone();
        let run_session = bar_session.clone();
        let run_model = bar_model;
        let run_rows = bar_rows;
        let run_search = bar_search;
        let cancel_session = bar_session.clone();
        let cancel_model = bar_model;
        let cancel_rows = bar_rows;
        let cancel_search = bar_search;
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(
                    nsh_base::input()
                        .value(draft)
                        .placeholder(t("search.run_command"))
                        .on_change({
                            let input_session = input_session.clone();
                            move |text: &str| {
                                borrow_session(&input_session).set_run_draft(text);
                            }
                        }),
                )
                .child(
                    text(move || shown_model.get().run_error.unwrap_or_default())
                        .text_color(move || theme().destructive),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = run_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.submit_run_command();
                                        }
                                        publish(&press_session, run_model, run_rows, run_search);
                                    }
                                })
                                .child(
                                    text(t("common.run")).text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = cancel_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.close_run_task();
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
                                    text(t("common.cancel")).text_color(move || theme().foreground),
                                ),
                        ),
                )
        }
    })
}

pub(super) fn affinity_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    when(move || bar_model.get().affinity.is_some(), {
        let shown_model = bar_model;
        let draft = signal(shown_model.get().affinity_draft.clone());
        let input_session = bar_session.clone();
        let apply_session = bar_session.clone();
        let apply_model = bar_model;
        let apply_rows = bar_rows;
        let apply_search = bar_search;
        let close_session = bar_session.clone();
        let close_model = bar_model;
        let close_rows = bar_rows;
        let close_search = bar_search;
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(
                    text(move || shown_model.get().affinity.clone().unwrap_or_default())
                        .text_color(move || theme().foreground),
                )
                .child(
                    nsh_base::input()
                        .value(draft)
                        .placeholder(t("proc.affinity_mask"))
                        .on_change({
                            let input_session = input_session.clone();
                            move |text: &str| {
                                borrow_session(&input_session).set_affinity_draft(text);
                            }
                        }),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = apply_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.apply_affinity();
                                        }
                                        publish(
                                            &press_session,
                                            apply_model,
                                            apply_rows,
                                            apply_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("proc.affinity")).text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = close_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.close_affinity();
                                        }
                                        publish(
                                            &press_session,
                                            close_model,
                                            close_rows,
                                            close_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("common.close")).text_color(move || theme().foreground),
                                ),
                        ),
                )
        }
    })
}

pub(super) fn dialog_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    when(move || bar_model.get().overlay.is_some(), {
        let shown_model = bar_model;
        let confirm_session = bar_session.clone();
        let confirm_model = bar_model;
        let confirm_rows = bar_rows;
        let confirm_search = bar_search;
        let cancel_session = bar_session.clone();
        let cancel_model = bar_model;
        let cancel_rows = bar_rows;
        let cancel_search = bar_search;
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(
                    text(move || {
                        shown_model.get().overlay.map_or_else(String::new, |info| {
                            format!("{}\n{}", info.title, info.body)
                        })
                    })
                    .text_color(move || theme().foreground),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = confirm_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.confirm_overlay();
                                        }
                                        publish(
                                            &press_session,
                                            confirm_model,
                                            confirm_rows,
                                            confirm_search,
                                        );
                                    }
                                })
                                .child(
                                    text(move || {
                                        confirm_model
                                            .get()
                                            .overlay
                                            .map_or_else(String::new, |info| info.confirm_label)
                                    })
                                    .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = cancel_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.dismiss_overlay();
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
                                    text(t("common.cancel")).text_color(move || theme().foreground),
                                ),
                        ),
                )
        }
    })
}

pub(super) fn diagnostic_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    when(move || bar_model.get().diagnostic.is_some(), {
        let shown_model = bar_model;
        let export_session = bar_session.clone();
        let export_model = bar_model;
        let export_rows = bar_rows;
        let export_search = bar_search;
        let close_session = bar_session.clone();
        let close_model = bar_model;
        let close_rows = bar_rows;
        let close_search = bar_search;
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(
                    text(move || shown_model.get().diagnostic.clone().unwrap_or_default())
                        .text_color(move || theme().foreground),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = export_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.confirm_diagnostic();
                                        }
                                        publish(
                                            &press_session,
                                            export_model,
                                            export_rows,
                                            export_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("diagnostics.export"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = close_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.close_diagnostic();
                                        }
                                        publish(
                                            &press_session,
                                            close_model,
                                            close_rows,
                                            close_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("common.close")).text_color(move || theme().foreground),
                                ),
                        ),
                )
        }
    })
}

pub(super) fn first_run_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    when(move || bar_model.get().first_run.is_some(), {
        let shown_model = bar_model;
        let run_session = bar_session.clone();
        let run_model = bar_model;
        let run_rows = bar_rows;
        let run_search = bar_search;
        let revert_session = bar_session.clone();
        let revert_model = bar_model;
        let revert_rows = bar_rows;
        let revert_search = bar_search;
        let close_session = bar_session.clone();
        let close_model = bar_model;
        let close_rows = bar_rows;
        let close_search = bar_search;
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(
                    text(move || shown_model.get().first_run.clone().unwrap_or_default())
                        .text_color(move || theme().foreground),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = run_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.run_setup_action(SetupScriptAction::Run);
                                        }
                                        publish(&press_session, run_model, run_rows, run_search);
                                    }
                                })
                                .child(
                                    text(t("first_run.run_command"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = revert_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.run_setup_action(SetupScriptAction::Revert);
                                        }
                                        publish(
                                            &press_session,
                                            revert_model,
                                            revert_rows,
                                            revert_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("first_run.revert_command"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = close_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.close_first_run();
                                        }
                                        publish(
                                            &press_session,
                                            close_model,
                                            close_rows,
                                            close_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("common.close")).text_color(move || theme().foreground),
                                ),
                        ),
                )
        }
    })
}
