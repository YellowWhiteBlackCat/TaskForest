//! Users-source recovery notice; the shared inventory toolbar supplies
//! the selected session's actual controls.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::RefreshRequest;
use taskmanager_application::i18n::t;

use super::super::ShellUi;

pub(in crate::root) fn users_source_notice(ui: ShellUi) -> impl IntoElement {
    let model = ui.model;
    when(
        move || model.with(|vm| vm.sessions_source_notice.is_some()),
        move || {
            let retry = ui.clone();
            view()
                .test_id("nsh-users-source-notice")
                .flex_row()
                .gap_2()
                .child(
                    text(move || {
                        model.with(|vm| vm.sessions_source_notice.clone().unwrap_or_default())
                    })
                    .min_w_0()
                    .flex_1()
                    .text_color(move || theme().foreground),
                )
                .child(when(
                    move || model.with(|vm| vm.sessions_source_retryable),
                    move || {
                        let press = retry.clone();
                        crate::root::action_button()
                            .on_press(move || {
                                press.dispatch(|session| {
                                    session.request_refresh(RefreshRequest::Sessions)
                                })
                            })
                            .child(text(t("common.refresh")).text_color(move || theme().foreground))
                    },
                ))
        },
    )
}
