//! The actual Help and About element trees, mounted by both NSH products.
//! Point and cell hosts spend different presentation budgets, not a
//! different navigation catalog, document or action model.

mod about;
mod bindings;
mod keys;

use std::rc::Rc;

use nsh_base::{ButtonElement, button, theme};
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_shell::page_help;
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, SPACE_4, SPACE_6, SPACE_8, SPACE_12};

pub use bindings::binding_declaration;
pub(crate) use keys::settings_hint;
pub use keys::{Shortcut, shortcuts};

use super::ChromeMetrics;
use crate::bridge::{GlobalAction, GlobalPanel, RunTaskAvailability};
use crate::snapshot::cells::wrap;
use crate::ui::primitives::{paint_card_separation, paint_card_sheen};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobalHost {
    Desktop,
    Terminal,
}

#[derive(Clone, Copy)]
pub enum GlobalLayout {
    Points(Memo<ChromeMetrics>),
    Cells { columns: Memo<u16>, height: Points },
}

impl GlobalLayout {
    const fn host(self) -> GlobalHost {
        match self {
            Self::Points(_) => GlobalHost::Desktop,
            Self::Cells { .. } => GlobalHost::Terminal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyOutcome {
    Written,
    Requested,
    Failed,
}

impl CopyOutcome {
    const fn key(self) -> &'static str {
        match self {
            Self::Written => "hint.copied",
            Self::Requested => "about.copy_requested",
            Self::Failed => "about.copy_failed",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Documents {
    pub panel: Memo<Option<GlobalPanel>>,
    pub run: Memo<RunTaskAvailability>,
    pub repository: Memo<bool>,
}

pub fn documents(
    model: Documents,
    layout: GlobalLayout,
    on_action: impl Fn(GlobalAction) + 'static,
    copy_details: impl Fn(String, Signal<Option<CopyOutcome>>) + 'static,
) -> impl IntoElement {
    let ui = Document {
        layout,
        model,
        send: Rc::new(on_action),
    };
    let copy_details = Rc::new(copy_details);
    dynamic(move || match model.panel.get() {
        Some(GlobalPanel::Help) => ui.panel("settings.keyboard", ui.help()).into_element(),
        Some(GlobalPanel::About) => {
            let copy = copy_details.clone();
            ui.panel(
                "about.title",
                ui.about(move |value, answer| copy(value, answer)),
            )
            .into_element()
        }
        None => view().into_element(),
    })
}

#[derive(Clone)]
struct Document {
    layout: GlobalLayout,
    model: Documents,
    send: Rc<dyn Fn(GlobalAction)>,
}

impl Document {
    fn panel<Body: IntoElement>(
        &self,
        title: &'static str,
        body: Body,
    ) -> impl IntoElement + use<Body> {
        let layout = self.layout;
        let title = text(t(title))
            .test_id("nsh-document-title")
            .min_w_0()
            .flex_1()
            .truncate()
            .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16))
            .text_color(move || theme().foreground);
        let title = match layout {
            GlobalLayout::Points(metrics) => title.text_size(move || metrics.get().section_font),
            GlobalLayout::Cells { height, .. } => title.h(height),
        };
        let heading = view()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .child(title)
            .child(
                self.action("nsh-panel-close", "common.close", GlobalAction::Close)
                    .flex_shrink_0(),
            );
        let pane = scroll()
            .test_id("nsh-inspector")
            .min_h_0()
            .flex_1()
            .child(body);
        let panel = view().test_id("nsh-panel").flex_1().min_h_0().min_w_0();
        match layout {
            GlobalLayout::Points(metrics) => panel
                .p(move || metrics.get().padding)
                .gap(px(SPACE_8.0))
                .child(heading)
                .child(
                    pane.p(move || metrics.get().padding)
                        .rounded_lg()
                        .style_with(paint_card_sheen)
                        .style_with(paint_card_separation),
                ),
            GlobalLayout::Cells { .. } => panel.child(heading).child(pane),
        }
    }

    fn help(&self) -> impl IntoElement + use<> {
        let layout = self.layout;
        let mut pages = self.column();
        for page in page_help() {
            let send = self.send.clone();
            pages = pages.child(
                self.button(
                    &format!("nsh-help-{}", page.command.label_key()),
                    format!("{}  {}", page.shortcut, page.label),
                    move || send(GlobalAction::Page(page.page)),
                )
                .w_full(),
            );
        }
        let host = layout.host();
        let mut commands = self.column();
        for row in keys::key_rows(host) {
            commands = commands.child(self.legend(row.keys, row.label, row.description));
        }
        if host == GlobalHost::Terminal {
            for row in keys::TERMINAL_HELP_ROWS {
                commands = commands.child(self.legend(row.keys, row.label, row.description));
            }
        }
        for (keys, label, description) in keys::contextual_rows(host) {
            commands = commands.child(self.legend(keys, label, description));
        }
        let run = self.model.run;
        let snapshots = self.clone();
        self.column()
            .test_id("nsh-help")
            .child(
                self.controls()
                    .child(self.action("nsh-help-about", "about.title", GlobalAction::About))
                    .child(self.action(
                        "nsh-help-settings",
                        "tab.settings",
                        GlobalAction::Settings,
                    )),
            )
            .child(self.section("settings.keys_pages", pages))
            .child(self.section("help.commands", commands))
            .child(dynamic(move || {
                if let Some(reason) = match host {
                    GlobalHost::Desktop => run.get().reason_key(),
                    GlobalHost::Terminal => Some("help.run_task_terminal"),
                } {
                    snapshots
                        .label(t(reason).to_owned(), true)
                        .test_id("nsh-help-run-unavailable")
                        .into_element()
                } else {
                    snapshots
                        .action("nsh-help-run", "help.run_task", GlobalAction::RunTask)
                        .into_element()
                }
            }))
    }

    fn legend(
        &self,
        keys: &'static str,
        label: &'static str,
        description: Option<&'static str>,
    ) -> View {
        let summary = self.label(format!("{keys}  {}", t(label)), false);
        let row = self
            .column()
            .child(summary)
            .child(description.map(|desc| self.label(t(desc).to_owned(), true)));
        match self.layout {
            GlobalLayout::Points(_) => row
                .px(px(SPACE_8.0))
                .py(px(SPACE_4.0))
                .rounded(move || theme().radius)
                .bg(move || theme().background),
            GlobalLayout::Cells { .. } => row,
        }
    }

    fn section(&self, key: &'static str, body: impl IntoElement) -> View {
        self.column()
            .child(
                self.label(t(key).to_owned(), false)
                    .test_id(key)
                    .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16)),
            )
            .child(body)
    }

    fn column(&self) -> View {
        let column = view().min_w_0().flex_col().flex_shrink_0();
        match self.layout {
            GlobalLayout::Points(_) => column.gap(px(SPACE_6.0)),
            GlobalLayout::Cells { .. } => column,
        }
    }

    fn controls(&self) -> View {
        let controls = view().min_w_0().flex_row().flex_wrap().flex_shrink_0();
        match self.layout {
            GlobalLayout::Points(_) => controls.gap(px(SPACE_8.0)),
            GlobalLayout::Cells { columns, .. } => {
                controls.gap(move || window().width / f32::from(columns.get().max(1)))
            }
        }
    }

    fn action(&self, id: &'static str, label: &'static str, action: GlobalAction) -> ButtonElement {
        let send = self.send.clone();
        self.button(id, t(label).to_owned(), move || send(action))
    }

    fn button(&self, id: &str, label: String, press: impl Fn() + 'static) -> ButtonElement {
        let access = SharedString::from(label.clone());
        let label = match self.layout {
            GlobalLayout::Points(_) => label,
            GlobalLayout::Cells { .. } => format!("[{label}]"),
        };
        let control = button()
            .test_id(id)
            .min_w_0()
            .accessibility_label(Some(access))
            .on_press(press)
            .focus_visible(|s| s.border_1().border_color(move || theme().ring))
            .child(
                text(label)
                    .truncate()
                    .text_color(move || theme().foreground),
            );
        match self.layout {
            GlobalLayout::Points(metrics) => control
                .min_h(move || metrics.get().control)
                .px(px(SPACE_12.0))
                .rounded(move || theme().radius)
                .bg(move || theme().secondary)
                .hover(|s| s.bg(move || theme().muted)),
            GlobalLayout::Cells { height, .. } => control.h(height),
        }
    }

    fn label(&self, value: String, quiet: bool) -> Text {
        let brush = move || {
            if quiet {
                theme().muted_foreground
            } else {
                theme().foreground
            }
        };
        let label = match self.layout {
            GlobalLayout::Points(_) => text(value),
            GlobalLayout::Cells { columns, height } => {
                let lines = computed(move || {
                    let width = usize::from(columns.get().saturating_sub(1).max(1));
                    wrap(&value, width).collect::<Vec<_>>()
                });
                text(move || lines.with(|lines| lines.join("\n")))
                    .h(move || px(height.0 * lines.with(|lines| lines.len() as f32)))
            }
        };
        label.min_w_0().text_color(brush)
    }
}
