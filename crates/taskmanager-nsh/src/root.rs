//! The NSH root component: shared-shell pages bound to live projections.
//!
//! The component owns one [`Session`] (shared shell + app-host client).
//! A one-second tick task performs the bounded non-blocking drain on the
//! engine thread and republishes the projection into a signal; page
//! buttons submit shell actions through the same session. Demo mode
//! binds the shell fixture and performs no host I/O.

use std::sync::OnceLock;

use nsh_base::theme;
use nsh_core::FontSmoothing;
use nsh_core::LineHeight;
use nsh_core::element::KeyEvent;
use nsh_core::geometry::{Length, px};
use nsh_core::prelude::*;
use taskforest_core::core::config::TEXT_RENDERING_GRAYSCALE;
use taskmanager_application::i18n::t;
use taskmanager_application::{AppAction, AppPage, RefreshRequest};
use taskmanager_assets::product::NAME;
use taskmanager_shell::presentation::observed_precise_percentage;
use taskmanager_theme::Skin;

mod bars;
mod charts;
mod rows;
mod run_bars;
mod settings_bar;
mod sidebar;
mod sort_header;
mod table;

use crate::bridge::{
    ListRow, PageKind, ProcRow, Session, SessionStatus, SharedSession, ViewModel, borrow_session,
};
use crate::theme_binding::{tokens_for, tokens_for_skin_fonts};
use bars::{
    about_app_bar, about_bar, action_bar, alerts_bar, containers_bar, health_bar, help_bar,
    properties_bar, service_details_bar, service_filter_rows, smart_details_bar,
};
use charts::{chart_window, performance_charts};
use run_bars::{affinity_bar, diagnostic_bar, dialog_bar, first_run_bar, run_task_bar};
use settings_bar::settings_bar;
use table::applications_table;

static DEMO_MODE: OnceLock<bool> = OnceLock::new();

/// Record the harness demo flag before the engine starts (one root app
/// per process, set once from `run_gui`).
pub fn set_demo(demo: bool) {
    let _ = DEMO_MODE.set(demo);
}

fn demo_mode() -> bool {
    DEMO_MODE.get().copied().unwrap_or(false)
}

/// Bind the persisted text-rendering token to the NSH font-smoothing
/// style: grayscale requests antialiased glyphs, the platform default
/// and subpixel keep the platform's own rendering (`Auto`).
fn smoothing_for(token: &str) -> FontSmoothing {
    if token == TEXT_RENDERING_GRAYSCALE {
        FontSmoothing::Antialiased
    } else {
        FontSmoothing::Auto
    }
}

fn pct(value: Option<f32>) -> String {
    observed_precise_percentage(value)
}

fn stats_line(model: &ViewModel) -> String {
    format!(
        "{} {} · {} {} · {} {}",
        t("common.cpu"),
        pct(model.cpu_percent),
        t("common.memory"),
        pct(model.mem_used_percent),
        t("common.up_time"),
        model
            .uptime_secs
            .map_or_else(|| "—".to_owned(), |s| s.to_string()),
    )
}

fn header_text(model: &ViewModel) -> String {
    let mut out = format!(
        "{}: {}",
        t("common.processes"),
        model
            .total_processes
            .map_or_else(|| "—".to_owned(), |n| n.to_string())
    );
    if model.rows.is_empty() {
        out.push_str(&format!(
            "\n{}",
            match model.status {
                SessionStatus::Waiting => t("status.waiting_for_snapshot").to_owned(),
                _ => t("empty.no_processes_reported").to_owned(),
            }
        ));
    }
    out
}

thread_local! {
    /// Skin token currently applied to the NSH token set (engine thread).
    static APPLIED_SKIN: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Rebind NSH tokens from the owner palette when the persisted
/// `skin|ui_font|mono_font|mode|hc` theme key changes (launch default
/// is the Gnome binding in `lib`).
fn apply_skin(token: &str) {
    APPLIED_SKIN.with(|applied| {
        let mut applied = applied.borrow_mut();
        if applied.as_str() != token {
            *applied = token.to_owned();
            let mut parts = token.split('|');
            let skin = parts
                .next()
                .and_then(Skin::from_config_token)
                .unwrap_or(Skin::Gnome);
            let ui_font = parts.next().unwrap_or_default();
            let mono_font = parts.next().unwrap_or_default();
            let mode = parts.next().unwrap_or_default();
            let high_contrast = parts.next() == Some("1");
            if token.contains('|') {
                set_tokens(tokens_for_skin_fonts(
                    skin,
                    ui_font,
                    mono_font,
                    mode,
                    high_contrast,
                ));
            } else {
                set_tokens(tokens_for(skin));
            }
        }
    });
}

/// Republish the session projection into the model and row signals.
pub(super) fn publish(
    session: &SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) {
    let fresh = borrow_session(session).view_model();
    apply_skin(&fresh.theme_key);
    rows.set(if fresh.page == PageKind::Applications {
        fresh.rows.clone()
    } else {
        Vec::new()
    });
    search.set(fresh.search_query.clone());
    model.set(fresh);
}

fn page_body(model: &ViewModel) -> String {
    match model.page {
        PageKind::Applications => header_text(model),
        PageKind::Performance => {
            let mut out = stats_line(model);
            if !model.cpu_spark.is_empty() || !model.mem_spark.is_empty() {
                out.push_str(&format!(
                    "\n{} {}\n{} {}",
                    t("common.cpu"),
                    model.cpu_spark,
                    t("common.memory"),
                    model.mem_spark
                ));
            }
            out
        }
        PageKind::System | PageKind::Other => stats_line(model),
        PageKind::Services => list_text(&model.services),
        PageKind::Startup => list_text(&model.startup),
        PageKind::Users => list_text(&model.sessions),
        PageKind::AppHistory => model.history_status.clone().unwrap_or_default(),
    }
}

fn list_text(rows: &[crate::bridge::ListRow]) -> String {
    if rows.is_empty() {
        return t("empty.unavailable_title").to_owned();
    }
    let mut out = String::new();
    for row in rows {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("{}  {}", row.title, row.detail));
    }
    out
}

fn note_text(model: &ViewModel) -> String {
    match model.status {
        SessionStatus::Demo => t("demo.no_host_actions").to_owned(),
        SessionStatus::Waiting => t("status.waiting_for_snapshot").to_owned(),
        SessionStatus::Failed => model.error.clone().unwrap_or_default(),
        SessionStatus::Ready => String::new(),
    }
}

fn page_list(model: &ViewModel) -> Vec<ListRow> {
    match model.page {
        PageKind::Services => model.services.clone(),
        PageKind::Startup => model.startup.clone(),
        PageKind::Users => model.sessions.clone(),
        PageKind::AppHistory => model.history_rows.clone(),
        PageKind::Performance => {
            let mut rows = model.disk_rows.clone();
            rows.extend(model.device_rows.iter().cloned());
            rows
        }
        _ => Vec::new(),
    }
}

/// Root surface of the NSH product.
#[component]
pub fn TaskForestRoot() -> impl IntoElement {
    let demo = demo_mode();
    let session: SharedSession = std::rc::Rc::new(std::cell::RefCell::new(if demo {
        Session::demo()
    } else {
        Session::live_or_failed()
    }));
    let initial = borrow_session(&session).view_model();
    let smoothing = smoothing_for(&initial.text_rendering);
    let rows = signal(if initial.page == PageKind::Applications {
        initial.rows.clone()
    } else {
        Vec::new()
    });
    let search = signal(initial.search_query.clone());
    let model = signal(initial);
    if borrow_session(&session).live_enabled() {
        let tick_session = session.clone();
        let tick_model = model;
        let tick_rows = rows;
        let tick_search = search;
        spawn(async move {
            loop {
                timer(std::time::Duration::from_secs(1)).await;
                {
                    let mut guard = borrow_session(&tick_session);
                    guard.drain();
                }
                publish(&tick_session, tick_model, tick_rows, tick_search);
            }
        });
    }
    let refresh_session = session.clone();
    let refresh_model = model;
    let refresh_rows = rows;
    let refresh_search = search;
    let key_session = session.clone();
    let key_model = model;
    let key_rows = rows;
    let key_search = search;
    let bar_session = session.clone();
    let bar_model = model;
    let bar_rows = rows;
    let bar_search = search;
    let page_button = |label: &'static str, page: AppPage| {
        let button_session = session.clone();
        let button_model = model;
        let button_rows = rows;
        let button_search = search;
        nsh_base::button()
            .on_press(move || {
                {
                    let mut guard = borrow_session(&button_session);
                    guard.act(AppAction::SelectPage(page));
                }
                publish(&button_session, button_model, button_rows, button_search);
            })
            .child(text(label).text_color(move || theme().foreground))
    };
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_4()
        .bg(move || theme().background)
        .font_smoothing(smoothing)
        .text_size(move || Length::from(px(model.get().ui_font_size)))
        .line_height(move || LineHeight::Multiple(model.get().density_line_height))
        .focusable(true)
        .on_key_down(move |event: &KeyEvent| {
            let modifiers = &event.modifiers;
            let (ctrl, alt, shift, platform) = (
                modifiers.ctrl,
                modifiers.alt,
                modifiers.shift,
                modifiers.cmd,
            );
            {
                let mut guard = borrow_session(&key_session);
                guard.handle_key(&event.key, ctrl, alt, shift, platform);
            }
            publish(&key_session, key_model, key_rows, key_search);
        })
        .child(text(NAME).text_color(move || theme().foreground))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(page_button(t("tab.apps"), AppPage::Applications))
                .child(page_button(t("tab.performance"), AppPage::Performance))
                .child(page_button(t("tab.services"), AppPage::Services))
                .child(page_button(t("tab.startup"), AppPage::Startup))
                .child(page_button(t("tab.users"), AppPage::Users))
                .child(page_button(t("tab.system"), AppPage::System))
                .child(page_button(t("tab.apphistory"), AppPage::AppHistory)),
        )
        .child({
            let input_session = session.clone();
            let input_model = model;
            let input_rows = rows;
            let input_search = search;
            nsh_base::input()
                .value(search)
                .placeholder(t("search.processes"))
                .on_change(move |text: &str| {
                    {
                        let mut guard = borrow_session(&input_session);
                        guard.set_search(text);
                    }
                    publish(&input_session, input_model, input_rows, input_search);
                })
        })
        .child(text(move || page_body(&model.get())).text_color(move || theme().foreground))
        .child(when(move || model.get().page == PageKind::Applications, {
            let table_session = session.clone();
            let table_model = model;
            let table_rows = rows;
            let table_search = search;
            move || applications_table(table_session.clone(), table_model, table_rows, table_search)
        }))
        .child(service_filter_rows(session.clone(), model, rows, search))
        .child(when(move || model.get().page != PageKind::Applications, {
            let list_model = model;
            let list_session = session.clone();
            let list_pub_model = model;
            let list_pub_rows = rows;
            let list_pub_search = search;
            move || {
                scroll().flex_1().child(each(
                    move || page_list(&list_model.get()),
                    |row: &ListRow| row.key.clone(),
                    {
                        let press_session = list_session.clone();
                        move |item: ReadSignal<ListRow>, index: ReadSignal<usize>| {
                            text(move || {
                                let row = item.get();
                                let marker = if list_model.get().list_cursor == index.get() {
                                    "▸"
                                } else {
                                    " "
                                };
                                format!("{marker} {:<28} {}", row.title, row.detail)
                            })
                            .text_color(move || theme().foreground)
                            .on_press({
                                let press_session = press_session.clone();
                                move || {
                                    let at = index.get();
                                    {
                                        let mut guard = borrow_session(&press_session);
                                        guard.select_list_row(at);
                                    }
                                    publish(
                                        &press_session,
                                        list_pub_model,
                                        list_pub_rows,
                                        list_pub_search,
                                    );
                                }
                            })
                        }
                    },
                ))
            }
        }))
        .child(dialog_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(about_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(action_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(about_app_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(help_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(diagnostic_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(first_run_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(run_task_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(affinity_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(service_details_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(performance_charts(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(chart_window(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(settings_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(alerts_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(properties_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(containers_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(health_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(smart_details_bar(
            bar_session.clone(),
            bar_model,
            bar_rows,
            bar_search,
        ))
        .child(
            text(move || {
                let bound = model.get();
                match &bound.selected_detail {
                    Some(detail) => format!("{}:\n{detail}", t("hint.selected")),
                    None => match &bound.selected_summary {
                        Some(summary) => format!("{}: {summary}", t("hint.selected")),
                        None => String::new(),
                    },
                }
            })
            .text_color(move || theme().foreground),
        )
        .child(
            text(move || note_text(&refresh_model.get()))
                .text_color(move || theme().muted_foreground),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = refresh_session.clone();
                            move || {
                                let shared = press_session.clone();
                                let target = refresh_model;
                                {
                                    let mut guard = borrow_session(&shared);
                                    guard.act(AppAction::Refresh(RefreshRequest::Dashboard));
                                    guard.drain();
                                }
                                publish(&shared, target, refresh_rows, refresh_search);
                            }
                        })
                        .child(text(t("common.refresh")).text_color(move || theme().foreground)),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = refresh_session.clone();
                            move || {
                                let shared = press_session.clone();
                                let target = refresh_model;
                                {
                                    let mut guard = borrow_session(&shared);
                                    guard.open_about();
                                }
                                publish(&shared, target, refresh_rows, refresh_search);
                            }
                        })
                        .child(
                            text(t("system_about.title")).text_color(move || theme().foreground),
                        ),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = refresh_session.clone();
                            move || {
                                let shared = press_session.clone();
                                let target = refresh_model;
                                {
                                    let mut guard = borrow_session(&shared);
                                    guard.open_settings();
                                }
                                publish(&shared, target, refresh_rows, refresh_search);
                            }
                        })
                        .child(text(t("tab.settings")).text_color(move || theme().foreground)),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = refresh_session.clone();
                            move || {
                                let shared = press_session.clone();
                                let target = refresh_model;
                                {
                                    let mut guard = borrow_session(&shared);
                                    guard.open_alerts();
                                }
                                publish(&shared, target, refresh_rows, refresh_search);
                            }
                        })
                        .child(text(t("tab.alerts")).text_color(move || theme().foreground)),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = refresh_session.clone();
                            move || {
                                let shared = press_session.clone();
                                let target = refresh_model;
                                {
                                    let mut guard = borrow_session(&shared);
                                    guard.open_about_app();
                                }
                                publish(&shared, target, refresh_rows, refresh_search);
                            }
                        })
                        .child(text(t("about.title")).text_color(move || theme().foreground)),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = refresh_session.clone();
                            move || {
                                let shared = press_session.clone();
                                let target = refresh_model;
                                {
                                    let mut guard = borrow_session(&shared);
                                    guard.open_help();
                                }
                                publish(&shared, target, refresh_rows, refresh_search);
                            }
                        })
                        .child(text(t("settings.keyboard")).text_color(move || theme().foreground)),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = refresh_session.clone();
                            move || {
                                let shared = press_session.clone();
                                let target = refresh_model;
                                {
                                    let mut guard = borrow_session(&shared);
                                    guard.open_run_task();
                                }
                                publish(&shared, target, refresh_rows, refresh_search);
                            }
                        })
                        .child(text(t("common.run")).text_color(move || theme().foreground)),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = refresh_session.clone();
                            move || {
                                let shared = press_session.clone();
                                let target = refresh_model;
                                {
                                    let mut guard = borrow_session(&shared);
                                    guard.open_diagnostic();
                                }
                                publish(&shared, target, refresh_rows, refresh_search);
                            }
                        })
                        .child(
                            text(t("diagnostics.action")).text_color(move || theme().foreground),
                        ),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = refresh_session.clone();
                            move || {
                                let shared = press_session.clone();
                                let target = refresh_model;
                                {
                                    let mut guard = borrow_session(&shared);
                                    guard.open_containers();
                                }
                                publish(&shared, target, refresh_rows, refresh_search);
                            }
                        })
                        .child(text(t("tab.containers")).text_color(move || theme().foreground)),
                )
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = refresh_session.clone();
                            move || {
                                let shared = press_session.clone();
                                let target = refresh_model;
                                {
                                    let mut guard = borrow_session(&shared);
                                    guard.open_health();
                                }
                                publish(&shared, target, refresh_rows, refresh_search);
                            }
                        })
                        .child(text(t("health.title")).text_color(move || theme().foreground)),
                ),
        )
}
