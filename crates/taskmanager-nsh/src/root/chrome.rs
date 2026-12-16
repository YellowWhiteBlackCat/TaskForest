//! GPUI-hosted NSH chrome: the product routes, page-owned search and
//! common actions. Secondary commands live behind a single disclosure.

use nsh_base::theme;
use nsh_core::element::ImageSrc;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::AppPage;
use taskmanager_application::i18n::t;
use taskmanager_assets::product::NAME;
use taskmanager_icons::asset_bytes;
use taskmanager_theme::tokens::FONT_WEIGHT_HEADER;
use taskmanager_ui_contract::presentation::vocabulary::BOTTOM_SAFETY_BAND;
use taskmanager_ui_contract::{IconId, page_descriptor, page_descriptors};

use super::ShellUi;
use super::frame::Frame;
use super::page_text::note_text;
use taskmanager_nsh_surface::bridge::{PageKind, Session, ViewModel, borrow_session};

pub(super) const fn search_label(page: PageKind) -> Option<&'static str> {
    match page {
        PageKind::Applications => Some("search.processes"),
        PageKind::Services => Some("search.services"),
        PageKind::Startup => Some("search.startup"),
        _ => None,
    }
}

fn current_page(page: PageKind) -> Option<AppPage> {
    Some(match page {
        PageKind::Applications => AppPage::Applications,
        PageKind::Performance => AppPage::Performance,
        PageKind::System => AppPage::System,
        PageKind::Services => AppPage::Services,
        PageKind::Startup => AppPage::Startup,
        PageKind::Users => AppPage::Users,
        PageKind::AppHistory => AppPage::AppHistory,
        PageKind::Other => return None,
    })
}

fn icon_button(
    frame: Memo<Frame>,
    label_key: &'static str,
    icon: IconId,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    let label = t(label_key);
    let markup = asset_bytes(icon).and_then(|bytes| std::str::from_utf8(bytes).ok());
    let mut button = nsh_base::button()
        .test_id(label_key)
        .accessibility_label(Some(SharedString::from(label)))
        .selected(selected)
        .tooltip(
            text(label)
                .p_2()
                .bg(move || theme().card)
                .text_color(move || theme().card_foreground),
        )
        .min_h(move || px(frame.get().control))
        .min_w(move || px(frame.get().control))
        .flex_shrink_0()
        .flex_row()
        .gap_2()
        .px_2()
        .items_center()
        .style_when(move || !frame.get().labeled(), |s| s.justify_center())
        .rounded(move || theme().radius)
        .bg(move || {
            if selected() {
                theme().secondary
            } else {
                theme().card
            }
        })
        .hover(|s| s.bg(move || theme().muted))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
        .on_press(press);
    if let Some(markup) = markup {
        button = button.child(
            image(ImageSrc::svg_markup(markup))
                .size(move || px(frame.get().size.icon_size().0))
                .tint_color(move || {
                    if selected() {
                        theme().primary
                    } else {
                        theme().foreground
                    }
                }),
        );
    }
    button.child(when(
        move || frame.get().labeled() || markup.is_none(),
        move || {
            text(label)
                .flex_shrink(1.0)
                .min_w_0()
                .truncate()
                .text_color(move || theme().foreground)
        },
    ))
}

impl ShellUi {
    pub(super) fn refresh(&self) {
        let request = self.model.with_untracked(ViewModel::refresh_request);
        self.dispatch(|session| {
            session.request_refresh(request);
            session.drain();
        });
    }

    pub(super) fn workspace(&self) -> impl IntoElement + use<> {
        let frame = self.frame;
        let page = self.page;
        let model = self.model;
        let tools = self.tools;
        let main = self.clone();
        let more = self.clone();
        view()
            .test_id("nsh-workspace")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex_row()
            .child(self.navigation())
            .child(
                view()
                    .test_id("nsh-page")
                    .min_w_0()
                    .min_h_0()
                    .flex_1()
                    .p(move || px(frame.get().layout.page_padding))
                    .child(self.header())
                    .child(
                        view()
                            .test_id("nsh-content")
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .my_2()
                            .child(
                                when(move || tools.get(), move || more.tools_menu()).otherwise(
                                    move || {
                                        let main = main.clone();
                                        dynamic(move || {
                                            let active = page.get();
                                            // Bind each page once. Reading a model while building
                                            // its controls must not remount the table on a tick.
                                            untracked(|| main.page_content(active))
                                        })
                                    },
                                ),
                            ),
                    )
                    .child(when(
                        move || model.with(|vm| !note_text(vm).is_empty()),
                        move || {
                            text(move || model.with(note_text))
                                .test_id("nsh-status")
                                .selectable(true)
                                .number_of_lines(2u32)
                                .text_size(move || px(frame.get().size.header_font_size().0))
                                .text_color(move || theme().muted_foreground)
                        },
                    )),
            )
    }

    fn navigation(&self) -> impl IntoElement + use<> {
        let frame = self.frame;
        let page = self.page;
        let tools = self.tools;
        let mut rail = view().flex_col().pb(px(BOTTOM_SAFETY_BAND)).child(when(
            move || frame.get().labeled(),
            move || {
                text(NAME)
                    .px_2()
                    .py_3()
                    .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16))
                    .text_color(move || theme().foreground)
            },
        ));
        for item in page_descriptors() {
            let ui = self.clone();
            rail = rail.child(icon_button(
                frame,
                item.command.label_key(),
                item.icon,
                move || !tools.get() && current_page(page.get()) == Some(item.page),
                move || ui.select_page(item.command.action()),
            ));
        }
        rail = rail.child(
            view()
                .my_2()
                .border_b_1()
                .border_color(move || theme().border),
        );
        for (label, icon, command) in [
            (
                "tab.alerts",
                IconId::Alert,
                Session::open_alerts as fn(&mut Session),
            ),
            ("tab.settings", IconId::Settings, Session::open_settings),
        ] {
            let ui = self.clone();
            rail = rail.child(icon_button(
                frame,
                label,
                icon,
                || false,
                move || {
                    ui.reset_transients();
                    ui.dispatch(command);
                },
            ));
        }
        scroll()
            .test_id("nsh-navigation")
            .flex_shrink_0()
            .w(move || px(frame.get().rail_width()))
            .bg(move || theme().card)
            .border_r_1()
            .border_color(move || theme().border)
            .child(rail)
    }

    fn header(&self) -> impl IntoElement + use<> {
        let frame = self.frame;
        let page = self.page;
        let tools = self.tools;
        let refresh = self.clone();
        let run = self.clone();
        let input = self.clone();
        let menu = self.clone();
        view()
            .test_id("nsh-header")
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .gap_2()
            .child(
                text(move || {
                    if tools.get() {
                        return t("common.actions").to_owned();
                    }
                    current_page(page.get())
                        .map_or(NAME, |p| t(page_descriptor(p).command.label_key()))
                        .to_owned()
                })
                .min_w_0()
                .truncate()
                .flex_shrink(1.0)
                .text_size(move || px(frame.get().size.section_title_font_size().0))
                .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16))
                .text_color(move || theme().foreground),
            )
            .child(view().min_w_0().flex_1().child(when(
                move || !tools.get() && search_label(page.get()).is_some(),
                move || input.search_input(),
            )))
            .child(icon_button(
                frame,
                "common.refresh",
                IconId::Refresh,
                || false,
                move || refresh.refresh(),
            ))
            .child(icon_button(
                frame,
                "common.run",
                IconId::Terminal,
                || false,
                move || {
                    run.reset_transients();
                    run.dispatch(Session::open_run_task);
                },
            ))
            .child(icon_button(
                frame,
                "common.actions",
                IconId::More,
                move || tools.get(),
                move || {
                    let show = !tools.get_untracked();
                    menu.reset_transients();
                    tools.set(show);
                },
            ))
    }

    fn search_input(&self) -> impl IntoElement + use<> {
        let ui = self.clone();
        let page = self.page;
        let frame = self.frame;
        let editing = self.editing;
        let composing = self.composing;
        let session = self.session.clone();
        let prompt = move || search_label(page.get()).map_or("", t);
        let field = self.search_field;
        cleanup(move || {
            editing.set(false);
            composing.set(false);
        });
        nsh_base::input()
            .test_id("nsh-search")
            .element_ref(&self.search_field)
            .value(self.search)
            .min_w_0()
            .h(move || px(frame.get().control))
            .px_3()
            .border_1()
            .border_color(move || {
                if editing.get() {
                    theme().ring
                } else {
                    theme().border
                }
            })
            .bg(move || theme().card)
            .rounded(move || theme().radius)
            .text_color(move || theme().foreground)
            .label(move || SharedString::from(prompt()))
            .placeholder(move || prompt().to_owned())
            .on_focus(move || editing.set(true))
            .on_blur(move || {
                editing.set(false);
                composing.set(false);
                borrow_session(&session).finish_search();
            })
            .on_submit(move |_: &str| field.blur())
            .on_composition_change(move |ime: &Composition| composing.set(ime.composing))
            .on_change(move |value: &str| ui.dispatch(|session| session.set_search(value)))
    }

    fn tools_menu(&self) -> impl IntoElement + use<> {
        let frame = self.frame;
        let mut items = view().flex_col().gap_1();
        for (label, command) in [
            (
                "system_about.title",
                Session::open_about as fn(&mut Session),
            ),
            ("tab.containers", Session::open_containers),
            ("health.title", Session::open_health),
            ("diagnostics.action", Session::open_diagnostic),
            ("settings.keyboard", Session::open_help),
            ("about.title", Session::open_about_app),
        ] {
            let ui = self.clone();
            items = items.child(
                nsh_base::button()
                    .test_id(label)
                    .px_3()
                    .min_h(move || px(frame.get().control))
                    .bg(move || theme().card)
                    .rounded(move || theme().radius)
                    .hover(|s| s.bg(move || theme().muted))
                    .focus_visible(|s| s.border_1().border_color(move || theme().ring))
                    .justify_center()
                    .on_press(move || {
                        ui.reset_transients();
                        ui.dispatch(command);
                    })
                    .child(text(t(label)).text_color(move || theme().foreground)),
            );
        }
        scroll()
            .test_id("nsh-tools")
            .flex_1()
            .min_h_0()
            .child(items)
    }
}
