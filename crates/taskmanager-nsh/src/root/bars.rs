//! Conditional bars of the NSH root: confirmation dialog, About,
//! Settings, Alerts, Properties, and Performance charts.
//!
//! Each builder owns one `when` region bound to its view-model
//! condition; buttons act through the shared session and republish.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::prelude::*;
use taskforest_core::core::services::ServiceAction;
use taskmanager_application::i18n::t;

use super::publish;
use crate::bridge::{
    PageKind, ProcRow, ServiceFilter, Session, SharedSession, ViewModel, borrow_session,
};

mod alert_events;
mod alert_rules;
mod columns;
mod hardware;
mod proc_menu;
mod proc_status;
mod saved_views;
mod service_details;
mod startup;
mod system;
mod users;

pub(super) use alert_events::alert_events_bar;
pub(super) use alert_rules::alert_rules_bar;
pub(super) use columns::columns_bar;
pub(super) use hardware::hardware_actions_bar;
pub(super) use proc_menu::proc_action_rows;
pub(super) use proc_status::proc_status_filter_rows;
pub(super) use saved_views::saved_views_bar;
pub(super) use service_details::service_details_bar;
pub(super) use startup::startup_page_controls;
pub(super) use system::system_section_rows;
pub(super) use users::users_controls;

pub(super) fn properties_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    info_bar(
        bar_session,
        bar_model,
        bar_rows,
        bar_search,
        |model| model.properties.is_some(),
        |model| model.properties.clone().unwrap_or_default(),
        Session::close_properties,
    )
}

pub(super) fn alerts_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    when(move || bar_model.get().alerts.is_some(), {
        let shown_model = bar_model;
        let manage_session = bar_session.clone();
        let manage_model = bar_model;
        let manage_rows = bar_rows;
        let manage_search = bar_search;
        let events_session = bar_session.clone();
        let events_model = bar_model;
        let events_rows = bar_rows;
        let events_search = bar_search;
        let views_session = bar_session.clone();
        let views_model = bar_model;
        let views_rows = bar_rows;
        let views_search = bar_search;
        let close_session = bar_session.clone();
        let close_model = bar_model;
        let close_rows = bar_rows;
        let close_search = bar_search;
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(
                    text(move || {
                        let bound = shown_model.get();
                        match &bound.alerts {
                            Some(rows) if rows.is_empty() => t("tab.alerts").to_owned(),
                            Some(rows) => rows
                                .iter()
                                .map(|row| format!("{}  {}", row.title, row.detail))
                                .collect::<Vec<_>>()
                                .join("\n"),
                            None => String::new(),
                        }
                    })
                    .text_color(move || theme().foreground),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = manage_session.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.open_alert_rules();
                                }
                                publish(&press_session, manage_model, manage_rows, manage_search);
                            }
                        })
                        .child(text(t("alerts.manage")).text_color(move || theme().foreground)),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = events_session.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.open_alert_events();
                                }
                                publish(&press_session, events_model, events_rows, events_search);
                            }
                        })
                        .child(
                            text(move || {
                                let bound = shown_model.get();
                                let title = t("events.title");
                                if bound.alert_events_unread > 0 {
                                    format!("{title} ({})", bound.alert_events_unread)
                                } else {
                                    title.to_owned()
                                }
                            })
                            .text_color(move || theme().foreground),
                        ),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = views_session.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.open_saved_views();
                                }
                                publish(&press_session, views_model, views_rows, views_search);
                            }
                        })
                        .child(text(t("saved_views.title")).text_color(move || theme().foreground)),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = close_session.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.close_alerts();
                                }
                                publish(&press_session, close_model, close_rows, close_search);
                            }
                        })
                        .child(text(t("common.close")).text_color(move || theme().foreground)),
                )
        }
    })
}

pub(super) fn about_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    info_bar(
        bar_session,
        bar_model,
        bar_rows,
        bar_search,
        |model| model.about.is_some(),
        |model| model.about.clone().unwrap_or_default(),
        Session::close_about,
    )
}

pub(super) fn containers_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    info_bar(
        bar_session,
        bar_model,
        bar_rows,
        bar_search,
        |model| model.containers.is_some(),
        |model| model.containers.clone().unwrap_or_default(),
        Session::close_containers,
    )
}

pub(super) fn smart_details_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    info_bar(
        bar_session,
        bar_model,
        bar_rows,
        bar_search,
        |model| model.smart_details.is_some(),
        |model| model.smart_details.clone().unwrap_or_default(),
        Session::close_smart_details,
    )
}

pub(super) fn health_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    info_bar(
        bar_session,
        bar_model,
        bar_rows,
        bar_search,
        |model| model.health.is_some(),
        |model| model.health.clone().unwrap_or_default(),
        Session::close_health,
    )
}

pub(super) fn service_filter_rows(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let row_model = bar_model;
    when(move || row_model.get().page == PageKind::Services, {
        let list_model = bar_model;
        let press_session_outer = bar_session.clone();
        move || {
            let press_session = press_session_outer.clone();
            view().flex_row().gap_2().child(each(
                move || ServiceFilter::ALL.to_vec(),
                |filter| filter.id_str().to_owned(),
                move |item: ReadSignal<ServiceFilter>, _index: ReadSignal<usize>| {
                    let press_session = press_session.clone();
                    nsh_base::button()
                        .on_press({
                            let press_session = press_session.clone();
                            move || {
                                let filter = item.get();
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.set_service_filter(filter);
                                }
                                publish(&press_session, bar_model, bar_rows, bar_search);
                            }
                        })
                        .child(
                            text(move || {
                                let filter = item.get();
                                let marker = if list_model.get().service_filter == filter.id_str() {
                                    "▸ "
                                } else {
                                    ""
                                };
                                format!("{marker}{}", t(filter.label_key()))
                            })
                            .text_color(move || theme().foreground),
                        )
                },
            ))
        }
    })
}

pub(super) fn action_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    view()
        .flex_row()
        .gap_2()
        .child(when(
            move || {
                let bound = bar_model.get();
                bound.page == PageKind::Applications && bound.selected_pid.is_some()
            },
            {
                let press_session = bar_session.clone();
                let press_model = bar_model;
                let press_rows = bar_rows;
                let press_search = bar_search;
                move || {
                    nsh_base::button()
                        .on_press({
                            let press_session = press_session.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.request_end_task();
                                }
                                publish(&press_session, press_model, press_rows, press_search);
                                spawn_confirm_dialog(
                                    &press_session,
                                    press_model,
                                    press_rows,
                                    press_search,
                                );
                            }
                        })
                        .child(text(t("proc.end_task")).text_color(move || theme().foreground))
                }
            },
        ))
        .child(when(
            move || {
                let bound = bar_model.get();
                bound.page == PageKind::Applications && bound.selected_pid.is_some()
            },
            {
                let press_session = bar_session.clone();
                let press_model = bar_model;
                let press_rows = bar_rows;
                let press_search = bar_search;
                move || {
                    nsh_base::button()
                        .on_press({
                            let press_session = press_session.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.open_properties();
                                }
                                publish(&press_session, press_model, press_rows, press_search);
                            }
                        })
                        .child(
                            text(t("command.open_properties.label"))
                                .text_color(move || theme().foreground),
                        )
                }
            },
        ))
        .child(when(
            move || {
                let bound = bar_model.get();
                bound.page == PageKind::Applications && bound.selected_pid.is_some()
            },
            {
                let press_session = bar_session.clone();
                let press_model = bar_model;
                let press_rows = bar_rows;
                let press_search = bar_search;
                move || {
                    nsh_base::button()
                        .on_press({
                            let press_session = press_session.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.open_affinity();
                                }
                                publish(&press_session, press_model, press_rows, press_search);
                            }
                        })
                        .child(text(t("proc.affinity")).text_color(move || theme().foreground))
                }
            },
        ))
        .child(when(move || bar_model.get().page == PageKind::Services, {
            let stop_session = bar_session.clone();
            let stop_model = bar_model;
            let stop_rows = bar_rows;
            let stop_search = bar_search;
            let restart_session = bar_session.clone();
            let restart_model = bar_model;
            let restart_rows = bar_rows;
            let restart_search = bar_search;
            let details_session = bar_session.clone();
            let details_model = bar_model;
            let details_rows = bar_rows;
            let details_search = bar_search;
            move || {
                view()
                    .flex_row()
                    .gap_2()
                    .child(
                        nsh_base::button()
                            .on_press({
                                let press_session = stop_session.clone();
                                move || {
                                    {
                                        let mut guard = borrow_session(&press_session);
                                        guard.request_service_control(ServiceAction::Stop);
                                    }
                                    publish(&press_session, stop_model, stop_rows, stop_search);
                                    spawn_confirm_dialog(
                                        &press_session,
                                        stop_model,
                                        stop_rows,
                                        stop_search,
                                    );
                                }
                            })
                            .child(text(t("svc.stop")).text_color(move || theme().foreground)),
                    )
                    .child(
                        nsh_base::button()
                            .on_press({
                                let press_session = restart_session.clone();
                                move || {
                                    {
                                        let mut guard = borrow_session(&press_session);
                                        guard.request_service_control(ServiceAction::Restart);
                                    }
                                    publish(
                                        &press_session,
                                        restart_model,
                                        restart_rows,
                                        restart_search,
                                    );
                                    spawn_confirm_dialog(
                                        &press_session,
                                        restart_model,
                                        restart_rows,
                                        restart_search,
                                    );
                                }
                            })
                            .child(text(t("svc.restart")).text_color(move || theme().foreground)),
                    )
                    .child(
                        nsh_base::button()
                            .on_press({
                                let press_session = details_session.clone();
                                move || {
                                    {
                                        let mut guard = borrow_session(&press_session);
                                        guard.open_service_details();
                                    }
                                    publish(
                                        &press_session,
                                        details_model,
                                        details_rows,
                                        details_search,
                                    );
                                }
                            })
                            .child(
                                text(t("dialog.service_details"))
                                    .text_color(move || theme().foreground),
                            ),
                    )
            }
        }))
        .child(when(
            move || bar_model.get().page == PageKind::Performance,
            {
                let press_session = bar_session.clone();
                let press_model = bar_model;
                let press_rows = bar_rows;
                let press_search = bar_search;
                move || {
                    nsh_base::button()
                        .on_press({
                            let press_session = press_session.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.request_smart_test();
                                }
                                publish(&press_session, press_model, press_rows, press_search);
                                spawn_confirm_dialog(
                                    &press_session,
                                    press_model,
                                    press_rows,
                                    press_search,
                                );
                            }
                        })
                        .child(text(t("health.short_test")).text_color(move || theme().foreground))
                }
            },
        ))
        .child(when(move || bar_model.get().page == PageKind::Startup, {
            let toggle_session = bar_session.clone();
            let toggle_model = bar_model;
            let toggle_rows = bar_rows;
            let toggle_search = bar_search;
            move || {
                nsh_base::button()
                    .on_press({
                        let press_session = toggle_session.clone();
                        move || {
                            {
                                let mut guard = borrow_session(&press_session);
                                guard.request_startup_toggle();
                            }
                            publish(&press_session, toggle_model, toggle_rows, toggle_search);
                            spawn_confirm_dialog(
                                &press_session,
                                toggle_model,
                                toggle_rows,
                                toggle_search,
                            );
                        }
                    })
                    .child(
                        text(move || {
                            let bound = toggle_model.get();
                            bound.startup.get(bound.list_cursor).map_or_else(
                                || t("common.enable").to_owned(),
                                |row| {
                                    t(if row.enabled {
                                        "common.disable"
                                    } else {
                                        "common.enable"
                                    })
                                    .to_owned()
                                },
                            )
                        })
                        .text_color(move || theme().foreground),
                    )
            }
        }))
}

pub(super) fn about_app_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    info_bar(
        bar_session,
        bar_model,
        bar_rows,
        bar_search,
        |model| model.about_app.is_some(),
        |model| model.about_app.clone().unwrap_or_default(),
        Session::close_about_app,
    )
}

pub(super) fn help_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    info_bar(
        bar_session,
        bar_model,
        bar_rows,
        bar_search,
        |model| model.help.is_some(),
        |model| model.help.clone().unwrap_or_default(),
        Session::close_help,
    )
}

pub(super) fn spawn_confirm_dialog(
    session: &SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) {
    let Some(info) = borrow_session(session).view_model().overlay else {
        return;
    };
    let dialog_session = session.clone();
    spawn(async move {
        let answer = nsh_base::alert_dialog()
            .title(info.title.clone())
            .description(info.body.clone())
            .cancel("cancel", t("common.cancel"))
            .destructive("confirm", info.confirm_label.clone())
            .show()
            .await;
        let confirmed = answer.is_ok_and(|result| result.action.as_deref() == Some("confirm"));
        {
            let mut guard = borrow_session(&dialog_session);
            if confirmed {
                guard.confirm_overlay();
            } else {
                guard.dismiss_overlay();
            }
        }
        publish(&dialog_session, model, rows, search);
    });
}

fn info_bar<F, G>(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
    present: F,
    text_of: G,
    close: fn(&mut Session),
) -> impl IntoElement
where
    F: Fn(&ViewModel) -> bool + 'static,
    G: Fn(&ViewModel) -> String + 'static,
{
    let text_of = Rc::new(text_of);
    when(move || present(&bar_model.get()), {
        let shown_model = bar_model;
        let close_session = bar_session.clone();
        let close_model = bar_model;
        let close_rows = bar_rows;
        let close_search = bar_search;
        move || {
            let text_of = Rc::clone(&text_of);
            view()
                .flex_col()
                .gap_2()
                .child(
                    text(move || text_of(&shown_model.get()))
                        .text_color(move || theme().foreground),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = close_session.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    close(&mut guard);
                                }
                                publish(&press_session, close_model, close_rows, close_search);
                            }
                        })
                        .child(text(t("common.close")).text_color(move || theme().foreground)),
                )
        }
    })
}
