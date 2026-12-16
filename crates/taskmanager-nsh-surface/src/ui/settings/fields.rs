//! The original Settings sections over the shared owner axes.

use nsh_base::{SelectItem, SelectValue, theme};
use nsh_core::prelude::*;
use taskforest_core::core::config::{
    STARTUP_PAGE_REMEMBER, WINDOW_DECORATIONS_CUSTOM, WINDOW_DECORATIONS_NATIVE,
};
use taskmanager_application::CommandId;
use taskmanager_application::i18n::{Language, t};
use taskmanager_shell::presentation::missing_value;
use taskmanager_shell::{command_help, page_help};
use taskmanager_theme::tokens::{RowDensity, UiSize};
use taskmanager_theme::{FontChoice, FontRole, LightDark, ModePreference, Skin};
use taskmanager_ui_contract::presentation::settings::{CAPACITY_CHOICES, REFRESH_CHOICES_MS};

use super::{Choice, Label, Settings, SettingsLayout};
use crate::bridge::Session;
use crate::bridge::settings_axes::{
    PrivilegeRowView, SettingsAction, SettingsChoice, SettingsInfo, StartupPreference,
};
use crate::theme_binding::font_availability;

pub(super) fn selected(choice: SettingsChoice, info: &SettingsInfo) -> bool {
    match choice {
        SettingsChoice::Language(value) => Language::from_code(&info.language) == Some(value),
        SettingsChoice::Startup(value) => {
            let token = if info.startup_page.is_empty() {
                STARTUP_PAGE_REMEMBER
            } else {
                &info.startup_page
            };
            value.token() == token
        }
        SettingsChoice::Skin(value) => {
            Skin::from_config_token(&info.skin).unwrap_or(Skin::Gnome) == value
        }
        SettingsChoice::Mode(value) => ModePreference::from_config_token(&info.mode) == value,
        SettingsChoice::Size(value) => UiSize::from_config_token(&info.ui_size) == value,
        SettingsChoice::Density(value) => {
            RowDensity::from_config_token(&info.density).unwrap_or_default() == value
        }
        SettingsChoice::Font(role, value) => {
            FontChoice::from_config_token(font_token(info, role), role, font_availability())
                == value
        }
        SettingsChoice::Refresh(value) => info.refresh_ms == value,
        SettingsChoice::Capacity(value) => usize::try_from(info.graph_data_points) == Ok(value),
    }
}

pub(super) fn mode_key(value: ModePreference) -> &'static str {
    match value {
        ModePreference::FollowNative => "settings.system",
        ModePreference::Explicit(light) => match light {
            LightDark::Light => "settings.light",
            LightDark::Dark => "settings.dark",
            LightDark::EyeForest => "settings.eyeforest",
        },
    }
}

fn size_key(value: UiSize) -> &'static str {
    match value {
        UiSize::Small => "settings.ui_size_small",
        UiSize::Standard => "settings.ui_size_standard",
        UiSize::Large => "settings.ui_size_large",
    }
}

fn density_key(value: RowDensity) -> &'static str {
    match value {
        RowDensity::Compact => "settings.density_compact",
        RowDensity::Comfortable => "settings.density_comfortable",
    }
}

fn lang_choice(value: Language) -> Choice {
    Choice {
        token: value.code(),
        label: Label::Key(value.self_name_key()),
        value: SettingsChoice::Language(value),
    }
}

fn font_token(info: &SettingsInfo, role: FontRole) -> &str {
    match role {
        FontRole::Ui => &info.ui_font,
        FontRole::Mono => &info.mono_font,
    }
}

fn font_key(role: FontRole) -> &'static str {
    match role {
        FontRole::Ui => "settings.font_ui",
        FontRole::Mono => "settings.font_mono",
    }
}

impl Settings {
    pub(super) fn general(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let layout = self.layout;
        self.column()
            .child(self.choices("settings.language", Language::ALL.map(lang_choice)))
            .child(self.choices(
                "settings.startup_page",
                StartupPreference::ALL.map(|value| Choice {
                    token: value.label_key(),
                    label: Label::Key(value.label_key()),
                    value: SettingsChoice::Startup(value),
                }),
            ))
            .child(
                self.column()
                    .child(self.heading("settings.keyboard", false))
                    .child(self.label(
                        move || {
                            model.with(|_| {
                                let pages = page_help();
                                let range = pages
                                    .first()
                                    .zip(pages.last())
                                    .map_or_else(String::new, |(start, end)| {
                                        format!("{}…{}", start.shortcut, end.shortcut)
                                    });
                                let search = if layout.desktop() { "Ctrl+F" } else { "/" };
                                let mut keys = vec![
                                    format!("{range} {}", t("settings.keys_pages")),
                                    format!("{search} {}", t("settings.keys_search")),
                                    format!("Tab {}", t("settings.keys_focus")),
                                    format!("Esc {}", t("settings.keys_close")),
                                ];
                                if let Some(refresh) = command_help()
                                    .into_iter()
                                    .find(|k| k.command == CommandId::Refresh)
                                {
                                    keys.push(format!("{} {}", refresh.shortcut, refresh.label));
                                }
                                keys.join(" · ")
                            })
                        },
                        true,
                    )),
            )
    }

    pub(super) fn appearance(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let mut controls = self.column();
        if self.layout.desktop() {
            controls = controls
                .child(self.choices(
                    "settings.ui_size",
                    UiSize::ALL.map(|value| Choice {
                        token: value.config_token(),
                        label: Label::Key(size_key(value)),
                        value: SettingsChoice::Size(value),
                    }),
                ))
                .child(self.choices(
                    "settings.density",
                    RowDensity::ALL.map(|value| Choice {
                        token: value.config_token(),
                        label: Label::Key(density_key(value)),
                        value: SettingsChoice::Density(value),
                    }),
                ));
        } else {
            controls = controls
                .child(self.unavailable("settings.ui_size", "settings.font_terminal_hint"))
                .child(self.unavailable("settings.density", "settings.host_unavailable"));
        }
        controls
            .child(self.choices(
                "settings.skin",
                Skin::ALL.map(|value| Choice {
                    token: value.config_token(),
                    label: Label::Text(value.label()),
                    value: SettingsChoice::Skin(value),
                }),
            ))
            .child(self.choices(
                "settings.mode",
                ModePreference::CHOICES.map(|value| Choice {
                    token: value.config_token(),
                    label: Label::Key(mode_key(value)),
                    value: SettingsChoice::Mode(value),
                }),
            ))
            .child(self.switch(
                "settings.high_contrast",
                |s| s.high_contrast,
                Session::toggle_high_contrast,
            ))
            .child(
                self.column()
                    .test_id("settings.window_decorations")
                    .child(self.label(
                        move || {
                            model.with(|m| {
                                let saved = m.as_ref().map_or("", |s| &s.window_decorations);
                                let display = match saved {
                                    WINDOW_DECORATIONS_NATIVE => "settings.deco_native",
                                    WINDOW_DECORATIONS_CUSTOM => "settings.deco_custom",
                                    _ => "settings.deco_system",
                                };
                                format!("{}: {}", t("settings.window_decorations"), t(display))
                            })
                        },
                        false,
                    ))
                    .child(self.plain("settings.host_unavailable", true)),
            )
            .child(self.unavailable("settings.motion", "settings.host_unavailable"))
    }

    pub(super) fn fonts(&self) -> impl IntoElement + use<> {
        let layout = self.layout;
        let mut fonts = self.column();
        if let SettingsLayout::Points(metrics) = layout {
            let model = self.model;
            let availability = font_availability();
            for role in FontRole::ALL {
                let send = self.send.clone();
                let key = font_key(role);
                let caption = move || model.with(|_| SharedString::from(t(key)));
                let select = nsh_base::select()
                    .test_id(&format!("{key}.family"))
                    .accessibility_label(move || Some(caption()))
                    .placeholder(move || {
                        Some(SharedString::from(
                            model.with(|_| t("settings.font_choose")),
                        ))
                    })
                    .searchable(true)
                    .items(move || {
                        model.with(|_| {
                            let system = FontChoice::System;
                            let bundled = FontChoice::Bundled;
                            [
                                SelectItem::new(bundled.config_token(role), role.bundled_family()),
                                SelectItem::new(
                                    system.config_token(role),
                                    t("settings.font_system"),
                                ),
                            ]
                            .into_iter()
                            .chain(availability.custom_families().iter().map(|&name| {
                                SelectItem::new(FontChoice::Custom(name).config_token(role), name)
                            }))
                            .collect::<Vec<_>>()
                        })
                    })
                    .value(move || {
                        let chosen = model.with(|m| {
                            m.as_ref().map(|info| {
                                FontChoice::from_config_token(
                                    font_token(info, role),
                                    role,
                                    availability,
                                )
                                .config_token(role)
                            })
                        });
                        SelectValue::Controlled(chosen.map(SharedString::from))
                    })
                    .min_h(move || metrics.get().control)
                    .bg(move || theme().background)
                    .rounded(move || theme().radius)
                    .on_change(move |value: &Option<SharedString>| {
                        if let Some(token) = value {
                            let next =
                                FontChoice::from_config_token(token.as_str(), role, availability);
                            send(SettingsAction::Choose(SettingsChoice::Font(role, next)));
                        }
                    });
                fonts = fonts.child(self.column().child(self.heading(key, false)).child(select));
            }
            fonts = fonts.child(self.plain("settings.font_hint", true));
        } else {
            fonts = fonts
                .child(self.unavailable("settings.font_ui", "settings.font_terminal_hint"))
                .child(self.heading("settings.font_mono", false));
        }
        fonts.child(self.unavailable(
            "settings.text_rendering",
            "settings.text_rendering_unavailable_generic",
        ))
    }

    pub(super) fn system(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let refreshes = REFRESH_CHOICES_MS.map(|value| Choice {
            token: "",
            label: Label::Interval(value),
            value: SettingsChoice::Refresh(value),
        });
        let capacities = CAPACITY_CHOICES.map(|value| Choice {
            token: "",
            label: Label::Count(value),
            value: SettingsChoice::Capacity(value),
        });
        let devices = self
            .column()
            .child(self.heading("settings.devices", false))
            .child(
                self.row()
                    .child(self.switch(
                        "settings.show_cpu",
                        |s| s.show_cpu,
                        Session::toggle_show_cpu,
                    ))
                    .child(self.switch(
                        "settings.show_memory",
                        |s| s.show_memory,
                        Session::toggle_show_memory,
                    ))
                    .child(self.switch(
                        "settings.show_disks",
                        |s| s.show_disks,
                        Session::toggle_show_disks,
                    ))
                    .child(self.switch(
                        "settings.show_network",
                        |s| s.show_network,
                        Session::toggle_show_network,
                    ))
                    .child(self.switch(
                        "settings.show_gpus",
                        |s| s.show_gpus,
                        Session::toggle_show_gpus,
                    )),
            )
            .child(
                self.row()
                    .child(self.switch(
                        "settings.network_wired",
                        |s| s.show_network_wired,
                        Session::toggle_show_network_wired,
                    ))
                    .child(self.switch(
                        "settings.network_wireless",
                        |s| s.show_network_wireless,
                        Session::toggle_show_network_wireless,
                    ))
                    .child(self.switch(
                        "settings.network_vpn",
                        |s| s.show_network_vpn,
                        Session::toggle_show_network_vpn,
                    ))
                    .child(self.switch(
                        "settings.network_virtual",
                        |s| s.show_network_virtual,
                        Session::toggle_show_network_virtual,
                    ))
                    .child(self.switch(
                        "settings.network_other",
                        |s| s.show_network_other,
                        Session::toggle_show_network_other,
                    )),
            );
        let mut system = self
            .column()
            .child(self.choices("settings.refresh_interval", refreshes))
            .child(
                self.label(
                    move || {
                        model.with(|m| {
                            m.as_ref().map_or_else(missing_value, |v| {
                                format!("{}: {} ms", t("settings.refresh_interval"), v.refresh_ms)
                            })
                        })
                    },
                    true,
                )
                .test_id("nsh-settings-refresh-value"),
            )
            .child(self.switch(
                "settings.history_persistence",
                |s| s.history_persistence,
                Session::toggle_history_persistence,
            ))
            .child(self.plain("settings.history_persistence_detail", true))
            .child(devices)
            .child(self.choices("settings.graph_data_points", capacities))
            .child(self.label(
                move || {
                    model.with(|m| {
                        m.as_ref().map_or_else(missing_value, |v| {
                            format!(
                                "{}: {}",
                                t("settings.graph_data_points"),
                                v.graph_data_points
                            )
                        })
                    })
                },
                true,
            ))
            .child(self.switch(
                "settings.network_dynamic_scaling",
                |s| s.network_dynamic_scaling,
                Session::toggle_network_dynamic_scaling,
            ))
            .child(self.unavailable("settings.sliding_graphs", "settings.host_unavailable"));
        if self.layout.desktop() {
            system = system
                .child(self.switch(
                    "settings.gray_zero_values",
                    |s| s.gray_zero_values,
                    Session::toggle_gray_zero_values,
                ))
                .child(self.tap(
                    "settings.additional_setup_open",
                    move || model.with(|_| t("settings.additional_setup_open").to_owned()),
                    || false,
                    SettingsAction::Adjust(Session::open_first_run),
                ));
        } else {
            system = system
                .child(self.unavailable("settings.gray_zero_values", "settings.host_unavailable"));
        }
        system.child(self.privileges())
    }

    pub(super) fn notifications(&self) -> impl IntoElement + use<> {
        self.column()
            .child(self.switch(
                "settings.desktop_notifications",
                |s| s.notify_enabled,
                Session::toggle_notifications,
            ))
            .child(
                self.row()
                    .child(self.adjust(
                        "settings.quiet_hours_start",
                        |s| quiet_display(s.quiet_hours.map(|q| q.0)),
                        Session::cycle_quiet_start,
                    ))
                    .child(self.adjust(
                        "settings.quiet_hours_end",
                        |s| quiet_display(s.quiet_hours.map(|q| q.1)),
                        Session::cycle_quiet_end,
                    )),
            )
    }

    pub(super) fn units(&self) -> impl IntoElement + use<> {
        self.column().child(
            self.row()
                .child(self.adjust(
                    "settings.memory_usage_unit",
                    |s| unit(s.mem_use_bytes),
                    Session::toggle_memory_use_bytes,
                ))
                .child(self.adjust(
                    "settings.memory_usage_base",
                    |s| base(s.mem_use_base2),
                    Session::toggle_memory_use_base2,
                ))
                .child(self.adjust(
                    "settings.drive_usage_unit",
                    |s| unit(s.drive_use_bytes),
                    Session::toggle_drive_use_bytes,
                ))
                .child(self.adjust(
                    "settings.drive_usage_base",
                    |s| base(s.drive_use_base2),
                    Session::toggle_drive_use_base2,
                ))
                .child(self.adjust(
                    "settings.network_usage_unit",
                    |s| unit(s.network_use_bytes),
                    Session::toggle_network_use_bytes,
                ))
                .child(self.adjust(
                    "settings.network_usage_base",
                    |s| base(s.network_use_base2),
                    Session::toggle_network_use_base2,
                )),
        )
    }

    fn privileges(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let ui = self.clone();
        when(
            move || model.with(|m| m.as_ref().is_some_and(|s| !s.privileges.is_empty())),
            move || {
                let ui = ui.clone();
                ui.column()
                    .child(ui.heading("settings.privileges", false))
                    .child(each(
                        move || {
                            model.with(|m| {
                                m.as_ref().map_or_else(Vec::new, |s| s.privileges.clone())
                            })
                        },
                        |row| row.label_key,
                        {
                            let ui = ui.clone();
                            move |row: ReadSignal<PrivilegeRowView>, _: ReadSignal<usize>| {
                                let key = row.get_untracked().label_key;
                                let authorize = ui.clone();
                                ui.row()
                                    .child(ui.label(
                                        move || {
                                            row.with(|item| {
                                                format!(
                                                    "{}: {}",
                                                    t(item.label_key),
                                                    t(item.state_key)
                                                )
                                            })
                                        },
                                        false,
                                    ))
                                    .child(when(
                                        move || row.with(|item| item.actionable),
                                        move || {
                                            authorize.tap(
                                                key,
                                                move || {
                                                    model.with(|_| {
                                                        t("settings.privileges_authorize")
                                                            .to_owned()
                                                    })
                                                },
                                                || false,
                                                SettingsAction::Authorize(key),
                                            )
                                        },
                                    ))
                            }
                        },
                    ))
            },
        )
    }
}

fn quiet_display(value: Option<u16>) -> String {
    value.map_or_else(
        || t("settings.off").to_owned(),
        |minutes| format!("{:02}:{:02}", minutes / 60, minutes % 60),
    )
}

fn unit(bytes: bool) -> String {
    t(if bytes {
        "settings.bytes"
    } else {
        "settings.bits"
    })
    .to_owned()
}

fn base(binary: bool) -> String {
    t(if binary {
        "settings.base_2"
    } else {
        "settings.base_10"
    })
    .to_owned()
}
