//! GPUI host adapter for the shared NSH chrome. Window orientation and
//! point metrics live here; route, editor and confirmation nodes do not.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::AppAction;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{
    EventCenterIntent, GlobalAction, PageKind, Session, SystemPlan, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::ui::{
    ChromeMetrics,
    app_history::{HistoryLayout, app_history_band},
    global::{CopyOutcome, Documents, GlobalLayout, documents},
    navigation::{NavigationLayout, active_page, icon_control, navigation_with_entries},
    primitives::style_action_button,
    review::{ReviewLayout, confirmation},
    search::{SearchField, SearchLayout, search},
    status::{HeadingLayout, band_notice, heading, page_status, status},
    system::system_navigation_band,
};
use taskmanager_theme::tokens::{SPACE_2, SPACE_4, SPACE_6, SPACE_8};
use taskmanager_ui_contract::IconId;
use taskmanager_ui_contract::navigation::{NavOrientation, SurfaceEntry};
use taskmanager_ui_contract::presentation::vocabulary::{BOTTOM_SAFETY_BAND, LayoutProfile};

use super::ShellUi;

/// The measured horizontal contract for the desktop header.
///
/// The title and the four toolbar controls are fixed header obligations. The
/// Performance summary gets only what remains after those obligations and the
/// outer gaps have been paid. Its facts are an optional lower group: they are
/// admitted as one measured group or not mounted at all.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct HeaderBandBudget {
    header_width: f32,
    title_width: f32,
    fixed_controls_width: f32,
    summary_actions_width: f32,
    summary_facts_width: f32,
}

impl HeaderBandBudget {
    const OUTER_GAPS: f32 = SPACE_6.0 * 2.0;
    const SUMMARY_GAPS: f32 = SPACE_8.0 * 2.0;
    const SUMMARY_SPACER_MIN: f32 = SPACE_4.0;

    fn from_measurements(
        header_width: f32,
        title_width: f32,
        fixed_controls_width: f32,
        summary_actions_width: f32,
        summary_facts_width: f32,
    ) -> Self {
        Self {
            header_width: header_width.max(0.0),
            title_width: title_width.max(0.0),
            fixed_controls_width: fixed_controls_width.max(0.0),
            summary_actions_width: summary_actions_width.max(0.0),
            summary_facts_width: summary_facts_width.max(0.0),
        }
    }

    fn summary_slot_width(self) -> f32 {
        (self.header_width - self.title_width - self.fixed_controls_width - Self::OUTER_GAPS)
            .max(0.0)
    }

    /// Admit the complete facts group only after all of the fixed header and
    /// summary-action geometry has been measured. A zero fact width is the
    /// first layout pass, when the candidate group must mount once so the real
    /// chip footprint can be measured.
    pub(super) fn admits_summary_facts(self) -> bool {
        self.summary_facts_width <= 0.0
            || self.summary_slot_width()
                >= self.summary_actions_width
                    + self.summary_facts_width
                    + Self::SUMMARY_GAPS
                    + Self::SUMMARY_SPACER_MIN
    }
}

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

    pub(super) fn navigation_only(&self) -> View {
        let orientation = self.nav_orientation;
        let nav = self.clone();
        view()
            .test_id("nsh-navigation")
            .flex_shrink_0()
            .child(dynamic(move || {
                let active = orientation.get();
                untracked(|| nav.navigation(active))
            }))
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
                    .px(move || px(frame.get().layout.page_padding))
                    .pt(px(2.0))
                    .pb(move || px(frame.get().layout.page_padding.min(8.0) + BOTTOM_SAFETY_BAND))
                    .child(self.header())
                    .child(
                        view()
                            .test_id("nsh-content")
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .mt(px(4.0))
                            .mb(px(2.0))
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
                    .child(status(
                        layout,
                        computed(move || model.with(band_notice)),
                        computed(move || model.with(page_status)),
                    )),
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
        let model = self.model;
        let tools = self.tools;
        let nav_orientation = self.nav_orientation;
        let active = computed(move || {
            if tools.get() {
                None
            } else {
                active_page(page.get())
            }
        });
        let active_entry = computed(move || {
            if tools.get() {
                return None;
            }
            model.with(|vm| {
                if vm.containers.is_some() {
                    Some(SurfaceEntry::Containers)
                } else if vm.health.is_some() {
                    Some(SurfaceEntry::Health)
                } else {
                    None
                }
            })
        });
        let nav = self.clone();
        let alerts = self.clone();
        let settings = self.clone();
        let entry = self.clone();
        navigation_with_entries(
            NavigationLayout::Points {
                metrics,
                orientation,
            },
            active,
            move |route| nav.select_page(AppAction::SelectPage(route)),
            active_entry,
            move |surface| match surface {
                SurfaceEntry::Containers => entry.open_panel(Session::open_containers),
                SurfaceEntry::Health => entry.open_panel(Session::open_health),
            },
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
        let icon_only = computed(move || {
            let base = metrics.get();
            ChromeMetrics {
                labeled: false,
                control: px((28.0 * base.scale).round()),
                icon: px((15.0 * base.scale).round()),
                ..base
            }
        });
        let header_width = signal(0.0_f32);
        let title_width = signal(0.0_f32);
        let fixed_controls_width = signal(0.0_f32);
        let summary_actions_width = signal(0.0_f32);
        let summary_facts_width = signal(0.0_f32);
        let header_budget = computed(move || {
            HeaderBandBudget::from_measurements(
                header_width.get(),
                title_width.get(),
                fixed_controls_width.get(),
                summary_actions_width.get(),
                summary_facts_width.get(),
            )
        });
        let page = self.page;
        let tools = self.tools;
        let refresh = self.clone();
        let capture = self.clone();
        let run = self.clone();
        let editor = self.clone();
        let summary = self.clone();
        let menu = self.clone();
        // A page that owns its own navigation band mounts it here, on the
        // title's line. The band is a function of the current page, so a
        // route change replaces it and never stacks a second row.
        let band_page = page;
        let band_model = self.model;
        let band_controls = self.clone();
        let band_dispatch = band_controls.clone();
        view()
            .test_id("nsh-header")
            .on_layout(move |bounds: &Bounds<Points>| header_width.set(bounds.size.width.0))
            .flex_row()
            .min_w_0()
            .items_center()
            .flex_shrink_0()
            .gap(px(SPACE_6.0))
            .child(
                view()
                    .test_id("nsh-header-title-slot")
                    .on_layout(move |bounds: &Bounds<Points>| title_width.set(bounds.size.width.0))
                    .min_w_0()
                    .flex_shrink(1.0)
                    .child(heading(HeadingLayout::Points(metrics), page, move || {
                        tools.get()
                    })),
            )
            .child(
                view()
                    .test_id("nsh-header-summary-slot")
                    .min_w_0()
                    .flex_1()
                    .child(when(move || !tools.get(), {
                        let summary = summary.clone();
                        let editor = editor.clone();
                        let band_dispatch = band_dispatch.clone();
                        let band_frame = self.frame;
                        move || {
                            // A page that owns its own navigation band puts it on
                            // the title's line: the page, its facts and its
                            // controls all share ONE line, so the content starts
                            // one row higher on every window size.
                            when(move || band_page.get() == PageKind::System, {
                                let band_dispatch = band_dispatch.clone();
                                let band_model = band_model;
                                move || {
                                    let band_dispatch = band_dispatch.clone();
                                    system_navigation_band(
                                        computed(move || band_model.with(SystemPlan::build)),
                                        move |intent| {
                                            band_dispatch
                                                .dispatch(|session| session.system_intent(intent));
                                        },
                                    )
                                    .into_element()
                                }
                            })
                            .otherwise({
                                let band_dispatch = band_dispatch.clone();
                                let band_frame = band_frame;
                                let summary = summary.clone();
                                let editor = editor.clone();
                                move || {
                                    when(move || band_page.get() == PageKind::AppHistory, {
                                        let band_dispatch = band_dispatch.clone();
                                        let band_model = band_model;
                                        let band_frame = band_frame;
                                        move || {
                                            let band_dispatch = band_dispatch.clone();
                                            app_history_band(
                                                computed(move || {
                                                    band_model.with(|vm| vm.history.clone())
                                                }),
                                                HistoryLayout {
                                                    compact: computed(move || {
                                                        band_frame.get().layout.profile
                                                            == LayoutProfile::UltraCompact
                                                    }),
                                                    cell_height: None,
                                                    band_on_title_line: true,
                                                },
                                                move |action| {
                                                    band_dispatch.dispatch(|session| {
                                                        session.history_action(action);
                                                    });
                                                },
                                            )
                                            .into_element()
                                        }
                                    })
                                    .otherwise({
                                        let summary = summary.clone();
                                        let editor = editor.clone();
                                        move || {
                                            // Performance has no search field, so its summary band
                                            // shares this row with the title: one line carries the
                                            // page, its facts and its controls.
                                            when(move || page.get() == PageKind::Performance, {
                                                let summary = summary.clone();
                                                move || {
                                                    summary.performance_summary(
                                                        header_budget,
                                                        summary_facts_width,
                                                        summary_actions_width,
                                                    )
                                                }
                                            })
                                            .otherwise({
                                                let editor = editor.clone();
                                                move || editor.search_input(metrics)
                                            })
                                        }
                                    })
                                }
                            })
                        }
                    })),
            )
            .child(
                view()
                    .test_id("nsh-header-fixed-controls")
                    .on_layout(move |bounds: &Bounds<Points>| {
                        fixed_controls_width.set(bounds.size.width.0)
                    })
                    .flex_row()
                    .items_center()
                    .flex_shrink_0()
                    .gap(px(SPACE_6.0))
                    .child(
                        icon_control(
                            icon_only,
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
                            icon_only,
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
                            icon_only,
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
                            icon_only,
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
                    ),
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

    fn tools_button() -> nsh_base::ButtonElement {
        style_action_button(nsh_base::button())
            .h(px(28.0))
            .py(px(SPACE_2.0))
    }

    fn tools_menu(&self) -> impl IntoElement + use<> {
        let mut items = view().flex_col().gap(px(SPACE_2.0));
        for (label, command) in [
            (
                "system_about.title",
                Session::open_about as fn(&mut Session),
            ),
            ("tab.containers", Session::open_containers),
            ("health.title", Session::open_health),
            ("diagnostics.action", Session::open_diagnostic),
            ("workbench.title", Session::open_workbench),
            ("file_occupation.title", Session::open_file_occupation),
            ("port_browser.title", Session::open_port_browser),
        ] {
            let ui = self.clone();
            items = items.child(
                Self::tools_button()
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
                Self::tools_button()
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
