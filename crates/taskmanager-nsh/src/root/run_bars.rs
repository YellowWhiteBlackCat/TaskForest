//! Dialog, diagnostic, Run Task, and CPU-affinity bars of the NSH root.
//!
//! Both bars own a draft input bound to bridge state; submission goes
//! through the shared shell/platform seams only.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskforest_core::core::setup::SetupScriptAction;
use taskmanager_application::i18n::t;

use super::{CompositionState, publish};

use taskmanager_nsh_surface::bridge::{ProcRow, Session, SharedSession, ViewModel, borrow_session};

fn draft_input() -> Input {
    let ime = use_context::<CompositionState>();
    let reset = move || {
        if let Some(state) = ime {
            state.0.set(false);
        }
    };
    cleanup(reset);
    nsh_base::input()
        .on_composition_change(move |event: &Composition| {
            if let Some(state) = ime {
                state.0.set(event.composing);
            }
        })
        .on_blur(reset)
}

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
                    draft_input()
                        .value(draft)
                        .test_id("nsh-run-draft")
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
                            crate::root::action_button()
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
                            crate::root::action_button()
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
                    draft_input()
                        .value(draft)
                        .test_id("nsh-affinity-draft")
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
                            crate::root::action_button()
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
                            crate::root::action_button()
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

/// Scroll only the explanation. The safe action is first in focus order
/// and both controls remain available even for a long batch confirmation.
pub(super) fn dialog_bar(ui: super::ShellUi) -> impl IntoElement {
    let model = ui.model;
    let frame = ui.frame;
    let cancel = ui.clone();
    view()
        .test_id("nsh-confirmation")
        .flex_1()
        .min_h_0()
        .p(move || px(frame.get().layout.page_padding))
        .child(
            view()
                .flex_1()
                .min_h_0()
                .gap_3()
                .p(move || px(frame.get().layout.page_padding))
                .bg(move || theme().card)
                .rounded(move || theme().radius)
                .child(
                    text(move || {
                        model.with(|vm| {
                            vm.overlay
                                .as_ref()
                                .map_or_else(String::new, |info| info.title.clone())
                        })
                    })
                    .test_id("nsh-confirm-title")
                    .number_of_lines(2u32)
                    .text_size(move || px(frame.get().size.section_title_font_size().0))
                    .text_color(move || theme().foreground),
                )
                .child(
                    scroll()
                        .test_id("nsh-confirm-body")
                        .flex_1()
                        .min_h_0()
                        .child(
                            text(move || {
                                model.with(|vm| {
                                    vm.overlay
                                        .as_ref()
                                        .map_or_else(String::new, |info| info.body.clone())
                                })
                            })
                            .selectable(true)
                            .text_color(move || theme().foreground),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .justify_end()
                        .gap_2()
                        .child(
                            super::action_button()
                                .test_id("nsh-cancel")
                                .on_press(move || cancel.dispatch(Session::dismiss_overlay))
                                .child(
                                    text(t("common.cancel")).text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            super::action_button()
                                .test_id("nsh-confirm")
                                .border_1()
                                .border_color(move || theme().destructive)
                                .on_press(move || ui.dispatch(Session::confirm_overlay))
                                .child(
                                    text(move || {
                                        model.with(|vm| {
                                            vm.overlay.as_ref().map_or_else(String::new, |info| {
                                                info.confirm_label.clone()
                                            })
                                        })
                                    })
                                    .text_color(move || theme().destructive),
                                ),
                        ),
                ),
        )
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
                            crate::root::action_button()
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
                            crate::root::action_button()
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
                            crate::root::action_button()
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
                            crate::root::action_button()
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
                            crate::root::action_button()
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
