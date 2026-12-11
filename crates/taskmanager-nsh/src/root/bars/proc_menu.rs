//! Applications process-menu action rows (GPUI `build_proc_menu`
//! parity, text form): batch verbs, tree end, and the Copy group
//! under the selected-row action bar.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::{publish, spawn_confirm_dialog};
use crate::bridge::{
    PageKind, ProcCopyField, ProcRow, ProcessBatchAction, SharedSession, ViewModel, borrow_session,
};
use taskforest_core::core::process::PriorityTier;
#[cfg(target_os = "linux")]
use taskforest_core::core::process::ProcessSignal;

/// Applications batch-action button (GPUI process-menu Kill/Suspend/
/// Resume parity): arms or submits through the shell gate, then
/// offers the shared confirmation dialog when one is pending.
fn proc_batch_button(
    action: ProcessBatchAction,
    label_key: &'static str,
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    nsh_base::button()
        .on_press({
            let press_session = bar_session.clone();
            move || {
                {
                    let mut guard = borrow_session(&press_session);
                    guard.request_process_batch(action);
                }
                publish(&press_session, bar_model, bar_rows, bar_search);
                spawn_confirm_dialog(&press_session, bar_model, bar_rows, bar_search);
            }
        })
        .child(text(t(label_key)).text_color(move || theme().foreground))
}

/// Applications copy-field button (GPUI Win11-TM Copy group parity):
/// writes the selected field to the platform clipboard and folds the
/// typed feedback line, or the nothing-to-copy line.
fn proc_copy_button(
    field: ProcCopyField,
    label_key: &'static str,
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    nsh_base::button()
        .on_press({
            let press_session = bar_session.clone();
            move || {
                let (copy_text, what) = {
                    let guard = borrow_session(&press_session);
                    guard.selected_process_copy_text(field)
                };
                match copy_text {
                    None => {
                        let mut guard = borrow_session(&press_session);
                        guard.set_proc_action_feedback(Some(
                            t("hint.no_process_to_copy").replace("{}", what),
                        ));
                        publish(&press_session, bar_model, bar_rows, bar_search);
                    }
                    Some(text) => {
                        let done_session = press_session.clone();
                        let feedback = format!("{} {what}: {text}", t("hint.copied"));
                        spawn(async move {
                            let _ = set_clipboard_text(text).await;
                            {
                                let mut guard = borrow_session(&done_session);
                                guard.set_proc_action_feedback(Some(feedback));
                            }
                            publish(&done_session, bar_model, bar_rows, bar_search);
                        });
                    }
                }
            }
        })
        .child(text(t(label_key)).text_color(move || theme().foreground))
}

/// Applications batch-history copy button (GPUI process-menu
/// batch-history export parity): serializes the bounded audit
/// history as JSON for the platform clipboard, or folds the typed
/// export-failure line.
fn proc_batch_history_button(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    nsh_base::button()
        .on_press({
            let press_session = bar_session.clone();
            move || {
                let exported = {
                    let guard = borrow_session(&press_session);
                    guard.export_batch_history_text()
                };
                match exported {
                    Ok(text) => {
                        let done_session = press_session.clone();
                        let feedback = format!("{}: {}", t("hint.copied"), t("proc.batch_history"));
                        spawn(async move {
                            let _ = set_clipboard_text(text).await;
                            {
                                let mut guard = borrow_session(&done_session);
                                guard.set_proc_action_feedback(Some(feedback));
                            }
                            publish(&done_session, bar_model, bar_rows, bar_search);
                        });
                    }
                    Err(error) => {
                        let mut guard = borrow_session(&press_session);
                        guard.set_proc_action_feedback(Some(format!(
                            "{}: {error}",
                            t("proc.batch_history_export_failed")
                        )));
                        publish(&press_session, bar_model, bar_rows, bar_search);
                    }
                }
            }
        })
        .child(text(t("proc.batch_history")).text_color(move || theme().foreground))
}

/// Linux signal button (GPUI `Send SIG…` group parity; platform-axis
/// gate only, labels verbatim from GPUI).
#[cfg(target_os = "linux")]
fn proc_signal_button(
    label: &'static str,
    signal: ProcessSignal,
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    nsh_base::button()
        .on_press({
            let press_session = bar_session.clone();
            move || {
                {
                    let mut guard = borrow_session(&press_session);
                    guard.request_process_signal(signal);
                }
                publish(&press_session, bar_model, bar_rows, bar_search);
            }
        })
        .child(text(label).text_color(move || theme().foreground))
}

/// Batch/tree/copy rows shown when an Applications row is selected.
pub(crate) fn proc_action_rows(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    when(
        move || {
            let bound = bar_model.get();
            bound.page == PageKind::Applications && bound.selected_pid.is_some()
        },
        {
            let press_session = bar_session.clone();
            let press_model = bar_model;
            let press_rows = bar_rows;
            let press_search = bar_search;
            let feedback_model = bar_model;
            move || {
                let mut tail_row = view()
                    .flex_row()
                    .gap_2()
                    .child(
                        nsh_base::button()
                            .on_press({
                                let press_session = press_session.clone();
                                move || {
                                    {
                                        let mut guard = borrow_session(&press_session);
                                        guard.request_reveal_selected();
                                    }
                                    publish(&press_session, press_model, press_rows, press_search);
                                }
                            })
                            .child(
                                text(t("proc.open_location"))
                                    .text_color(move || theme().foreground),
                            ),
                    )
                    .child(
                        nsh_base::button()
                            .on_press({
                                let press_session = press_session.clone();
                                move || {
                                    {
                                        let mut guard = borrow_session(&press_session);
                                        guard.request_search_online_selected();
                                    }
                                    publish(&press_session, press_model, press_rows, press_search);
                                }
                            })
                            .child(
                                text(t("proc.search_online"))
                                    .text_color(move || theme().foreground),
                            ),
                    );
                #[cfg(target_os = "linux")]
                {
                    for (label, signal) in [
                        ("Send SIGHUP", ProcessSignal::Hangup),
                        ("Send SIGINT", ProcessSignal::Interrupt),
                        ("Send SIGUSR1", ProcessSignal::User1),
                        ("Send SIGUSR2", ProcessSignal::User2),
                    ] {
                        tail_row = tail_row.child(proc_signal_button(
                            label,
                            signal,
                            press_session.clone(),
                            press_model,
                            press_rows,
                            press_search,
                        ));
                    }
                }
                view()
                    .flex_col()
                    .gap_2()
                    .child(
                        view()
                            .flex_row()
                            .gap_2()
                            .child(
                                nsh_base::button()
                                    .on_press({
                                        let press_session = press_session.clone();
                                        move || {
                                            {
                                                let mut guard = borrow_session(&press_session);
                                                guard.request_process_tree_end();
                                            }
                                            publish(
                                                &press_session,
                                                press_model,
                                                press_rows,
                                                press_search,
                                            );
                                            spawn_confirm_dialog(
                                                &press_session,
                                                press_model,
                                                press_rows,
                                                press_search,
                                            );
                                        }
                                    })
                                    .child(
                                        text(t("proc.end_process_tree"))
                                            .text_color(move || theme().foreground),
                                    ),
                            )
                            .child(proc_batch_button(
                                ProcessBatchAction::Kill,
                                "proc.kill",
                                press_session.clone(),
                                press_model,
                                press_rows,
                                press_search,
                            ))
                            .child(proc_batch_button(
                                ProcessBatchAction::Suspend,
                                "proc.suspend",
                                press_session.clone(),
                                press_model,
                                press_rows,
                                press_search,
                            ))
                            .child(proc_batch_button(
                                ProcessBatchAction::Resume,
                                "proc.resume",
                                press_session.clone(),
                                press_model,
                                press_rows,
                                press_search,
                            ))
                            .child(proc_batch_button(
                                ProcessBatchAction::SetPriority(PriorityTier::High),
                                PriorityTier::High.i18n_key(),
                                press_session.clone(),
                                press_model,
                                press_rows,
                                press_search,
                            ))
                            .child(proc_batch_button(
                                ProcessBatchAction::SetPriority(PriorityTier::Normal),
                                PriorityTier::Normal.i18n_key(),
                                press_session.clone(),
                                press_model,
                                press_rows,
                                press_search,
                            ))
                            .child(proc_batch_button(
                                ProcessBatchAction::SetPriority(PriorityTier::Low),
                                PriorityTier::Low.i18n_key(),
                                press_session.clone(),
                                press_model,
                                press_rows,
                                press_search,
                            ))
                            .child(proc_batch_button(
                                ProcessBatchAction::SetEfficiencyMode(true),
                                "proc.efficiency_mode",
                                press_session.clone(),
                                press_model,
                                press_rows,
                                press_search,
                            ))
                            .child(proc_batch_history_button(
                                press_session.clone(),
                                press_model,
                                press_rows,
                                press_search,
                            )),
                    )
                    .child(
                        view()
                            .flex_row()
                            .gap_2()
                            .child(proc_copy_button(
                                ProcCopyField::Name,
                                "menu.copy_name",
                                press_session.clone(),
                                press_model,
                                press_rows,
                                press_search,
                            ))
                            .child(proc_copy_button(
                                ProcCopyField::Pid,
                                "menu.copy_pid",
                                press_session.clone(),
                                press_model,
                                press_rows,
                                press_search,
                            ))
                            .child(proc_copy_button(
                                ProcCopyField::Cmdline,
                                "menu.copy_command_line",
                                press_session.clone(),
                                press_model,
                                press_rows,
                                press_search,
                            ))
                            .child(when(
                                move || feedback_model.get().proc_action_feedback.is_some(),
                                {
                                    let shown_model = feedback_model;
                                    move || {
                                        text(move || {
                                            shown_model
                                                .get()
                                                .proc_action_feedback
                                                .clone()
                                                .unwrap_or_default()
                                        })
                                        .text_color(move || theme().foreground)
                                    }
                                },
                            ))
                            .child(tail_row),
                    )
            }
        },
    )
}
