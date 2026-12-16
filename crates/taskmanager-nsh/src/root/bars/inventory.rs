//! NSH desktop cells and action-strip presentation over both flat
//! inventories. The column schema, eligibility and labels are shared
//! with terminal layout, including disabled native-policy actions.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::{InventoryActionItem, InventoryColumn, ListRow, PageKind};
use taskmanager_shell::InventoryRowAnchor;

use super::super::{ShellUi, action_button};

pub(in crate::root) fn inventory_toolbar(ui: ShellUi, page: PageKind) -> impl IntoElement {
    let model = ui.model;
    view()
        .test_id("nsh-inventory-actions")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(each(
            move || {
                model.with(|vm| {
                    if vm.inventory_empty.is_some() {
                        return Vec::new();
                    }
                    let controls = &vm.inventory_controls;
                    controls
                        .actions
                        .iter()
                        .map(|item| (*item, controls.target.clone()))
                        .collect::<Vec<_>>()
                })
            },
            |(item, anchor): &(InventoryActionItem, Option<InventoryRowAnchor>)| {
                (
                    item.action.id(),
                    anchor
                        .as_ref()
                        .map(|anchor| (anchor.id().clone(), anchor.generation().revision())),
                )
            },
            move |bound: ReadSignal<(InventoryActionItem, Option<InventoryRowAnchor>)>,
                  _: ReadSignal<usize>| {
                let press = ui.clone();
                let item = bound.get_untracked().0;
                action_button()
                    .test_id(item.action.id())
                    .disabled(move || !bound.with(|(item, _)| item.enabled))
                    .on_press(move || {
                        let (item, target) = bound.get_untracked();
                        if item.enabled
                            && let Some(target) = target
                        {
                            press.dispatch(|session| {
                                session.request_inventory_action_for(&target, item.action)
                            });
                        }
                    })
                    .child(text(item.action.label()).text_color(move || {
                        if bound.with(|(item, _)| item.enabled) {
                            theme().foreground
                        } else {
                            theme().muted_foreground
                        }
                    }))
            },
        ))
        .child(
            text(move || {
                model.with(|vm| {
                    if page == PageKind::Startup {
                        vm.startup_status_line.clone()
                    } else {
                        vm.inventory_controls
                            .notice()
                            .map_or_else(|| vm.session_status_line.clone(), str::to_owned)
                    }
                })
            })
            .min_w_0()
            .number_of_lines(2u32)
            .text_color(move || theme().muted_foreground),
        )
}

fn cell(column: InventoryColumn, body: impl IntoElement) -> impl IntoElement {
    view()
        .min_w_0()
        .flex_1()
        .flex_grow(match column {
            InventoryColumn::StartupName | InventoryColumn::User | InventoryColumn::Logon => 2.0,
            InventoryColumn::StartupCommand => 3.0,
            _ => 1.0,
        })
        .child(body)
}

pub(in crate::root) fn inventory_header(ui: ShellUi, page: PageKind) -> impl IntoElement {
    let model = ui.model;
    view()
        .test_id("nsh-inventory-header")
        .flex_row()
        .gap_3()
        .px_2()
        .children(
            InventoryColumn::for_page(page)
                .iter()
                .copied()
                .map(|column| {
                    let heading = move || model.with(|vm| column.heading(vm.inventory_sort));
                    let label = text(heading)
                        .number_of_lines(1u32)
                        .text_color(move || theme().foreground);
                    let press = ui.clone();
                    cell(
                        column,
                        if column.sort().is_some() {
                            action_button()
                                .test_id(&format!("nsh-inventory-sort-{}", column.label_key()))
                                .on_press(move || {
                                    press.dispatch(|session| session.sort_inventory(column))
                                })
                                .child(label)
                                .into_element()
                        } else {
                            label.into_element()
                        },
                    )
                }),
        )
}

pub(in crate::root) fn inventory_cells(
    page: PageKind,
    bound: ReadSignal<(usize, ListRow)>,
) -> impl IntoElement {
    view().flex_row().min_w_0().flex_1().gap_3().children(
        InventoryColumn::for_page(page)
            .iter()
            .copied()
            .map(|column| {
                cell(
                    column,
                    text(move || bound.with(|(_, row)| column.value(row).to_owned()))
                        .number_of_lines(1u32)
                        .text_color(move || match column {
                            InventoryColumn::StartupName | InventoryColumn::User => {
                                theme().foreground
                            }
                            InventoryColumn::StartupStatus
                                if bound.with(|(_, row)| row.enabled) =>
                            {
                                theme().primary
                            }
                            _ => theme().muted_foreground,
                        }),
                )
            }),
    )
}
