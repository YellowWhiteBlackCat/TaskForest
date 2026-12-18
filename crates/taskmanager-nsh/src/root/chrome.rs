//! GPUI host adapter for the shared NSH chrome. Window orientation and
//! point metrics live here; route, editor and confirmation nodes do not.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::AppAction;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{
    EventCenterIntent, GlobalAction, Session, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::ui::{
    ChromeMetrics,
    global::{CopyOutcome, Documents, GlobalLayout, documents},
    navigation::{NavigationLayout, active_page, icon_control, navigation},
    review::{ReviewLayout, confirmation},
    search::{SearchField, SearchLayout, search},
    status::{HeadingLayout, heading, notice, status},
};
use taskmanager_theme::tokens::{SPACE_6, SPACE_8};
use taskmanager_ui_contract::IconId;
use taskmanager_ui_contract::navigation::NavOrientation;
use taskmanager_ui_contract::presentation::vocabulary::BOTTOM_SAFETY_BAND;

use super::ShellUi;

impl ShellUi {
    pub(super) fn refresh(&self) {
        let request = self.model.with_untracked(ViewModel::refresh_request);
        self.dispatch(|session| {
            session.request_refresh(request);
            session.drain();
        });
    }

    fn chrome_metrics(&self) -> Memo<ChromeMetrics> {
        let frame = self.frame;
        computed(move || frame.get().chrome())
    }

    pub(super) fn global_documents(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let ui = self.clone();
        documents(
            Documents {
                panel: computed(move || model.with(ViewModel::global_panel)),
                run: computed(move || model.with(|vm| vm.run_task_availability)),
                repository: computed(move || model.with(|vm| vm.repository_available)),
            },
            GlobalLayout::Points(self.chrome_metrics()),
            move |action| ui.run_global(action),
            |value, answer| {
                spawn(async move {
                    let outcome = match set_clipboard_text(value).await {
                        ClipboardWrite::Written => CopyOutcome::Written,
                        ClipboardWrite::Requested => CopyOutcome::Requested,
                        ClipboardWrite::Failed => CopyOutcome::Failed,
                    };
                    let _ = answer.try_set(Some(outcome));
                });
            },
        )
    }

    pub(super) fn confirmation(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let accept = self.clone();
        let cancel = self.clone();
        let clear =
            model.with_untracked(|vm| vm.event_center.as_deref().and_then(|doc| doc.review));
        confirmation(
            ReviewLayout::Points(self.chrome_metrics()),
            computed(move || model.with(|vm| vm.overlay.clone())),
            move || {
                if let Some(review) = clear {
                    accept.dispatch(|session| {
                        session.event_center_action(EventCenterIntent::ConfirmClear(review))
                    });
                } else {
                    accept.dispatch(Session::confirm_overlay);
                }
            },
            move || cancel.dispatch(Session::dismiss_overlay),
        )
    }

    pub(super) fn workspace(&self) -> impl IntoElement + use<> {
        let frame = self.frame;
        let page = self.page;
        let model = self.model;
        let tools = self.tools;
        let orientation = self.nav_orientation;
        let layout = HeadingLayout::Points(self.chrome_metrics());
        let nav = self.clone();
        let main = self.clone();
        let more = self.clone();
        view()
            .test_id("nsh-workspace")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex_col()
            .style_when(
                move || orientation.get() == NavOrientation::Vertical,
                |s| s.flex_row(),
            )
            .child(dynamic(move || {
                let active = orientation.get();
                untracked(|| nav.navigation(active))
            }))
            .child(
                view()
                    .test_id("nsh-page")
                    .min_w_0()
                    .min_h_0()
                    .flex_1()
                    .p(move || px(frame.get().layout.page_padding))
                    .pb(move || px(frame.get().layout.page_padding + BOTTOM_SAFETY_BAND))
                    .child(self.header())
                    .child(
                        view()
                            .test_id("nsh-content")
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .my(px(SPACE_8.0))
                            .child(
                                when(move || tools.get(), move || more.tools_menu()).otherwise(
                                    move || {
                                        let main = main.clone();
                                        dynamic(move || {
                                            let active = page.get();
                                            // Bind a page once. Ticks or orientation switches do
                                            // not replace its editor or selected scroll region.
                                            untracked(|| main.page_content(active))
                                        })
                                    },
                                ),
                            ),
                    )
                    .child(status(layout, computed(move || model.with(notice)))),
            )
    }

    fn navigation(&self, orientation: NavOrientation) -> impl IntoElement + use<> {
        let metrics = self.chrome_metrics();
        let controls = computed(move || {
            let metrics = metrics.get();
            ChromeMetrics {
                labeled: orientation == NavOrientation::Vertical && metrics.labeled,
                ..metrics
            }
        });
        let icon_only = computed(move || ChromeMetrics {
            labeled: false,
            ..metrics.get()
        });
        let page = self.page;
        let tools = self.tools;
        let nav_orientation = self.nav_orientation;
        let active = computed(move || {
            if tools.get() {
                None
            } else {
                active_page(page.get())
            }
        });
        let nav = self.clone();
        let alerts = self.clone();
        let settings = self.clone();
        navigation(
            NavigationLayout::Points {
                metrics,
                orientation,
            },
            active,
            move |route| nav.select_page(AppAction::SelectPage(route)),
            [
                icon_control(
                    icon_only,
                    "chrome.toggle_orientation",
                    t("chrome.toggle_orientation"),
                    IconId::Sidebar,
                    || false,
                    move || nav_orientation.update(|o| *o = o.toggled()),
                ),
                icon_control(
                    controls,
                    "tab.alerts",
                    t("tab.alerts"),
                    IconId::Alert,
                    || false,
                    move || alerts.open_panel(Session::open_alerts),
                ),
                icon_control(
                    controls,
                    "tab.settings",
                    t("tab.settings"),
                    IconId::Settings,
                    || false,
                    move || settings.run_global(GlobalAction::Settings),
                ),
            ],
        )
    }

    fn open_panel(&self, open: fn(&mut Session)) {
        self.reset_transients();
        self.dispatch(open);
    }

    fn header(&self) -> impl IntoElement + use<> {
        let metrics = self.chrome_metrics();
        let page = self.page;
        let tools = self.tools;
        let refresh = self.clone();
        let capture = self.clone();
        let run = self.clone();
        let editor = self.clone();
        let menu = self.clone();
        view()
            .test_id("nsh-header")
            .flex_row()
            .min_w_0()
            .items_center()
            .flex_shrink_0()
            .gap(px(SPACE_8.0))
            .child(heading(HeadingLayout::Points(metrics), page, move || {
                tools.get()
            }))
            .child(view().min_w_0().flex_1().child(when(
                move || !tools.get(),
                move || editor.search_input(metrics),
            )))
            .child(
                icon_control(
                    metrics,
                    "common.refresh",
                    t("common.refresh"),
                    IconId::Refresh,
                    || false,
                    move || refresh.refresh(),
                )
                .flex_shrink_0(),
            )
            .child(
                icon_control(
                    metrics,
                    "header.window-capture",
                    t("window_capture.capture"),
                    IconId::Display,
                    || false,
                    move || {
                        capture.dispatch(|session| {
                            let _ = session.request_current_window_capture();
                        });
                    },
                )
                .flex_shrink_0(),
            )
            .child(
                icon_control(
                    metrics,
                    "common.run",
                    t("help.run_task"),
                    IconId::Terminal,
                    || false,
                    move || run.run_global(GlobalAction::RunTask),
                )
                .flex_shrink_0(),
            )
            .child(
                icon_control(
                    metrics,
                    "common.actions",
                    t("common.actions"),
                    IconId::More,
                    move || tools.get(),
                    move || {
                        let show = !tools.get_untracked();
                        menu.reset_transients();
                        tools.set(show);
                    },
                )
                .flex_shrink_0(),
            )
    }

    fn search_input(&self, metrics: Memo<ChromeMetrics>) -> impl IntoElement + use<> {
        let ui = self.clone();
        let session = self.session.clone();
        let value = self.search;
        search(
            SearchLayout::Points(metrics),
            SearchField {
                page: self.page,
                query: computed(move || value.get()),
                editing: self.editing,
                composing: self.composing,
                element: self.search_field,
            },
            move |value| ui.dispatch(|session| session.set_search(value)),
            || {},
            move || borrow_session(&session).finish_search(),
        )
    }

    fn tools_menu(&self) -> impl IntoElement + use<> {
        let mut items = view().flex_col().gap(px(SPACE_6.0));
        for (label, command) in [
            (
                "system_about.title",
                Session::open_about as fn(&mut Session),
            ),
            ("tab.containers", Session::open_containers),
            ("health.title", Session::open_health),
            ("diagnostics.action", Session::open_diagnostic),
        ] {
            let ui = self.clone();
            items = items.child(
                super::action_button()
                    .test_id(label)
                    .on_press(move || ui.open_panel(command))
                    .child(text(t(label)).text_color(move || theme().foreground)),
            );
        }
        for (label, action) in [
            ("settings.keyboard", GlobalAction::Help),
            ("about.title", GlobalAction::About),
        ] {
            let ui = self.clone();
            items = items.child(
                super::action_button()
                    .test_id(label)
                    .on_press(move || ui.run_global(action))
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
