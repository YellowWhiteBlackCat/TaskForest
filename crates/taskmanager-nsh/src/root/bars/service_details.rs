//! Desktop layout bindings of the shared Services page and inspection.
//! Every label, row order, action and provider reason comes from the same
//! NSH surface that the terminal consumes.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskforest_core::core::services::{ServiceAction, ServiceStatus};
use taskforest_core::core::target::ServiceId;
use taskmanager_application::RefreshRequest;
use taskmanager_application::i18n::{service_action_label, t};
use taskmanager_nsh_surface::bridge::{
    ListRow, ProcRow, ServiceColumn, ServiceDetailSection, ServiceLogControl,
    ServiceLogCopyFeedback, SharedSession, ViewModel, borrow_session,
};
use taskmanager_shell::InventoryRowAnchor;

use super::super::{ShellUi, action_button};
use super::publish;

pub(in crate::root) fn services_toolbar(ui: ShellUi) -> impl IntoElement {
    let model = ui.model;
    let lifecycle = ui.clone();
    let details = ui.clone();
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
                            action_button()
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
            scroll().horizontal().child(
                view()
                    .flex_row()
                    .gap_2()
                    .child(each(
                        move || {
                            model.with(|vm| {
                                let controls = &vm.service_controls;
                                controls
                                    .target
                                    .iter()
                                    .flat_map(|target| {
                                        controls
                                            .actions
                                            .iter()
                                            .copied()
                                            .map(move |action| (target.clone(), action))
                                    })
                                    .collect::<Vec<_>>()
                            })
                        },
                        |(target, action): &(InventoryRowAnchor, ServiceAction)| {
                            (
                                target.id().clone(),
                                target.generation().revision(),
                                action.stable_token(),
                            )
                        },
                        move |bound: ReadSignal<(InventoryRowAnchor, ServiceAction)>,
                              _: ReadSignal<usize>| {
                            let press = lifecycle.clone();
                            let (_, action) = bound.get_untracked();
                            action_button()
                                .test_id(action.i18n_key())
                                .on_press(move || {
                                    let (target, action) = bound.get_untracked();
                                    press.dispatch(|session| {
                                        session.request_service_control_for(&target, action)
                                    });
                                })
                                .child(
                                    text(service_action_label(action))
                                        .text_color(move || theme().foreground),
                                )
                        },
                    ))
                    .child(each(
                        move || {
                            model.with(|vm| {
                                vm.service_controls
                                    .target
                                    .clone()
                                    .into_iter()
                                    .collect::<Vec<_>>()
                            })
                        },
                        |target: &InventoryRowAnchor| {
                            (target.id().clone(), target.generation().revision())
                        },
                        move |target: ReadSignal<InventoryRowAnchor>, _: ReadSignal<usize>| {
                            let press = details.clone();
                            action_button()
                                .test_id("dialog.service_details")
                                .on_press(move || {
                                    let target = target.get_untracked();
                                    press.dispatch(|session| {
                                        session.open_service_details_for(&target)
                                    });
                                })
                                .child(
                                    text(t("common.details"))
                                        .text_color(move || theme().foreground),
                                )
                        },
                    )),
            ),
        )
        .child(
            text(move || {
                model.with(|vm| {
                    vm.service_controls
                        .feedback
                        .clone()
                        .or_else(|| vm.service_controls.notice().map(str::to_owned))
                        .or_else(|| {
                            vm.services
                                .get(vm.list_cursor)
                                .map(|row| format!("{} {}", t("hint.selected"), row.title))
                        })
                        .unwrap_or_default()
                })
            })
            .text_color(move || theme().muted_foreground),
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
        .gap_3()
        .px_2()
        .children(ServiceColumn::ALL.into_iter().map(|col| {
            let heading = move || model.with(|vm| col.heading(vm.service_sort));
            let press = ui.clone();
            column(
                col,
                if col.sort().is_some() {
                    action_button()
                        .test_id(if col == ServiceColumn::Status {
                            "nsh-service-sort-status"
                        } else {
                            "nsh-service-sort-name"
                        })
                        .on_press(move || press.dispatch(|session| session.sort_services(col)))
                        .child(
                            text(heading)
                                .number_of_lines(1u32)
                                .text_color(move || theme().foreground),
                        )
                        .into_element()
                } else {
                    text(heading)
                        .number_of_lines(1u32)
                        .text_color(move || theme().foreground)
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
            view()
                .test_id("nsh-service-details")
                .gap_3()
                .child(
                    text(move || {
                        model.with(|vm| {
                            vm.service_details
                                .as_ref()
                                .map_or("", |details| details.title)
                        })
                    })
                    .text_color(move || theme().foreground),
                )
                .child(each(
                    move || {
                        model.with(|vm| {
                            vm.service_details
                                .as_ref()
                                .map_or_else(Vec::new, |details| details.sections.clone())
                        })
                    },
                    |section: &ServiceDetailSection| section.title,
                    |section: ReadSignal<ServiceDetailSection>, _: ReadSignal<usize>| {
                        view()
                            .gap_2()
                            .bg(move || theme().card)
                            .child(
                                text(move || section.with(|section| section.title))
                                    .text_color(move || theme().foreground),
                            )
                            .child(each(
                                move || section.with(|section| section.facts.clone()),
                                |(label, _): &(String, String)| label.clone(),
                                |fact: ReadSignal<(String, String)>, _: ReadSignal<usize>| {
                                    view()
                                        .flex_row()
                                        .gap_3()
                                        .min_w_0()
                                        .child(
                                            text(move || fact.with(|row| row.0.clone()))
                                                .flex_1()
                                                .min_w_0()
                                                .text_color(move || theme().muted_foreground),
                                        )
                                        .child(
                                            text(move || fact.with(|row| row.1.clone()))
                                                .flex_1()
                                                .flex_grow(2.0)
                                                .min_w_0()
                                                .selectable(true)
                                                .text_color(move || theme().foreground),
                                        )
                                },
                            ))
                            .child(
                                text(move || {
                                    section
                                        .with(|section| section.notice.clone().unwrap_or_default())
                                })
                                .text_color(move || theme().muted_foreground),
                            )
                    },
                ))
                .child(log_section(session.clone(), model, rows, search))
        },
    )
}

fn log_section(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    view()
        .test_id("nsh-service-log")
        .gap_2()
        .child(
            text(move || {
                model.with(|vm| {
                    vm.service_details
                        .as_ref()
                        .map_or("", |details| details.logs.title)
                })
            })
            .text_color(move || theme().foreground),
        )
        .child(view().flex_row().flex_wrap().gap_2().child(each(
            move || {
                model.with(|vm| {
                    vm.service_details
                        .as_ref()
                        .map_or_else(Vec::new, |details| {
                            details
                                .logs
                                .controls
                                .iter()
                                .map(|control| (details.id.clone(), control.clone()))
                                .collect()
                        })
                })
            },
            |(id, control): &(ServiceId, ServiceLogControl)| (id.clone(), control.action),
            move |control: ReadSignal<(ServiceId, ServiceLogControl)>, _: ReadSignal<usize>| {
                let press = session.clone();
                action_button()
                    .test_id(&format!(
                        "nsh-service-log-{}",
                        control.get_untracked().1.action.key()
                    ))
                    .disabled(move || !control.with(|(_, control)| control.enabled))
                    .on_press(move || {
                        let (target, control) = control.get_untracked();
                        let copy =
                            borrow_session(&press).service_log_action_for(&target, control.action);
                        publish(&press, model, rows, search);
                        if let Some(copy) = copy {
                            let done = press.clone();
                            spawn(async move {
                                let feedback = match set_clipboard_text(copy).await {
                                    ClipboardWrite::Written => ServiceLogCopyFeedback::Copied,
                                    ClipboardWrite::Requested => ServiceLogCopyFeedback::Requested,
                                    ClipboardWrite::Failed => ServiceLogCopyFeedback::Failed,
                                };
                                borrow_session(&done).finish_service_log_copy(&target, feedback);
                                publish(&done, model, rows, search);
                            });
                        }
                    })
                    .child(
                        text(move || control.with(|(_, control)| control.label.clone()))
                            .text_color(move || {
                                if control.with(|(_, control)| control.enabled) {
                                    theme().foreground
                                } else {
                                    theme().muted_foreground
                                }
                            }),
                    )
            },
        )))
        .child(
            text(move || {
                model.with(|vm| {
                    vm.service_details
                        .as_ref()
                        .and_then(|details| details.logs.notice.clone())
                        .unwrap_or_default()
                })
            })
            .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || {
                model.with(|vm| {
                    vm.service_details
                        .as_ref()
                        .map_or_else(String::new, |details| details.logs.rows.join("\n"))
                })
            })
            .selectable(true)
            .text_color(move || theme().foreground),
        )
        .child(
            text(move || {
                model.with(|vm| {
                    vm.service_details
                        .as_ref()
                        .map_or_else(String::new, |details| {
                            details
                                .logs
                                .copy_feedback
                                .into_iter()
                                .chain(details.logs.export_notice.as_deref())
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                })
            })
            .text_color(move || theme().muted_foreground),
        )
}
