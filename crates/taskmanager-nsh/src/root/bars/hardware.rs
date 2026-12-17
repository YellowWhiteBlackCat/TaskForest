//! Hardware actions bar (GPUI System page action pills, text form):
//! Copy writes the rendered Hardware body text to the platform
//! clipboard (GPUI writes its section summary silently; the NSH
//! body carries the same facts in the same row order), and Export
//! queues the snapshot export through the shell-correlated session
//! with the GPUI notice line.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::publish;
use taskmanager_nsh_surface::bridge::{
    PageKind, ProcRow, SharedSession, ViewModel, borrow_session,
};

/// Hardware Copy/Export affordances, visible on the System page's
/// Hardware section only.
pub(crate) fn hardware_actions_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let row_model = bar_model;
    when(
        move || {
            let bound = row_model.get();
            bound.page == PageKind::System && bound.system_section == "hardware"
        },
        {
            let press_session_outer = bar_session.clone();
            let press_model = bar_model;
            let press_rows = bar_rows;
            let press_search = bar_search;
            let export_session_outer = bar_session.clone();
            let export_model = bar_model;
            let export_rows = bar_rows;
            let export_search = bar_search;
            let notice_model = bar_model;
            move || {
                view()
                    .flex_col()
                    .gap_2()
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                crate::root::action_button()
                                    .test_id("nsh-system-hardware-copy")
                                    .on_press({
                                        let press_session = press_session_outer.clone();
                                        move || {
                                            let body = borrow_session(&press_session)
                                                .copyable_system_body();
                                            let Some(body) = body else { return };
                                            let done_session = press_session.clone();
                                            spawn(async move {
                                                let _ = set_clipboard_text(body).await;
                                                publish(
                                                    &done_session,
                                                    press_model,
                                                    press_rows,
                                                    press_search,
                                                );
                                            });
                                        }
                                    })
                                    .child(
                                        text(t("common.copy"))
                                            .text_color(move || theme().foreground),
                                    ),
                            )
                            .child(
                                crate::root::action_button()
                                    .test_id("nsh-system-hardware-export")
                                    .on_press({
                                        let press_session = export_session_outer.clone();
                                        move || {
                                            {
                                                let mut guard = borrow_session(&press_session);
                                                guard.export_system_snapshot();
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
                                        text(t("system.export_snapshot"))
                                            .text_color(move || theme().foreground),
                                    ),
                            ),
                    )
                    .child(when(
                        move || notice_model.get().snapshot_export_notice.is_some(),
                        {
                            let shown_model = notice_model;
                            move || {
                                text(move || {
                                    shown_model
                                        .get()
                                        .snapshot_export_notice
                                        .clone()
                                        .unwrap_or_default()
                                })
                                .text_color(move || theme().foreground)
                            }
                        },
                    ))
            }
        },
    )
}
