//! The bounded body slot. Each route installs only its own controls;
//! selection details, list contents and the system report have explicit
//! scroll owners. The table and performance host own their own viewports.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::ShellUi;
use super::bars::{
    action_bar, hardware_actions_bar, proc_action_rows, proc_status_filter_rows,
    service_filter_rows, startup_page_controls, system_section_rows, users_controls,
};
use super::charts::{dashboard_charts, performance_charts};
use super::hardware_cards::hardware_cards;
use super::page_text::{page_body, page_list, stats_line};
use super::table::{Pager, applications_table, page_controls};
use taskmanager_nsh_surface::bridge::{ListRow, PageKind};

impl ShellUi {
    pub(super) fn page_content(&self, page: PageKind) -> AnyElement {
        match page {
            PageKind::Applications => self.applications().into_element(),
            PageKind::Performance => self.performance().into_element(),
            PageKind::System => self.system().into_element(),
            PageKind::Services
            | PageKind::Startup
            | PageKind::Users
            | PageKind::AppHistory
            | PageKind::Other => self.inventory(page).into_element(),
        }
    }

    fn disclosure(&self, label: &'static str) -> impl IntoElement + use<> {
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
            .on_press(move || expanded.set(!expanded.get_untracked()))
            .child(text(t(label)).text_color(move || theme().foreground))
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
                        move || model.with(|vm| vm.selected_pid.is_some()),
                        move || actions.disclosure("proc.actions"),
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
                                // The table keeps the remaining flex slot. Dense batch
                                // actions scroll sideways; verbose details scroll vertically.
                                scroll()
                                    .test_id("nsh-process-details")
                                    .max_h(move || px(frame.get().control * 2.0))
                                    .child(scroll().horizontal().child(more.bind(proc_action_rows)))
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
    }

    fn performance(&self) -> impl IntoElement + use<> {
        let expanded = self.expanded;
        let model = self.model;
        let charts = self.clone();
        let devices = self.clone();
        view()
            .test_id("nsh-performance")
            .min_w_0()
            .min_h_0()
            .flex_1()
            .gap_2()
            .child(
                view()
                    .flex_row()
                    .gap_2()
                    .items_center()
                    .child(
                        text(move || model.with(stats_line))
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(self.disclosure("sidebar.devices")),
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
        let hardware = computed(move || model.with(|vm| vm.hardware_view.clone()));
        view()
            .test_id("nsh-system")
            .min_h_0()
            .min_w_0()
            .flex_1()
            .gap_2()
            .child(self.bind(system_section_rows))
            .child(
                scroll()
                    .test_id("nsh-system-report")
                    .flex_1()
                    .min_h_0()
                    .child(
                        view()
                            .gap_2()
                            .child(self.bind(hardware_actions_bar))
                            .child(self.bind(dashboard_charts))
                            .child(dynamic(move || hardware.get().map(hardware_cards)))
                            .child(
                                text(move || model.with(page_body))
                                    .selectable(true)
                                    .text_color(move || theme().foreground),
                            ),
                    ),
            )
    }

    fn inventory(&self, page: PageKind) -> impl IntoElement + use<> {
        let model = self.model;
        let controls = self.clone();
        let mut top = view().gap_2().child(
            text(move || model.with(page_body))
                .number_of_lines(2u32)
                .text_color(move || theme().muted_foreground),
        );
        if matches!(
            page,
            PageKind::Services | PageKind::Startup | PageKind::Users
        ) {
            let pager = self.clone();
            top = top.child(when(
                move || model.with(|vm| vm.list_page.has_previous() || vm.list_page.has_next()),
                move || page_controls(pager.clone(), Pager::Inventory),
            ));
        }
        if page == PageKind::Services {
            top = top.child(self.bind(service_filter_rows));
        }
        if matches!(page, PageKind::Services | PageKind::Startup) {
            top = top.child(when(
                move || {
                    model.with(|vm| {
                        let rows = if page == PageKind::Services {
                            &vm.services
                        } else {
                            &vm.startup
                        };
                        rows.get(vm.list_cursor)
                            .is_some_and(|item| item.anchor.is_some())
                    })
                },
                move || scroll().horizontal().child(controls.bind(action_bar)),
            ));
        }
        view()
            .test_id("nsh-inventory")
            .min_h_0()
            .min_w_0()
            .flex_1()
            .gap_2()
            .child(top)
            .child(
                scroll()
                    .test_id("nsh-list")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .child(self.bind(startup_page_controls))
                    .child(self.bind(users_controls))
                    .child(self.list_rows(page)),
            )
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
            },
        )
    }
}
