//! One Settings NSH tree for the desktop dialog and terminal viewport.
//! Sections use the original Settings group order. Hosts supply geometry
//! and the session publisher, not a second preference dictionary.

mod fields;

use std::rc::Rc;

use nsh_base::{ButtonElement, button, switch, theme};
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::missing_value;
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, SPACE_4, SPACE_6, SPACE_8, SPACE_12};

use super::ChromeMetrics;
use super::primitives::{style_pill_button, surface_card};
use crate::bridge::Session;
use crate::bridge::settings_axes::{SettingsAction, SettingsChoice, SettingsInfo};

/// Point controls spend the resolved TaskForest target; cells use the
/// emulator's real row and width and never pretend to resize its fonts.
#[derive(Clone, Copy)]
pub enum SettingsLayout {
    Points(Memo<ChromeMetrics>),
    Cells { columns: Memo<u16>, height: Points },
}

impl SettingsLayout {
    const fn desktop(self) -> bool {
        matches!(self, Self::Points(_))
    }

    fn row_gap(self) -> Points {
        match self {
            Self::Points(_) => px(SPACE_6.0),
            Self::Cells { .. } => Points::ZERO,
        }
    }
}

type Model = Memo<Option<SettingsInfo>>;

/// The host provides a scroll owner and routes the typed action through its
/// existing session publication. Nothing here reads the host filesystem or
/// maintains another copy of configuration.
pub fn settings(
    model: Model,
    layout: SettingsLayout,
    on_change: impl Fn(SettingsAction) + 'static,
) -> impl IntoElement {
    let ui = Settings {
        model,
        layout,
        send: Rc::new(on_change),
    };
    when(move || model.with(Option::is_some), move || ui.groups())
}

#[derive(Clone)]
struct Settings {
    model: Model,
    layout: SettingsLayout,
    send: Rc<dyn Fn(SettingsAction)>,
}

impl Settings {
    fn groups(&self) -> impl IntoElement + use<> {
        let mut content = view()
            .test_id("nsh-settings")
            .min_w_0()
            .flex_col()
            .gap(if self.layout.desktop() {
                px(SPACE_12.0)
            } else {
                Points::ZERO
            })
            .child(
                self.heading("tab.settings", true)
                    .test_id("nsh-settings-title"),
            );
        for (key, body) in [
            ("settings.group_general", self.general().into_element()),
            (
                "settings.group_appearance",
                self.appearance().into_element(),
            ),
            ("settings.group_fonts", self.fonts().into_element()),
            ("settings.group_system", self.system().into_element()),
            (
                "settings.group_notifications",
                self.notifications().into_element(),
            ),
            ("settings.group_units", self.units().into_element()),
        ] {
            let mut heading = self.heading(key, true).test_id(key);
            if self.layout.desktop() {
                heading = heading
                    .pb(px(SPACE_4.0))
                    .border_b_1()
                    .border_color(move || theme().border);
                content = content.child(
                    surface_card()
                        .w_full()
                        .p(px(SPACE_12.0))
                        .gap(px(SPACE_8.0))
                        .child(heading)
                        .child(body),
                );
            } else {
                content = content.child(
                    view()
                        .min_w_0()
                        .gap(self.layout.row_gap())
                        .child(heading)
                        .child(body),
                );
            }
        }
        content
    }

    fn column(&self) -> View {
        view().min_w_0().flex_col().gap(self.layout.row_gap())
    }

    fn row(&self) -> View {
        let row = view()
            .min_w_0()
            .flex_row()
            .flex_wrap()
            .items_center()
            .flex_shrink_0();
        match self.layout {
            SettingsLayout::Points(_) => row.gap(px(SPACE_6.0)),
            SettingsLayout::Cells { columns, .. } => {
                row.gap(move || window().width / f32::from(columns.get().max(1)))
            }
        }
    }

    fn heading(&self, key: &'static str, large: bool) -> Text {
        let label = self
            .plain(key, false)
            .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16));
        match self.layout {
            SettingsLayout::Points(metrics) if large => {
                label.text_size(move || metrics.get().section_font)
            }
            _ => label,
        }
    }

    fn plain(&self, key: &'static str, secondary: bool) -> Text {
        let model = self.model;
        self.label(move || model.with(|_| t(key).to_owned()), secondary)
    }

    fn label(&self, caption: impl Fn() -> String + 'static, secondary: bool) -> Text {
        let label = text(caption).min_w_0().text_color(move || {
            if secondary {
                theme().muted_foreground
            } else {
                theme().foreground
            }
        });
        match self.layout {
            SettingsLayout::Points(_) => label,
            SettingsLayout::Cells { height, .. } => label.h(height).number_of_lines(1),
        }
    }

    fn tap(
        &self,
        id: &str,
        caption: impl Fn() -> String + 'static,
        selected: impl Fn() -> bool + Copy + 'static,
        action: SettingsAction,
    ) -> ButtonElement {
        let run = self.send.clone();
        let label = Rc::new(caption);
        let for_access = label.clone();
        let cell = !self.layout.desktop();
        let control = button()
            .test_id(id)
            .min_w_0()
            .accessibility_label(move || Some(SharedString::from(for_access())))
            .selected(selected)
            .on_press(move || run(action))
            .focus_visible(|s| s.border_1().border_color(move || theme().ring))
            .child(
                self.label(
                    move || {
                        let value = label();
                        if cell && selected() {
                            format!("[{value}]")
                        } else {
                            value
                        }
                    },
                    false,
                )
                .text_color(move || {
                    if !cell && selected() {
                        theme().primary_foreground
                    } else {
                        theme().foreground
                    }
                }),
            );
        match self.layout {
            SettingsLayout::Points(metrics) => style_pill_button(control, selected)
                .min_h(move || metrics.get().control)
                .px(px(SPACE_12.0)),
            SettingsLayout::Cells { height, .. } => control.h(height),
        }
    }

    fn choices<I: IntoIterator<Item = Choice>>(
        &self,
        key: &'static str,
        choices: I,
    ) -> impl IntoElement + use<I> {
        let model = self.model;
        let pills = self.row().children(choices.into_iter().map(|choice| {
            let id = match choice.label {
                Label::Interval(value) => format!("{key}.{value}"),
                Label::Count(value) => format!("{key}.{value}"),
                _ => format!("{key}.{}", choice.token),
            };
            self.tap(
                &id,
                move || model.with(|_| choice.label.text()),
                move || model.with(|m| m.as_ref().is_some_and(|setting| choice.selected(setting))),
                SettingsAction::Choose(choice.value),
            )
        }));
        if self.layout.desktop() {
            // Desktop uses a compact two-column form row (label left, pills right)
            // so the core General + Appearance settings stay scannable above the fold.
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(SPACE_8.0))
                .min_w_0()
                .child(self.heading(key, false))
                .child(pills)
        } else {
            self.column().child(self.heading(key, false)).child(pills)
        }
    }

    fn switch(
        &self,
        key: &'static str,
        checked: fn(&SettingsInfo) -> bool,
        toggle: fn(&mut Session),
    ) -> impl IntoElement + use<> {
        let model = self.model;
        let active = move || model.with(|m| m.as_ref().is_some_and(checked));
        let send = self.send.clone();
        let row = switch()
            .test_id(key)
            .accessibility_label(move || Some(SharedString::from(model.with(|_| t(key)))))
            .checked(active)
            .min_w_0()
            .items_center()
            .flex_row()
            .focus_visible(|s| s.border_1().border_color(move || theme().ring))
            .on_change(move |_: &bool| send(SettingsAction::Adjust(toggle)))
            .child(self.plain(key, false));
        match self.layout {
            SettingsLayout::Cells { height, .. } => row.h(height),
            SettingsLayout::Points(metrics) => row
                .min_h(move || metrics.get().control)
                .gap(px(SPACE_8.0))
                .track_class(Some(SharedString::from(
                    "w-8 h-4 rounded-full bg-muted checked:bg-primary",
                )))
                .thumb_class(Some(SharedString::from(
                    "w-4 h-4 rounded-full bg-card border border-border checked:translate-x-4",
                ))),
        }
    }

    fn adjust(
        &self,
        key: &'static str,
        value: fn(&SettingsInfo) -> String,
        change: fn(&mut Session),
    ) -> ButtonElement {
        let model = self.model;
        self.tap(
            key,
            move || {
                model.with(|m| {
                    format!(
                        "{}: {}",
                        t(key),
                        m.as_ref().map_or_else(missing_value, value)
                    )
                })
            },
            || false,
            SettingsAction::Adjust(change),
        )
    }

    fn unavailable(&self, name: &'static str, reason: &'static str) -> impl IntoElement + use<> {
        self.column()
            .test_id(name)
            .child(self.heading(name, false))
            .child(self.plain(reason, true))
    }
}

#[derive(Clone, Copy)]
struct Choice {
    token: &'static str,
    label: Label,
    value: SettingsChoice,
}

impl Choice {
    fn selected(&self, settings: &SettingsInfo) -> bool {
        fields::selected(self.value, settings)
    }
}

#[derive(Clone, Copy)]
enum Label {
    Key(&'static str),
    Text(&'static str),
    Count(usize),
    Interval(u64),
}

impl Label {
    fn text(self) -> String {
        match self {
            Self::Key(key) => t(key).to_owned(),
            Self::Text(text) => text.to_owned(),
            Self::Count(value) => value.to_string(),
            Self::Interval(value) => format!("{value} ms"),
        }
    }
}
