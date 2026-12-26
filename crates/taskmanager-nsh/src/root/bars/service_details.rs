//! Desktop layout bindings of the shared Services page and inspection.
//! Every label, row order, action and provider reason comes from the same
//! NSH surface that the terminal consumes.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskforest_core::core::services::ServiceStatus;
use taskmanager_application::RefreshRequest;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{
    ListRow, ProcRow, ServiceColumn, ServiceLogCopyFeedback, SharedSession, ViewModel,
    borrow_session,
};
use taskmanager_nsh_surface::ui::inventory::{inventory_choices, inventory_strip};
use taskmanager_nsh_surface::ui::primitives::font_weight;
use taskmanager_nsh_surface::ui::service_inspector::desktop_service_inspector;
use taskmanager_theme::tokens::FONT_WEIGHT_HEADER;

use super::super::{ShellUi, style_action_button};
use super::publish;

/// The Services page's action strip: one horizontal row of buttons.
///
/// Status feedback and the selected target are NOT content rows: they live
/// in the shared status band at the bottom of the page, so the table keeps
/// the vertical space instead of losing two lines to prose.
pub(in crate::root) fn services_toolbar(ui: ShellUi) -> impl IntoElement {
    let model = ui.model;
    let lifecycle = ui.clone();
    view()
        .test_id("nsh-service-actions")
        .gap_2()
        .child(when(
            move || model.with(|vm| vm.services_source.is_some()),
            move || {
                let retry = ui.clone();
                view()
                    .test_id("nsh-service-source")
                    .gap_1()
                    .child(
                        text(move || {
                            model.with(|vm| {
                                vm.services_source
                                    .as_ref()
                                    .map_or("", |source| source.title)
                            })
                        })
                        .text_color(move || theme().foreground),
                    )
                    .child(
                        text(move || {
                            model.with(|vm| {
                                vm.services_source
                                    .as_ref()
                                    .map_or_else(String::new, |source| source.details.join("\n"))
                            })
                        })
                        .text_color(move || theme().muted_foreground),
                    )
                    .child(when(
                        move || {
                            model.with(|vm| {
                                vm.services_source
                                    .as_ref()
                                    .is_some_and(|source| source.retryable)
                            })
                        },
                        move || {
                            let refresh = retry.clone();
                            style_action_button(nsh_base::button())
                                .test_id("nsh-service-retry")
                                .on_press(move || {
                                    refresh.dispatch(|session| {
                                        session.request_refresh(RefreshRequest::Services)
                                    })
                                })
                                .child(
                                    text(t("common.refresh"))
                                        .text_color(move || theme().foreground),
                                )
                        },
                    ))
            },
        ))
        .child(
            scroll()
                .horizontal()
                .min_w_0()
                .child(view().flex_row().gap_2().child(inventory_strip(
                    move || model.with(inventory_choices),
                    style_action_button,
                    move |choice| lifecycle.dispatch(|session| choice.invoke(session)),
                ))),
        )
}

fn column(column: ServiceColumn, body: impl IntoElement) -> impl IntoElement {
    view()
        .min_w_0()
        .flex_1()
        .flex_grow(match column {
            ServiceColumn::Status => 1.0,
            ServiceColumn::Name => 2.5,
            ServiceColumn::Description => 3.5,
        })
        .child(body)
}

pub(in crate::root) fn services_header(ui: ShellUi) -> impl IntoElement {
    let model = ui.model;
    view()
        .test_id("nsh-services-header")
        .flex_row()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .bg(move || theme().secondary)
        .border_b_1()
        .border_color(move || theme().border)
        .children(ServiceColumn::ALL.into_iter().map(|col| {
            let heading = move || model.with(|vm| col.heading(vm.service_sort));
            let sorted = move || {
                model.with(|vm| {
                    col.sort()
                        .is_some_and(|s| vm.service_sort.is_some_and(|(active, _)| active == s))
                })
            };
            let press = ui.clone();
            column(
                col,
                if col.sort().is_some() {
                    nsh_base::button()
                        .test_id(if col == ServiceColumn::Status {
                            "nsh-service-sort-status"
                        } else {
                            "nsh-service-sort-name"
                        })
                        .flex_row()
                        .items_center()
                        .justify_start()
                        .px_1()
                        .py(px(2.0))
                        .rounded(move || theme().radius)
                        .hover(|s| s.bg(move || theme().muted))
                        .on_press(move || press.dispatch(|session| session.sort_services(col)))
                        .child(
                            text(heading)
                                .number_of_lines(1u32)
                                .font_weight(font_weight(FONT_WEIGHT_HEADER))
                                .text_color(move || {
                                    if sorted() {
                                        theme().primary
                                    } else {
                                        theme().foreground
                                    }
                                }),
                        )
                        .into_element()
                } else {
                    text(heading)
                        .number_of_lines(1u32)
                        .font_weight(font_weight(FONT_WEIGHT_HEADER))
                        .text_color(move || theme().muted_foreground)
                        .into_element()
                },
            )
        }))
}

pub(in crate::root) fn service_cells(bound: ReadSignal<(usize, ListRow)>) -> impl IntoElement {
    view()
        .flex_row()
        .min_w_0()
        .flex_1()
        .gap_3()
        .children(ServiceColumn::ALL.into_iter().map(|col| {
            column(
                col,
                text(move || bound.with(|(_, row)| col.value(row).to_owned()))
                    .number_of_lines(1u32)
                    .text_color(move || match col {
                        ServiceColumn::Status => bound.with(|(_, row)| match row.service_status {
                            Some(ServiceStatus::Active) => theme().primary,
                            Some(ServiceStatus::Failed) => theme().destructive,
                            _ => theme().muted_foreground,
                        }),
                        ServiceColumn::Name => theme().foreground,
                        ServiceColumn::Description => theme().muted_foreground,
                    }),
            )
        }))
}

pub(crate) fn service_details_bar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    when(
        move || model.with(|vm| vm.service_details.is_some()),
        move || {
            let press = session.clone();
            desktop_service_inspector(
                computed(move || model.with(|vm| vm.service_details.clone())),
                move |lease, action| {
                    let copy = borrow_session(&press).service_log_action_for(&lease, action);
                    publish(&press, model, rows, search);
                    if let Some(copy) = copy {
                        let done = press.clone();
                        spawn(async move {
                            let feedback = match set_clipboard_text(copy).await {
                                ClipboardWrite::Written => ServiceLogCopyFeedback::Copied,
                                ClipboardWrite::Requested => ServiceLogCopyFeedback::Requested,
                                ClipboardWrite::Failed => ServiceLogCopyFeedback::Failed,
                            };
                            borrow_session(&done).finish_service_log_copy(&lease, feedback);
                            publish(&done, model, rows, search);
                        });
                    }
                },
            )
        },
    )
}
