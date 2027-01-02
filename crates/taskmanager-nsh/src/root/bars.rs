//! Conditional bars of the NSH root: confirmation dialog, About,
//! Settings, Alerts, Properties, and Performance charts.
//!
//! Each builder owns one `when` region bound to its view-model
//! condition; buttons act through the shared session and republish.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::publish;
use taskmanager_nsh_surface::bridge::{
    ListRow, PageKind, ProcRow, ServiceFilter, SharedSession, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::ui::performance::smart::smart_inspector;
use taskmanager_nsh_surface::ui::primitives::{
    empty_state_card, fact_tone_color, font_weight, icon_glyph, style_pill_button, surface_card,
    surface_subcard,
};
use taskmanager_nsh_surface::ui::system::{containers_panel, health_panel};
use taskmanager_theme::tokens::FONT_WEIGHT_MEDIUM;
use taskmanager_ui_contract::{FactTone, IconId};

mod alert_events;
mod alert_rules;
mod columns;
mod file_occupation;
mod hardware;
mod inventory;
mod port_browser;
mod proc_menu;
mod proc_status;
mod properties;
mod saved_views;
mod service_details;
mod startup;
mod users;
mod workbench;

pub(super) use alert_events::alert_events_bar;
pub(super) use alert_rules::alert_rules_bar;
pub(super) use columns::columns_bar;
pub(super) use file_occupation::file_occupation_bar;
pub(super) use hardware::hardware_actions_bar;
pub(super) use inventory::{inventory_cells, inventory_header, inventory_toolbar};
pub(super) use port_browser::port_browser_bar;
pub(super) use proc_menu::proc_action_rows;
pub(super) use proc_status::proc_status_filter_rows;
pub(super) use properties::properties_bar;
pub(super) use saved_views::saved_views_bar;
pub(super) use service_details::{
    service_cells, service_details_bar, services_header, services_toolbar,
};
pub(super) use startup::{
    startup_boot_report, startup_boot_timeline_bar, startup_filter_rows, startup_source_notice_bar,
};
pub(super) use users::users_source_notice;
pub(super) use workbench::workbench_bar;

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
        move || {
            view()
                .flex_col()
                .gap_3()
                .child(
                    // A non-empty list reads as one icon-led row per alert:
                    // the mark is the scan anchor and the title/detail share
                    // a single line instead of a stacked paragraph.
                    when(
                        move || {
                            shown_model
                                .get()
                                .alerts
                                .as_ref()
                                .is_some_and(|rows| !rows.is_empty())
                        },
                        {
                            let list_model = shown_model;
                            move || {
                                surface_card()
                                    .w_full()
                                    .p_3()
                                    .gap_2()
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                view()
                                                    .flex_shrink_0()
                                                    .w(px(20.0))
                                                    .h(px(20.0))
                                                    .rounded_full()
                                                    .bg(move || {
                                                        fact_tone_color(FactTone::Health)
                                                            .opacity(0.16)
                                                    })
                                                    .items_center()
                                                    .justify_center()
                                                    .child(icon_glyph(
                                                        IconId::Alert,
                                                        || px(12.0),
                                                        || fact_tone_color(FactTone::Health),
                                                    )),
                                            )
                                            .child(
                                                text(t("tab.alerts"))
                                                    .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                                                    .text_color(move || theme().foreground),
                                            ),
                                    )
                                    .child(each(
                                        move || list_model.get().alerts.clone().unwrap_or_default(),
                                        |row: &ListRow| row.key.clone(),
                                        |item: ReadSignal<ListRow>, _: ReadSignal<usize>| {
                                            alert_row(item)
                                        },
                                    ))
                            }
                        },
                    )
                    .otherwise({
                        let state_model = shown_model;
                        move || {
                            empty_state_card(
                                IconId::Alert,
                                || t("tab.alerts").to_owned(),
                                move || {
                                    let bound = state_model.get();
                                    match &bound.alerts {
                                        Some(rows) if !rows.is_empty() => rows
                                            .iter()
                                            .map(|row| format!("{}  {}", row.title, row.detail))
                                            .collect::<Vec<_>>()
                                            .join("\n"),
                                        _ => t("alerts.empty").to_owned(),
                                    }
                                },
                            )
                        }
                    }),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .justify_center()
                        .items_center()
                        .gap_2()
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = manage_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.open_alert_rules();
                                        }
                                        publish(
                                            &press_session,
                                            manage_model,
                                            manage_rows,
                                            manage_search,
                                        );
                                    }
                                })
                                .child(icon_label(IconId::Settings, || {
                                    t("alerts.manage").to_owned()
                                })),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = events_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.open_alert_events();
                                        }
                                        publish(
                                            &press_session,
                                            events_model,
                                            events_rows,
                                            events_search,
                                        );
                                    }
                                })
                                .child(icon_label(IconId::Alert, move || {
                                    let bound = shown_model.get();
                                    let title = t("events.title");
                                    if bound.alert_events_unread > 0 {
                                        format!("{title} ({})", bound.alert_events_unread)
                                    } else {
                                        title.to_owned()
                                    }
                                })),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = views_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.open_saved_views();
                                        }
                                        publish(
                                            &press_session,
                                            views_model,
                                            views_rows,
                                            views_search,
                                        );
                                    }
                                })
                                .test_id("nsh-open-saved-views")
                                .child(icon_label(IconId::Search, || {
                                    t("saved_views.title").to_owned()
                                })),
                        ),
                )
        }
    })
}

/// One action pill: a small semantic mark beside its label.
fn icon_label(icon: IconId, label: impl Fn() -> String + 'static) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(icon_glyph(icon, || px(12.0), || theme().foreground))
        .child(text(label).text_color(move || theme().foreground))
}

/// One alert in the Alerts list: its mark, its title and its detail on ONE
/// line, so a stack of alerts scans as a list instead of a paragraph.
fn alert_row(row: ReadSignal<ListRow>) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .min_w_0()
        .w_full()
        .child(
            view()
                .flex_shrink_0()
                .w(px(20.0))
                .h(px(20.0))
                .rounded_full()
                .bg(move || fact_tone_color(FactTone::Health).opacity(0.16))
                .items_center()
                .justify_center()
                .child(icon_glyph(
                    IconId::Alert,
                    || px(12.0),
                    || fact_tone_color(FactTone::Health),
                )),
        )
        .child(
            text(move || row.get().title.clone())
                .flex_shrink_0()
                .number_of_lines(1)
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().foreground),
        )
        .child(
            text(move || row.get().detail.clone())
                .min_w_0()
                .flex_1()
                .truncate()
                .number_of_lines(1)
                .text_color(move || theme().muted_foreground),
        )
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
    )
}

pub(super) fn containers_bar(
    _bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    _bar_rows: Signal<Vec<ProcRow>>,
    _bar_search: Signal<String>,
) -> impl IntoElement {
    when(
        move || bar_model.get().containers.is_some(),
        move || {
            // The owner publishes typed container rows; the panel reads them
            // instead of re-parsing a flattened text line.
            let surface = computed(move || bar_model.with(|vm| vm.container_surface.clone()));
            containers_panel(surface)
        },
    )
}

pub(super) fn smart_details_bar(
    _session: SharedSession,
    model: Signal<ViewModel>,
    _rows: Signal<Vec<ProcRow>>,
    _search: Signal<String>,
) -> impl IntoElement {
    smart_inspector(computed(move || model.with(|vm| vm.smart_details.clone())))
}

pub(super) fn health_bar(
    _bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    _bar_rows: Signal<Vec<ProcRow>>,
    _bar_search: Signal<String>,
) -> impl IntoElement {
    when(
        move || bar_model.get().health.is_some(),
        move || {
            // The owner already publishes the typed groups; the panel reads
            // them directly instead of re-parsing a flattened text blob.
            let groups = computed(move || bar_model.with(|vm| vm.system_health.clone()));
            health_panel(groups)
        },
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
            view().flex_row().flex_wrap().gap_2().child(each(
                move || ServiceFilter::ALL.to_vec(),
                |filter| filter.id_str().to_owned(),
                move |item: ReadSignal<ServiceFilter>, _index: ReadSignal<usize>| {
                    let press_session = press_session.clone();
                    let active =
                        move || list_model.with(|vm| vm.service_filter == item.get().id_str());
                    style_pill_button(
                        nsh_base::button()
                            .test_id(&format!(
                                "nsh-service-filter-{}",
                                item.get_untracked().id_str()
                            ))
                            .selected(active)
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
                            }),
                        active,
                    )
                    .child(
                        text(move || t(item.get().label_key()).to_owned())
                            .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                            .text_color(move || {
                                if active() {
                                    theme().primary_foreground
                                } else {
                                    theme().foreground
                                }
                            }),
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
        .child(proc_menu::primary_process_actions(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(when(
            move || bar_model.get().page == PageKind::Performance,
            {
                let press_session = bar_session.clone();
                let press_model = bar_model;
                let press_rows = bar_rows;
                let press_search = bar_search;
                move || {
                    crate::root::action_button()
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
    _bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    _bar_rows: Signal<Vec<ProcRow>>,
    _bar_search: Signal<String>,
    present: F,
    text_of: G,
) -> impl IntoElement
where
    F: Fn(&ViewModel) -> bool + 'static,
    G: Fn(&ViewModel) -> String + 'static,
{
    let text_of = Rc::new(text_of);
    when(move || present(&bar_model.get()), {
        let shown_model = bar_model;
        move || {
            let text_of = Rc::clone(&text_of);
            surface_subcard().gap_3().p_3().child(
                text(move || text_of(&shown_model.get())).text_color(move || theme().foreground),
            )
        }
    })
}
