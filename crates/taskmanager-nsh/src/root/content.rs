//! The bounded body slot. Each route installs only its own controls;
//! selection details, list contents and the system report have explicit
//! scroll owners. The table and performance host own their own viewports.

use std::sync::Arc;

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
use super::page_text::{page_body, page_list, stats_line};
use super::table::{Pager, applications_table, page_controls};
use taskmanager_nsh_surface::bridge::SystemPlan;
use taskmanager_nsh_surface::bridge::performance_replay::PerformanceReplayView;
use taskmanager_nsh_surface::bridge::{ListRow, PageKind};
use taskmanager_nsh_surface::ui::app_history::{HistoryLayout, app_history};
use taskmanager_nsh_surface::ui::performance::replay::{replay_entry, replay_panel};
use taskmanager_nsh_surface::ui::performance::smart::smart_entry;
use taskmanager_nsh_surface::ui::system::system_page;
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
        app_history(
            computed(move || model.with(|vm| vm.history.clone())),
            HistoryLayout {
                compact: computed(move || {
                    frame.get().layout.profile == LayoutProfile::UltraCompact
                }),
                cell_height: None,
            },
            move |action| state.dispatch(|session| session.history_action(action)),
        )
    }

    fn disclosure(&self, label: &'static str, press: impl Fn() + 'static) -> ButtonElement {
        let expanded = self.expanded;
        let frame = self.frame;
        nsh_base::button()
            .test_id(label)
            .expanded(move || Some(expanded.get()))
            .min_h(move || px(frame.get().control))
            .px_3()
            .justify_center()
            .rounded(move || theme().radius)
            .bg(move || {
                if expanded.get() {
                    theme().secondary
                } else {
                    theme().card
                }
            })
            .hover(|s| s.bg(move || theme().muted))
            .focus_visible(|s| s.border_1().border_color(move || theme().ring))
            .on_press(press)
            .child(text(t(label)).text_color(move || theme().foreground))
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
            .gap_2()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        text(move || model.with(page_body))
                            .flex_1()
                            .min_w_0()
                            .text_color(move || theme().foreground),
                    )
                    .child(when(
                        move || model.with(|vm| vm.process_menu.is_some()),
                        move || {
                            let toggle = actions.clone();
                            actions.disclosure("proc.actions", move || toggle.toggle_process_menu())
                        },
                    )),
            )
            .child(
                scroll()
                    .horizontal()
                    .flex_shrink_0()
                    .min_w_0()
                    .child(self.bind(proc_status_filter_rows)),
            )
            .child(
                view()
                    .test_id("nsh-table-slot")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .bg(move || theme().card)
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
                        replay_panel(
                            replay,
                            move |series| replay_plot(series).into_element(),
                            move |action| {
                                choose.dispatch(|session| session.performance_replay_action(action))
                            },
                        )
                    },
                )
                .otherwise(move || live.performance_live(replay)),
            )
    }

    fn performance_live(
        &self,
        replay: Memo<Arc<PerformanceReplayView>>,
    ) -> impl IntoElement + use<> {
        let expanded = self.expanded;
        let model = self.model;
        let charts = self.clone();
        let devices = self.clone();
        let choose = self.clone();
        let inspect = self.clone();
        view()
            .min_w_0()
            .min_h_0()
            .flex_1()
            .gap_2()
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        text(move || model.with(stats_line))
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(replay_entry(replay, move |action| {
                        choose.dispatch(|session| session.performance_replay_action(action))
                    }))
                    .child(smart_entry(
                        computed(move || model.with(|vm| vm.smart_entry.clone())),
                        move |action| inspect.dispatch(|session| session.smart_action(action)),
                    ))
                    .child(self.disclosure("sidebar.devices", move || {
                        expanded.set(!expanded.get_untracked())
                    })),
            )
            .child(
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
                .child(self.bind(service_filter_rows));
        } else if page == PageKind::Startup {
            first_row = first_row.child(self.bind(startup_filter_rows));
        } else if page == PageKind::Users {
            first_row = first_row.child(inventory_toolbar(self.clone(), page));
        }
        let mut top = view().gap_2().child(first_row);
        let pager = self.clone();
        top = top.child(when(
            move || model.with(|vm| vm.list_page.has_previous() || vm.list_page.has_next()),
            move || page_controls(pager.clone(), Pager::Inventory),
        ));
        if page == PageKind::Services {
            top = top.child(services_toolbar(self.clone())).child(when(
                move || model.with(|vm| !vm.services.is_empty()),
                {
                    let columns = self.clone();
                    move || services_header(columns.clone())
                },
            ));
        } else if matches!(page, PageKind::Startup | PageKind::Users) {
            if page == PageKind::Startup {
                top = top.child(inventory_toolbar(self.clone(), page));
            }
            let columns = self.clone();
            top = top.child(when(
                move || model.with(|vm| vm.inventory_empty.is_none()),
                move || inventory_header(columns.clone(), page),
            ));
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
        view()
            .test_id("nsh-inventory")
            .min_h_0()
            .min_w_0()
            .flex_1()
            .gap_2()
            .child(top)
            .child(list)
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
                    .px_2()
                    .py_1()
                    .min_h(move || px(frame.get().row))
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
