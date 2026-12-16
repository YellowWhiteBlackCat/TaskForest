//! Users-page controls: Disconnect/Lock buttons through the shell
//! session-control confirmation gate, the action-bar status line
//! (typed outcome feedback or selection hint), and the merged
//! sessions-source notice.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskforest_core::core::session::SessionControlAction;
use taskmanager_application::RefreshRequest;
use taskmanager_application::i18n::{session_control_action_label, t};

use super::{publish, spawn_confirm_dialog};
use taskmanager_nsh_surface::bridge::{
    PageKind, ProcRow, SharedSession, ViewModel, borrow_session,
};

fn session_control_button(
    action: SessionControlAction,
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let unavailable = move || {
        bar_model.with(|vm| {
            !vm.sessions
                .get(vm.list_cursor)
                .is_some_and(|row| row.anchor.is_some())
        })
    };
    crate::root::action_button()
        .disabled(unavailable)
        .on_press({
            let press_session = bar_session.clone();
            move || {
                {
                    let mut guard = borrow_session(&press_session);
                    guard.request_session_control(action);
                }
                publish(&press_session, bar_model, bar_rows, bar_search);
                spawn_confirm_dialog(&press_session, bar_model, bar_rows, bar_search);
            }
        })
        .child(
            text(session_control_action_label(action)).text_color(move || {
                if unavailable() {
                    theme().muted_foreground
                } else {
                    theme().foreground
                }
            }),
        )
}

/// Users-page control column: action row (Disconnect / Lock / status
/// line), then the degraded-source notice when one is pending.
pub(crate) fn users_controls(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let page_model = bar_model;
    when(move || page_model.get().page == PageKind::Users, {
        let controls_session = bar_session.clone();
        let controls_model = bar_model;
        let controls_rows = bar_rows;
        let controls_search = bar_search;
        move || {
            let status_model = controls_model;
            let notice_model = controls_model;
            view()
                .flex_col()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(session_control_button(
                            SessionControlAction::Disconnect,
                            controls_session.clone(),
                            controls_model,
                            controls_rows,
                            controls_search,
                        ))
                        .child(session_control_button(
                            SessionControlAction::Lock,
                            controls_session.clone(),
                            controls_model,
                            controls_rows,
                            controls_search,
                        ))
                        .child(
                            text(move || status_model.get().session_status_line.clone())
                                .text_color(move || theme().foreground),
                        ),
                )
                .child(when(
                    move || notice_model.get().sessions_source_notice.is_some(),
                    {
                        let text_model = controls_model;
                        let retry_session = controls_session.clone();
                        let retry_model = controls_model;
                        let retry_rows = controls_rows;
                        let retry_search = controls_search;
                        move || {
                            view()
                                .flex_row()
                                .gap_2()
                                .child(
                                    text(move || {
                                        text_model
                                            .get()
                                            .sessions_source_notice
                                            .clone()
                                            .unwrap_or_default()
                                    })
                                    .min_w_0()
                                    .flex_1()
                                    .text_color(move || theme().foreground),
                                )
                                .child(when(move || retry_model.get().sessions_source_retryable, {
                                    let press_session = retry_session.clone();
                                    move || {
                                        crate::root::action_button()
                                            .on_press({
                                                let press_session = press_session.clone();
                                                move || {
                                                    {
                                                        let mut guard =
                                                            borrow_session(&press_session);
                                                        guard.request_refresh(
                                                            RefreshRequest::Sessions,
                                                        );
                                                    }
                                                    publish(
                                                        &press_session,
                                                        retry_model,
                                                        retry_rows,
                                                        retry_search,
                                                    );
                                                }
                                            })
                                            .child(
                                                text(t("common.refresh"))
                                                    .text_color(move || theme().foreground),
                                            )
                                    }
                                }))
                        }
                    },
                ))
        }
    })
}
