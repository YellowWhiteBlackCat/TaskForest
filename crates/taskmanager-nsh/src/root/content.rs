//! The bounded body slot. Each route installs only its own controls;
//! selection details, list contents and the system report have explicit
//! scroll owners. The table and performance host own their own viewports.

use nsh_base::{ButtonElement, theme};
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::ShellUi;
use super::bars::{
    action_bar, hardware_actions_bar, inventory_cells, inventory_header, inventory_toolbar,
    proc_action_rows, proc_status_filter_rows, service_cells, service_filter_rows, services_header,
    services_toolbar, startup_boot_timeline_bar, startup_filter_rows, startup_source_notice_bar,
    users_source_notice,
};
use super::charts::{dashboard_plot, performance_charts, replay_plot};
use super::chrome::HeaderBandBudget;
use super::page_text::{SummaryFact, page_body, page_list, summary_facts};
use super::table::{Pager, applications_table, page_controls};
use taskmanager_nsh_surface::bridge::SystemPlan;
use taskmanager_nsh_surface::bridge::{ListRow, PageKind};
use taskmanager_nsh_surface::ui::app_history::{HistoryLayout, app_history};
use taskmanager_nsh_surface::ui::performance::replay::{replay_entry, replay_panel};
use taskmanager_nsh_surface::ui::performance::smart::smart_entry;
use taskmanager_nsh_surface::ui::primitives::{
    chrome_metrics_context, fact_chip, font_weight, read_metrics, surface_card,
};
use taskmanager_nsh_surface::ui::system::system_page;
use taskmanager_theme::tokens::{FONT_WEIGHT_MEDIUM, SPACE_8};
use taskmanager_ui_contract::presentation::card_width::{CardRowWidthSpec, card_row_columns};
use taskmanager_ui_contract::presentation::vocabulary::{LayoutProfile, VerticalSpace};

impl ShellUi {
    pub(super) fn page_content(&self, page: PageKind) -> AnyElement {
        match page {
            PageKind::Applications => self.applications().into_element(),
            PageKind::Performance => self.performance().into_element(),
            PageKind::System => self.system().into_element(),
            PageKind::Services | PageKind::Startup | PageKind::Users | PageKind::Other => {
                self.inventory(page).into_element()
            }
            PageKind::AppHistory => self.application_history().into_element(),
        }
    }

    fn application_history(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let frame = self.frame;
        let state = self.clone();
        let diff_state = self.clone();
        let leaderboard_state = self.clone();
        app_history(
            computed(move || model.with(|vm| vm.history.clone())),
            computed(move || model.with(|vm| vm.snapshot_diff.clone())),
            computed(move || model.with(|vm| vm.leaderboard_evolution.clone())),
            HistoryLayout {
                compact: computed(move || {
                    frame.get().layout.profile == LayoutProfile::UltraCompact
                }),
                cell_height: None,
                // The desktop title line carries the band, so the history
                // itself starts one row higher.
                band_on_title_line: true,
            },
            move |action| state.dispatch(|session| session.history_action(action)),
            move |action| {
                diff_state.dispatch(|session| {
                    let _ = session.snapshot_diff_action(action);
                });
            },
            move |action| {
                leaderboard_state.dispatch(|session| {
                    let _ = session.leaderboard_action(action);
                });
            },
        )
    }

    fn disclosure(&self, label: &'static str, press: impl Fn() + 'static) -> ButtonElement {
        let metrics = chrome_metrics_context();
        let expanded = self.expanded;
        nsh_base::button()
            .test_id(label)
            .expanded(move || Some(expanded.get()))
            .min_w_0()
            .flex_row()
            .items_center()
            .justify_center()
            .px_2()
            .py(px(2.0))
            .rounded_full()
            .bg(move || {
                if expanded.get() {
                    theme().primary.opacity(0.14)
                } else {
                    AdaptiveColor::TRANSPARENT
                }
            })
            .hover(|s| s.bg(move || theme().muted.opacity(0.7)))
            .focus_visible(|s| s.border_1().border_color(move || theme().ring))
            .on_press(press)
            .child(
                text(t(label))
                    .text_size(move || read_metrics(metrics).caption_font)
                    .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                    .text_color(move || {
                        if expanded.get() {
                            theme().primary
                        } else {
                            theme().muted_foreground
                        }
                    }),
            )
    }

    pub(super) fn show_process_menu(&self) {
        if let Some(menu) = self.model.with_untracked(|vm| vm.process_menu.clone()) {
            self.process_menu_lease.set(Some(menu));
            self.expanded.set(true);
        }
    }

    pub(super) fn toggle_process_menu(&self) {
        if self.expanded.get_untracked() {
            self.expanded.set(false);
            self.process_menu_lease.set(None);
        } else {
            self.show_process_menu();
        }
    }

    fn applications(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let frame = self.frame;
        let expanded = self.expanded;
        let actions = self.clone();
        let details = self.clone();
        view()
            .test_id("nsh-applications")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .gap(px(5.0))
            .child(
                // ONE band: the page's own summary, its status filters and
                // its action toggle share a line. A page that spends a row
                // on filters loses a row of table.
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(
                        text(move || model.with(page_body).replace('\n', " · "))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        scroll()
                            .horizontal()
                            .flex_shrink_0()
                            .min_w_0()
                            .child(self.bind(proc_status_filter_rows)),
                    )
                    .child(page_controls(self.clone(), Pager::Processes))
                    .child(when(
                        move || model.with(|vm| vm.process_menu.is_some()),
                        move || {
                            let toggle = actions.clone();
                            actions.disclosure("proc.actions", move || toggle.toggle_process_menu())
                        },
                    )),
            )
            .child(
                view()
                    .test_id("nsh-table-slot")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .child(applications_table(self.clone())),
            )
            .child(when(
                move || model.with(|vm| vm.selected_pid.is_some()),
                move || {
                    let more = details.clone();
                    view()
                        .gap_2()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    text(move || {
                                        model.with(|vm| {
                                            vm.selected_summary
                                                .as_deref()
                                                .map_or_else(String::new, |s| {
                                                    format!("{}: {s}", t("hint.selected"))
                                                })
                                        })
                                    })
                                    .min_w_0()
                                    .flex_1()
                                    .truncate()
                                    .text_color(move || theme().muted_foreground),
                                )
                                .child(details.bind(action_bar)),
                        )
                        .child(when(
                            move || expanded.get(),
                            move || {
                                // The table keeps its remaining flex slot; the
                                // shared action groups wrap and scroll vertically.
                                scroll()
                                    .test_id("nsh-process-details")
                                    .max_h(move || {
                                        let frame = frame.get();
                                        let rows = match frame.layout.vertical_space {
                                            VerticalSpace::Constrained => 2.0,
                                            VerticalSpace::Standard => 4.0,
                                            VerticalSpace::Generous => 6.0,
                                        };
                                        px(frame.control * rows)
                                    })
                                    .child(proc_action_rows(more.clone()))
                                    .child(
                                        text(move || {
                                            model.with(|vm| {
                                                vm.selected_detail.clone().unwrap_or_default()
                                            })
                                        })
                                        .selectable(true)
                                        .text_color(move || theme().foreground),
                                    )
                            },
                        ))
                },
            ))
            .child(when(
                move || model.with(|vm| vm.proc_action_feedback.is_some()),
                move || {
                    text(move || {
                        model.with(|vm| vm.proc_action_feedback.clone().unwrap_or_default())
                    })
                    .test_id("nsh-process-action-feedback")
                    .truncate()
                    .text_color(move || theme().muted_foreground)
                },
            ))
    }

    fn performance(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let replay = computed(move || model.with(|vm| vm.performance_replay.clone()));
        let choose = self.clone();
        let bookmark = self.clone();
        let composition = use_context::<crate::root::CompositionState>();
        let live = self.clone();
        view()
            .test_id("nsh-performance")
            .min_w_0()
            .min_h_0()
            .flex_1()
            .child(
                when(
                    move || replay.with(|view| view.is_replay()),
                    move || {
                        let choose = choose.clone();
                        let bookmark = bookmark.clone();
                        replay_panel(
                            replay,
                            move |series, playback| replay_plot(series, playback).into_element(),
                            move |action| {
                                choose.dispatch(|session| session.performance_replay_action(action))
                            },
                            move |action| {
                                bookmark.dispatch(|session| {
                                    let _ = session.performance_bookmark_action(action);
                                })
                            },
                            move |editing| {
                                if let Some(state) = composition {
                                    state.0.set(editing);
                                }
                            },
                        )
                    },
                )
                .otherwise(move || live.performance_live()),
            )
    }

    /// The Performance summary band: the page's facts as chips, the replay
    /// and SMART entries, and the device-inventory disclosure.
    ///
    /// The header row already carries the page title and the toolbar icons,
    /// and Performance has no search field, so this band shares that one row
    /// instead of claiming a second line above the charts.
    pub(super) fn performance_summary(
        &self,
        budget: Memo<HeaderBandBudget>,
        facts_width: Signal<f32>,
        actions_width: Signal<f32>,
    ) -> impl IntoElement + use<> {
        let model = self.model;
        let expanded = self.expanded;
        let choose = self.clone();
        let inspect = self.clone();
        let devices = self.clone();
        let replay = computed(move || model.with(|vm| vm.performance_replay.clone()));
        view()
            .test_id("nsh-performance-summary")
            .flex_row()
            .items_center()
            .gap_2()
            .min_w_0()
            .w_full()
            .child(when(
                // The measured budget admits the facts as one lower group. The
                // candidate mounts once on the first pass so its real intrinsic
                // width (including Large UI and long copy) can be charged.
                move || budget.get().admits_summary_facts(),
                move || {
                    view()
                        .test_id("nsh-performance-summary-facts")
                        .on_layout(move |bounds: &Bounds<Points>| {
                            facts_width.set(bounds.size.width.0)
                        })
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .flex_shrink_0()
                        .child(each(
                            move || model.with(summary_facts),
                            |fact: &SummaryFact| fact.label.clone(),
                            move |fact: ReadSignal<SummaryFact>, _: ReadSignal<usize>| {
                                fact_chip(
                                    move || fact.with(|fact| fact.label.clone()),
                                    move || fact.with(|fact| fact.value.clone()),
                                )
                            },
                        ))
                },
            ))
            .child(view().flex_1().min_w(px(4.0)))
            .child(
                view()
                    .test_id("nsh-performance-summary-actions")
                    .on_layout(move |bounds: &Bounds<Points>| {
                        actions_width.set(bounds.size.width.0)
                    })
                    .flex_row()
                    .items_center()
                    .gap(px(SPACE_8.0))
                    .flex_shrink_0()
                    .child(replay_entry(replay, move |action| {
                        choose.dispatch(|session| session.performance_replay_action(action))
                    }))
                    .child(smart_entry(
                        computed(move || model.with(|vm| vm.smart_entry.clone())),
                        move |action| inspect.dispatch(|session| session.smart_action(action)),
                    ))
                    .child(devices.disclosure("sidebar.devices", move || {
                        expanded.set(!expanded.get_untracked())
                    })),
            )
    }

    fn performance_live(&self) -> impl IntoElement + use<> {
        let expanded = self.expanded;
        let model = self.model;
        let charts = self.clone();
        let devices = self.clone();
        view().min_w_0().min_h_0().flex_1().gap_1().child(
            when(
                move || expanded.get(),
                move || {
                    let actions = devices.clone();
                    view()
                        .test_id("nsh-device-inventory")
                        .flex_1()
                        .min_h_0()
                        .child(when(
                            move || model.with(|vm| vm.list_cursor < vm.disk_rows.len()),
                            move || actions.bind(action_bar),
                        ))
                        .child(
                            scroll()
                                .flex_1()
                                .min_h_0()
                                .child(
                                    text(move || model.with(page_body))
                                        .text_color(move || theme().foreground),
                                )
                                .child(devices.list_rows(PageKind::Performance)),
                        )
                },
            )
            .otherwise(move || charts.bind(performance_charts)),
        )
    }

    fn system(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let frame = self.frame;
        let controls = self.clone();
        let columns = computed(move || {
            card_row_columns(
                frame.get().layout.content_width,
                CardRowWidthSpec::plain_grid(240.0, 640.0, 8.0, 2),
            ) as u16
        });
        system_page(
            computed(move || model.with(SystemPlan::build)),
            columns,
            self.bind(hardware_actions_bar),
            move |metric| dashboard_plot(model, metric).into_element(),
            move |intent| controls.dispatch(|session| session.system_intent(intent)),
        )
    }

    fn inventory(&self, page: PageKind) -> impl IntoElement + use<> {
        let model = self.model;
        let summary = text(move || model.with(page_body))
            .number_of_lines(2u32)
            .min_w_0()
            .text_color(move || theme().muted_foreground);
        // Keep the upper runway compact at short heights. Source notices
        // and the full boot timeline remain in reach within the viewport.
        let mut first_row = view()
            .flex_row()
            .flex_wrap()
            .min_w_0()
            .items_center()
            .gap_2()
            .child(summary);
        if page == PageKind::Services {
            first_row = first_row
                .test_id("nsh-services-summary-controls")
                .child(self.bind(service_filter_rows))
                .child(services_toolbar(self.clone()));
        } else if page == PageKind::Startup {
            first_row = first_row
                .child(self.bind(startup_filter_rows))
                .child(inventory_toolbar(self.clone(), page));
        } else if page == PageKind::Users {
            first_row = first_row.child(inventory_toolbar(self.clone(), page));
        }
        // The pager is part of the SAME band as the page's filters and
        // actions: a second row of controls costs a row of list.
        let pager = self.clone();
        first_row = first_row.child(when(
            move || model.with(|vm| vm.list_page.has_previous() || vm.list_page.has_next()),
            move || page_controls(pager.clone(), Pager::Inventory),
        ));
        let top = view().gap_2().child(first_row);
        let mut header = None;
        if page == PageKind::Services {
            let columns = self.clone();
            header = Some(
                when(
                    move || model.with(|vm| !vm.services.is_empty()),
                    move || services_header(columns.clone()),
                )
                .into_element(),
            );
        } else if matches!(page, PageKind::Startup | PageKind::Users) {
            let columns = self.clone();
            header = Some(
                when(
                    move || model.with(|vm| vm.inventory_empty.is_none()),
                    move || inventory_header(columns.clone(), page),
                )
                .into_element(),
            );
        }
        let mut list = scroll().test_id("nsh-list").flex_1().min_h_0().min_w_0();
        if page == PageKind::Startup {
            list = list.child(self.bind(startup_source_notice_bar));
        } else if page == PageKind::Users {
            list = list.child(users_source_notice(self.clone()));
        }
        list = list.child(self.list_rows(page));
        if page == PageKind::Startup {
            list = list.child(self.bind(startup_boot_timeline_bar));
        }
        let mut card = surface_card().flex_1().min_h_0().overflow_hidden();
        if let Some(hdr) = header {
            card = card.child(hdr);
        }
        card = card.child(list);
        view()
            .test_id("nsh-inventory")
            .min_h_0()
            .min_w_0()
            .flex_1()
            .gap_2()
            .child(top)
            .child(card)
    }

    fn list_rows(&self, page: PageKind) -> impl IntoElement + use<> {
        let model = self.model;
        let frame = self.frame;
        let ui = self.clone();
        // Track the scalar cursor once, not a clone of the complete model
        // for every row on every tick.
        let cursor = computed(move || model.with(|vm| vm.list_cursor));
        let start = computed(move || model.with(|vm| vm.list_page.start));
        let revealed = signal(None);
        each(
            move || model.with(page_list),
            // An in-flight press must never retarget a new login/provider
            // generation, even with the same label at the same position.
            |(index, row): &(usize, ListRow)| {
                (
                    *index,
                    row.key.clone(),
                    row.anchor
                        .as_ref()
                        .map(|a| (a.id().clone(), a.generation().revision())),
                )
            },
            move |row: ReadSignal<(usize, ListRow)>, index: ReadSignal<usize>| {
                let press = ui.clone();
                let selected = move || cursor.get() == index.get();
                let control = element_ref();
                effect(move || {
                    if selected() && revealed.get_untracked() != Some((start.get(), index.get())) {
                        revealed.set(Some((start.get(), index.get())));
                        let mut options = nsh_core::RevealOptions::default();
                        options.vertical = nsh_core::ScrollAlignment::Nearest;
                        options.animated = false;
                        control.reveal(options);
                    }
                });
                nsh_base::button()
                    .test_id(&format!("nsh-item-{}", index.get_untracked()))
                    .element_ref(&control)
                    .selected(selected)
                    .flex_row()
                    .gap_3()
                    .items_center()
                    .px_3()
                    .py_1()
                    .min_h(move || px(frame.get().row))
                    .border_b_1()
                    .border_color(move || theme().muted)
                    .bg(move || {
                        if selected() {
                            theme().secondary
                        } else {
                            theme().card
                        }
                    })
                    .hover(|s| s.bg(move || theme().muted))
                    .focus_visible(|s| s.border_1().border_color(move || theme().ring))
                    .on_press(move || {
                        let (position, item) = row.get_untracked();
                        press.dispatch(|session| {
                            let _ = session.select_list_item(page, position, &item);
                        })
                    })
                    .child(if page == PageKind::Services {
                        service_cells(row).into_element()
                    } else if matches!(page, PageKind::Startup | PageKind::Users) {
                        inventory_cells(page, row).into_element()
                    } else {
                        view()
                            .flex_row()
                            .gap_3()
                            .flex_1()
                            .min_w_0()
                            .child(
                                text(move || row.with(|(_, item)| item.title.clone()))
                                    .min_w_0()
                                    .flex_1()
                                    .text_color(move || theme().foreground),
                            )
                            .child(
                                text(move || row.with(|(_, item)| item.detail.clone()))
                                    .min_w_0()
                                    .flex_1()
                                    .flex_grow(2.0)
                                    .text_color(move || theme().foreground),
                            )
                            .into_element()
                    })
            },
        )
    }
}
