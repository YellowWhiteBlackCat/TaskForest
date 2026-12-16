//! Settings bar of the NSH root: appearance axes bound to the owner
//! configuration snapshot through the bridge session.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::publish;
use taskmanager_nsh_surface::bridge::{ProcRow, Session, SharedSession, ViewModel, borrow_session};

/// One settings axis button: press runs the bridge action through the
/// shared session and republishes (the existing buttons' pattern).
fn axis_button(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
    label_key: &'static str,
    action: fn(&mut Session),
) -> impl IntoElement {
    crate::root::action_button()
        .on_press(move || {
            {
                let mut guard = borrow_session(&bar_session);
                action(&mut guard);
            }
            publish(&bar_session, bar_model, bar_rows, bar_search);
        })
        .child(text(t(label_key)).text_color(move || theme().foreground))
}

pub(super) fn settings_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    when(move || bar_model.get().settings.is_some(), {
        let shown_model = bar_model;
        let setup_session = bar_session.clone();
        let setup_model = bar_model;
        let setup_rows = bar_rows;
        let setup_search = bar_search;
        let skin_session = bar_session.clone();
        let skin_model = bar_model;
        let skin_rows = bar_rows;
        let skin_search = bar_search;
        let fontui_session = bar_session.clone();
        let fontui_model = bar_model;
        let fontui_rows = bar_rows;
        let fontui_search = bar_search;
        let fontmono_session = bar_session.clone();
        let fontmono_model = bar_model;
        let fontmono_rows = bar_rows;
        let fontmono_search = bar_search;
        let lang_session = bar_session.clone();
        let lang_model = bar_model;
        let lang_rows = bar_rows;
        let lang_search = bar_search;
        let size_session = bar_session.clone();
        let size_model = bar_model;
        let size_rows = bar_rows;
        let size_search = bar_search;
        let density_session = bar_session.clone();
        let density_model = bar_model;
        let density_rows = bar_rows;
        let density_search = bar_search;
        let motion_session = bar_session.clone();
        let motion_model = bar_model;
        let motion_rows = bar_rows;
        let motion_search = bar_search;
        let rendering_session = bar_session.clone();
        let rendering_model = bar_model;
        let rendering_rows = bar_rows;
        let rendering_search = bar_search;
        let hist_session = bar_session.clone();
        let hist_model = bar_model;
        let hist_rows = bar_rows;
        let hist_search = bar_search;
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
                        match &bound.settings {
                            Some(info) => {
                                let mut line = format!(
                                "{} · {}: {} · {}: {} · {} ms · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {}",
                                t("tab.settings"),
                                t("settings.skin"),
                                info.skin,
                                t("settings.language"),
                                info.language,
                                info.refresh_ms,
                                t("history.application.title"),
                                if info.history_persistence {
                                    t("common.enabled")
                                } else {
                                    t("common.disabled")
                                },
                                t("settings.font_ui"),
                                info.ui_font,
                                t("settings.font_mono"),
                                info.mono_font,
                                t("settings.ui_size"),
                                info.ui_size,
                                t("settings.density"),
                                info.density,
                                t("settings.motion"),
                                info.motion,
                                t("settings.text_rendering"),
                                if info.text_rendering.is_empty() {
                                    t("settings.text_default")
                                } else {
                                    info.text_rendering.as_str()
                                },
                                );
                                if !info.text_rendering.is_empty() {
                                    line.push_str(&format!(
                                        " · {}",
                                        t("settings.text_rendering_unavailable_generic")
                                    ));
                                }
                                line
                            }
                            None => String::new(),
                        }
                    })
                    .text_color(move || theme().foreground),
                )
                .child(
                    view()
                        .flex_row().flex_wrap()
                        .gap_2()
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = skin_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.cycle_skin();
                                        }
                                        publish(&press_session, skin_model, skin_rows, skin_search);
                                    }
                                })
                                .child(
                                    text(t("settings.skin")).text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = fontui_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.cycle_ui_font();
                                        }
                                        publish(
                                            &press_session,
                                            fontui_model,
                                            fontui_rows,
                                            fontui_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("settings.font_ui"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = fontmono_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.cycle_mono_font();
                                        }
                                        publish(
                                            &press_session,
                                            fontmono_model,
                                            fontmono_rows,
                                            fontmono_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("settings.font_mono"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = size_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.cycle_ui_size();
                                        }
                                        publish(&press_session, size_model, size_rows, size_search);
                                    }
                                })
                                .child(
                                    text(t("settings.ui_size"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = density_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.cycle_density();
                                        }
                                        publish(
                                            &press_session,
                                            density_model,
                                            density_rows,
                                            density_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("settings.density"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = motion_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.cycle_motion();
                                        }
                                        publish(
                                            &press_session,
                                            motion_model,
                                            motion_rows,
                                            motion_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("settings.motion"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = rendering_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.cycle_text_rendering();
                                        }
                                        publish(
                                            &press_session,
                                            rendering_model,
                                            rendering_rows,
                                            rendering_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("settings.text_rendering"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = setup_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.open_first_run();
                                        }
                                        publish(
                                            &press_session,
                                            setup_model,
                                            setup_rows,
                                            setup_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("settings.additional_setup_open"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = lang_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.toggle_language();
                                        }
                                        publish(&press_session, lang_model, lang_rows, lang_search);
                                    }
                                })
                                .child(
                                    text(t("settings.language"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = hist_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.toggle_history_persistence();
                                        }
                                        publish(&press_session, hist_model, hist_rows, hist_search);
                                    }
                                })
                                .child(
                                    text(t("history.application.title"))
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
                                            guard.close_settings();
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
                .child(
                    text(move || stage2_line(&shown_model.get()))
                        .text_color(move || theme().foreground),
                )
                .child(privilege_rows(
                    bar_session.clone(),
                    bar_model,
                    bar_rows,
                    bar_search,
                ))
                .child(text(shortcuts_line()).text_color(move || theme().foreground))
                .child(
                    view()
                        .flex_row().flex_wrap()
                        .gap_2()
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.mode", Session::cycle_mode))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.high_contrast", Session::toggle_high_contrast))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.refresh_interval", Session::cycle_refresh))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.window_decorations", Session::cycle_window_decorations))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.startup_page", Session::cycle_startup_page))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.gray_zero_values", Session::toggle_gray_zero_values))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.desktop_notifications", Session::toggle_notifications))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.quiet_hours_start", Session::cycle_quiet_start))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.quiet_hours_end", Session::cycle_quiet_end)),
                )
                .child(
                    view()
                        .flex_row().flex_wrap()
                        .gap_2()
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.show_cpu", Session::toggle_show_cpu))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.show_memory", Session::toggle_show_memory))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.show_disks", Session::toggle_show_disks))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.show_network", Session::toggle_show_network))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.show_gpus", Session::toggle_show_gpus))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.network_wired", Session::toggle_show_network_wired))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.network_wireless", Session::toggle_show_network_wireless))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.network_vpn", Session::toggle_show_network_vpn))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.network_virtual", Session::toggle_show_network_virtual))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.network_other", Session::toggle_show_network_other))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.graph_data_points", Session::cycle_graph_points))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.sliding_graphs", Session::toggle_sliding_graphs))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.network_dynamic_scaling", Session::toggle_network_dynamic_scaling)),
                )
                .child(
                    view()
                        .flex_row().flex_wrap()
                        .gap_2()
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.memory_usage_unit", Session::toggle_memory_use_bytes))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.memory_usage_base", Session::toggle_memory_use_base2))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.drive_usage_unit", Session::toggle_drive_use_bytes))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.drive_usage_base", Session::toggle_drive_use_base2))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.network_usage_unit", Session::toggle_network_use_bytes))
                        .child(axis_button(bar_session.clone(), bar_model, bar_rows, bar_search, "settings.network_usage_base", Session::toggle_network_use_base2)),
                )
        }
    })
}

fn on_off(value: bool) -> &'static str {
    if value {
        t("common.enabled")
    } else {
        t("common.disabled")
    }
}

/// Second settings line: every Stage-2 axis value from the projected
/// snapshot (mode / contrast / decorations / startup / gray-zero /
/// notifications / graphs / units), mirroring GPUI's settings rows.
fn stage2_line(model: &ViewModel) -> String {
    let Some(info) = &model.settings else {
        return String::new();
    };
    let mode = if info.mode.is_empty() {
        t("settings.system")
    } else {
        info.mode.as_str()
    };
    let decorations = if info.window_decorations.is_empty() {
        t("settings.system")
    } else {
        info.window_decorations.as_str()
    };
    let quiet = info.quiet_hours.map_or_else(
        || "—".to_owned(),
        |(start, end)| format!("{:02}:00–{:02}:00", start / 60, end / 60),
    );
    format!(
        "{}: {} · {}: {} · {}: {} · {}: {} ms · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {}",
        t("settings.mode"),
        mode,
        t("settings.high_contrast"),
        on_off(info.high_contrast),
        t("settings.window_decorations"),
        decorations,
        t("settings.refresh_interval"),
        info.refresh_ms,
        t("settings.startup_page"),
        if info.startup_page.is_empty() {
            t("settings.system")
        } else {
            info.startup_page.as_str()
        },
        t("settings.gray_zero_values"),
        on_off(info.gray_zero_values),
        t("settings.desktop_notifications"),
        on_off(info.notify_enabled),
        t("settings.quiet_hours_start"),
        quiet,
        t("settings.graph_data_points"),
        info.graph_data_points,
        t("settings.sliding_graphs"),
        on_off(info.sliding_graphs),
        t("settings.network_dynamic_scaling"),
        on_off(info.network_dynamic_scaling),
        t("settings.show_cpu"),
        info.show_cpu,
        t("settings.show_memory"),
        info.show_memory,
        t("settings.show_disks"),
        info.show_disks,
        t("settings.show_network"),
        info.show_network,
        t("settings.show_gpus"),
        info.show_gpus,
        t("settings.memory_usage_unit"),
        if info.mem_use_bytes { "B" } else { "b" },
        t("settings.memory_usage_base"),
        if info.mem_use_base2 { "2" } else { "10" },
        t("settings.drive_usage_unit"),
        if info.drive_use_bytes { "B" } else { "b" },
        t("settings.drive_usage_base"),
        if info.drive_use_base2 { "2" } else { "10" },
        t("settings.network_usage_unit"),
        if info.network_use_bytes { "B" } else { "b" },
        t("settings.network_usage_base"),
        if info.network_use_base2 { "2" } else { "10" },
    )
}

/// Permission-center rows: owner label/state copy plus an Authorize
/// button per actionable row (same rows GPUI's center renders).
fn privilege_rows(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let shown_model = bar_model;
    let text_model = bar_model;
    view()
        .flex_col()
        .gap_2()
        .child(
            text(move || {
                let Some(info) = &text_model.get().settings else {
                    return String::new();
                };
                info.privileges
                    .iter()
                    .map(|row| format!("{}: {}", t(row.label_key), t(row.state_key)))
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .text_color(move || theme().foreground),
        )
        .child(
            view().flex_row().flex_wrap().gap_2().children(
                shown_model
                    .get()
                    .settings
                    .map(|info| info.privileges)
                    .unwrap_or_default()
                    .into_iter()
                    .enumerate()
                    .filter(|(_, row)| row.actionable)
                    .map(|(index, row)| {
                        let press_session = bar_session.clone();
                        let label = format!(
                            "{}: {}",
                            t("settings.privileges_authorize"),
                            t(row.label_key)
                        );
                        crate::root::action_button()
                            .on_press(move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.authorize_privilege(index);
                                }
                                publish(&press_session, bar_model, bar_rows, bar_search);
                            })
                            .child(text(label).text_color(move || theme().foreground))
                            .into_element()
                    })
                    .collect::<Vec<_>>(),
            ),
        )
}

/// Keyboard shortcut legend mirroring GPUI's settings shortcut grid
/// (same owner copy keys).
fn shortcuts_line() -> String {
    [
        ("Alt+1…6", "settings.keys_pages"),
        ("Ctrl+F", "settings.keys_search"),
        ("Tab", "settings.keys_focus"),
        ("PgUp/PgDn", "settings.keys_select"),
        ("Enter", "settings.keys_properties"),
        ("Delete", "settings.keys_end_task"),
        ("F5", "settings.keys_refresh"),
        ("F9", "settings.keys_sidebar"),
        ("Esc", "settings.keys_close"),
        ("Ctrl+Space", "settings.keys_pause"),
        ("Ctrl", "settings.keys_pause_hold"),
    ]
    .iter()
    .map(|(keys, label_key)| format!("{keys} {}", t(label_key)))
    .collect::<Vec<_>>()
    .join(" · ")
}
