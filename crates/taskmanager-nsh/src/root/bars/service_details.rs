//! Service details bar: identity/diagnostic/dependency text plus the
//! log feed controls (refresh/follow/pause/level/time) over the
//! shell-owned service-log stream.

use std::time::SystemTime;

use nsh_base::theme;
use nsh_core::prelude::*;
use taskforest_core::core::services::ServiceAction;
use taskforest_core::core::time::unix_millis;
use taskmanager_application::i18n::t;

use super::{publish, spawn_confirm_dialog};
use taskmanager_nsh_surface::bridge::{
    ProcRow, ServiceLogCopyFeedback, SharedSession, ViewModel, borrow_session,
};

/// Services-bar lifecycle button (GPUI services action-bar parity):
/// arms the shared shell confirmation gate for `action`, then
/// republishes and offers the dialog when one is pending.
pub fn service_control_button(
    action: ServiceAction,
    label_key: &'static str,
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    crate::root::action_button()
        .on_press({
            let press_session = bar_session.clone();
            move || {
                {
                    let mut guard = borrow_session(&press_session);
                    guard.request_service_control(action);
                }
                publish(&press_session, bar_model, bar_rows, bar_search);
                spawn_confirm_dialog(&press_session, bar_model, bar_rows, bar_search);
            }
        })
        .child(text(t(label_key)).text_color(move || theme().foreground))
}

pub(crate) fn service_details_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let shown_model = bar_model;
    when(move || bar_model.get().service_details.is_some(), {
        let text_model = bar_model;
        let act_session = bar_session.clone();
        let act_model = bar_model;
        let act_rows = bar_rows;
        let act_search = bar_search;
        let close_session = bar_session.clone();
        let close_model = bar_model;
        let close_rows = bar_rows;
        let close_search = bar_search;
        move || {
            let refresh_session = act_session.clone();
            let copy_session = act_session.clone();
            let export_session = act_session.clone();
            let follow_session = act_session.clone();
            let pause_session = act_session.clone();
            let level_session = act_session.clone();
            let time_session = act_session.clone();
            view()
                .flex_col()
                .gap_2()
                .child(
                    text(move || text_model.get().service_details.clone().unwrap_or_default())
                        .text_color(move || theme().foreground),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = refresh_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.refresh_service_logs();
                                        }
                                        publish(&press_session, act_model, act_rows, act_search);
                                    }
                                })
                                .child(
                                    text(t("common.refresh"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = copy_session.clone();
                                    move || {
                                        let copy_text = {
                                            let guard = borrow_session(&press_session);
                                            guard.service_log_copy_text(
                                                unix_millis(SystemTime::now()) * 1000,
                                            )
                                        };
                                        match copy_text {
                                            None => {
                                                {
                                                    let mut guard = borrow_session(&press_session);
                                                    guard.set_service_log_copy_feedback(Some(
                                                        ServiceLogCopyFeedback::NoData,
                                                    ));
                                                }
                                                publish(
                                                    &press_session,
                                                    act_model,
                                                    act_rows,
                                                    act_search,
                                                );
                                            }
                                            Some(text) => {
                                                let done_session = press_session.clone();
                                                spawn(async move {
                                                    let _ = set_clipboard_text(text).await;
                                                    {
                                                        let mut guard =
                                                            borrow_session(&done_session);
                                                        guard.set_service_log_copy_feedback(Some(
                                                            ServiceLogCopyFeedback::Copied,
                                                        ));
                                                    }
                                                    publish(
                                                        &done_session,
                                                        act_model,
                                                        act_rows,
                                                        act_search,
                                                    );
                                                });
                                            }
                                        }
                                    }
                                })
                                .child(
                                    text(t("common.copy")).text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = export_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.export_service_logs(
                                                unix_millis(SystemTime::now()) * 1000,
                                            );
                                        }
                                        publish(&press_session, act_model, act_rows, act_search);
                                    }
                                })
                                .child(
                                    text(t("common.export")).text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = follow_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.toggle_service_log_follow();
                                        }
                                        publish(&press_session, act_model, act_rows, act_search);
                                    }
                                })
                                .child(
                                    text(move || {
                                        let bound = shown_model.get();
                                        let state = if bound.service_log_follow {
                                            t("common.enabled")
                                        } else {
                                            t("common.disabled")
                                        };
                                        format!("{}: {state}", t("svc.logs_follow"))
                                    })
                                    .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = pause_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.toggle_service_log_pause();
                                        }
                                        publish(&press_session, act_model, act_rows, act_search);
                                    }
                                })
                                .child(
                                    text(move || {
                                        let bound = shown_model.get();
                                        t(if bound.service_log_paused {
                                            "svc.logs_follow"
                                        } else {
                                            "svc.logs_pause"
                                        })
                                    })
                                    .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = level_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.cycle_service_log_level();
                                        }
                                        publish(&press_session, act_model, act_rows, act_search);
                                    }
                                })
                                .child(
                                    text(move || shown_model.get().service_log_level_label.clone())
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = time_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.cycle_service_log_time();
                                        }
                                        publish(&press_session, act_model, act_rows, act_search);
                                    }
                                })
                                .child(
                                    text(move || shown_model.get().service_log_time_label.clone())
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
                                            guard.close_service_details();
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
