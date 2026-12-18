//! The original Settings sections over the shared owner axes.

use nsh_base::{SelectItem, SelectValue, theme};
use nsh_core::prelude::*;
use taskforest_core::core::config::{
    STARTUP_PAGE_REMEMBER, WINDOW_DECORATIONS_CUSTOM, WINDOW_DECORATIONS_NATIVE,
};
use taskmanager_application::i18n::{Language, t};
use taskmanager_shell::presentation::missing_value;
use taskmanager_theme::tokens::{RowDensity, UiSize};
use taskmanager_theme::{
    resolve_fonts, FontChoice, FontPreference, FontRole, LightDark, ModePreference, Skin,
};
use taskmanager_ui_contract::presentation::settings::{CAPACITY_CHOICES, REFRESH_CHOICES_MS};

use super::{Choice, Label, Settings, SettingsLayout};
use crate::bridge::Session;
use crate::bridge::settings_axes::{
    PrivilegeRowView, SettingsAction, SettingsChoice, SettingsInfo, StartupPreference,
};
use crate::theme_binding::font_availability;
use crate::ui::global::{GlobalHost, settings_hint};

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

/// Resolve the same concrete families that the configured NSH theme binds.
/// The settings row reports the owner-resolved family, not the persisted
/// system/bundled token, matching the GPUI effective-font summary.
fn effective_font_summary_tokens(
    ui_token: &str,
    mono_token: &str,
    skin_token: &str,
) -> String {
    let availability = font_availability();
    let preference =
        FontPreference::from_config_tokens(ui_token, mono_token, availability);
    let skin = Skin::from_config_token(skin_token).unwrap_or(Skin::Gnome);
    let resolved = resolve_fonts(preference, skin, availability);
    t("settings.font_effective")
        .replace("{ui}", resolved.ui)
        .replace("{mono}", resolved.mono)
}

fn effective_font_summary(info: &SettingsInfo) -> String {
    effective_font_summary_tokens(&info.ui_font, &info.mono_font, &info.skin)
}

const SETTINGS_SECTION_DEVICES: &str = "settings.section.devices";
const SETTINGS_SECTION_ADDITIONAL_SETUP: &str = "settings.section.additional_setup";
const SETTINGS_SECTION_PRIVILEGES: &str = "settings.section.privileges";
const SETTINGS_SECTION_PERFORMANCE: &str = "settings.section.performance";
const SETTINGS_SECTION_GRAPH_SETTINGS: &str = "settings.section.graph_settings";
const SETTINGS_SECTION_APPS: &str = "settings.section.apps";
const SETTINGS_SECTION_HISTORY: &str = "settings.section.history_persistence";

impl Settings {
    pub(super) fn general(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let layout = self.layout;
        self.column()
            .child(self.choices("settings.language", Language::ALL.map(lang_choice)))
            .child(
                self.column()
                    .child(self.heading("settings.keyboard", false))
                    .child(self.label(
                        move || {
                            model.with(|_| {
                                settings_hint(if layout.desktop() {
                                    GlobalHost::Desktop
                                } else {
                                    GlobalHost::Terminal
                                })
                            })
                        },
                        true,
                    ))
                    .child(self.tap(
                        "nsh-settings-shortcuts",
                        move || model.with(|_| t("help.open_shortcuts").to_owned()),
                        || false,
                        SettingsAction::OpenShortcuts,
                    )),
            )
            .child(self.choices(
                "settings.startup_page",
                StartupPreference::ALL.map(|value| Choice {
                    token: value.label_key(),
                    label: Label::Key(value.label_key()),
                    value: SettingsChoice::Startup(value),
                }),
            ))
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
            fonts = fonts.child(self.label(
                move || {
                    model.with(|info| {
                        info.as_ref()
                            .map_or_else(String::new, effective_font_summary)
                    })
                },
                true,
            ));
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

        // Keep the shared NSH tree in the same System section order as the
        // 0.6.2 GPUI Settings view. Hosts only adapt controls inside each
        // section; they do not reorder the product surface.
        let devices = self
            .column()
            .test_id(SETTINGS_SECTION_DEVICES)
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

        let privileges = self
            .column()
            .test_id(SETTINGS_SECTION_PRIVILEGES)
            .child(self.privileges());

        let performance = self
            .column()
            .test_id(SETTINGS_SECTION_PERFORMANCE)
            .child(self.heading("settings.performance", false))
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
            );

        let mut graph_settings = self
            .column()
            .test_id(SETTINGS_SECTION_GRAPH_SETTINGS)
            .child(self.heading("settings.graph_settings", false))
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
            ));
        if self.layout.desktop() {
            // GPUI's graph settings expose sliding transitions as a live,
            // persisted preference. The owner axis already exists in the
            // shared bridge, so desktop must not report it as unavailable.
            graph_settings = graph_settings.child(self.switch(
                "settings.sliding_graphs",
                |s| s.sliding_graphs,
                Session::toggle_sliding_graphs,
            ));
        } else {
            // The terminal host does not own animation timing. Keep the
            // explicit unavailable state rather than implying that a cell
            // toggle changes the renderer.
            graph_settings = graph_settings.child(
                self.unavailable("settings.sliding_graphs", "settings.host_unavailable"),
            );
        }

        let mut apps = self
            .column()
            .test_id(SETTINGS_SECTION_APPS)
            .child(self.heading("settings.apps", false));
        if self.layout.desktop() {
            apps = apps.child(self.switch(
                "settings.gray_zero_values",
                |s| s.gray_zero_values,
                Session::toggle_gray_zero_values,
            ));
        } else {
            apps = apps.child(
                self.unavailable("settings.gray_zero_values", "settings.host_unavailable"),
            );
        }

        let history = self
            .column()
            .test_id(SETTINGS_SECTION_HISTORY)
            .child(self.heading("settings.history_persistence", false))
            .child(self.switch(
                "settings.history_persistence",
                |s| s.history_persistence,
                Session::toggle_history_persistence,
            ))
            .child(self.plain("settings.history_persistence_detail", true));

        let mut system = self.column().child(devices);
        if self.layout.desktop() {
            let setup_visible = model;
            let setup_caption = model;
            let setup = self.clone();
            system = system.child(when(
                move || {
                    setup_visible.with(|m| {
                        m.as_ref()
                            .is_some_and(|settings| settings.setup_available)
                    })
                },
                move || {
                    setup
                        .column()
                        .test_id(SETTINGS_SECTION_ADDITIONAL_SETUP)
                        .child(setup.heading("settings.additional_setup", false))
                        .child(setup.plain("settings.additional_setup_detail", true))
                        .child(setup.tap(
                            "settings.additional_setup_open",
                            move || {
                                setup_caption
                                    .with(|_| t("settings.additional_setup_open").to_owned())
                            },
                            || false,
                            SettingsAction::Adjust(Session::open_first_run),
                        ))
                },
            ));
        }
        system
            .child(privileges)
            .child(performance)
            .child(graph_settings)
            .child(apps)
            .child(history)
    }

    pub(super) fn notifications(&self) -> impl IntoElement + use<> {
        self.column()
            .child(self.switch(
                "settings.desktop_notifications",
                |s| s.notify_enabled,
                Session::toggle_notifications,
            ))
            .child(self.plain("settings.desktop_notifications_hint", true))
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

#[cfg(test)]
mod system_order_tests {
    use super::{
        SETTINGS_SECTION_ADDITIONAL_SETUP, SETTINGS_SECTION_APPS, SETTINGS_SECTION_DEVICES,
        SETTINGS_SECTION_GRAPH_SETTINGS, SETTINGS_SECTION_HISTORY, SETTINGS_SECTION_PERFORMANCE,
        SETTINGS_SECTION_PRIVILEGES,
    };

    #[test]
    fn legacy_system_order_keeps_setup_optional() {
        let without_setup = [
            SETTINGS_SECTION_DEVICES,
            SETTINGS_SECTION_PRIVILEGES,
            SETTINGS_SECTION_PERFORMANCE,
            SETTINGS_SECTION_GRAPH_SETTINGS,
            SETTINGS_SECTION_APPS,
            SETTINGS_SECTION_HISTORY,
        ];
        let with_setup = [
            SETTINGS_SECTION_DEVICES,
            SETTINGS_SECTION_ADDITIONAL_SETUP,
            SETTINGS_SECTION_PRIVILEGES,
            SETTINGS_SECTION_PERFORMANCE,
            SETTINGS_SECTION_GRAPH_SETTINGS,
            SETTINGS_SECTION_APPS,
            SETTINGS_SECTION_HISTORY,
        ];
        assert_eq!(
            without_setup,
            [
                "settings.section.devices",
                "settings.section.privileges",
                "settings.section.performance",
                "settings.section.graph_settings",
                "settings.section.apps",
                "settings.section.history_persistence",
            ]
        );
        assert_eq!(
            with_setup,
            [
                "settings.section.devices",
                "settings.section.additional_setup",
                "settings.section.privileges",
                "settings.section.performance",
                "settings.section.graph_settings",
                "settings.section.apps",
                "settings.section.history_persistence",
            ]
        );
    }
}

fn base(binary: bool) -> String {
    t(if binary {
        "settings.base_2"
    } else {
        "settings.base_10"
    })
    .to_owned()
}

#[cfg(test)]
mod effective_font_summary_tests {
    use super::{effective_font_summary_tokens, FontRole};

    #[test]
    fn resolves_bundled_roles_into_the_localized_summary() {
        let summary = effective_font_summary_tokens(
            FontRole::Ui.bundled_family(),
            FontRole::Mono.bundled_family(),
            "GNOME",
        );
        assert!(summary.contains(FontRole::Ui.bundled_family()));
        assert!(summary.contains(FontRole::Mono.bundled_family()));
        assert!(!summary.contains("{ui}"));
        assert!(!summary.contains("{mono}"));
    }
}
