//! NSH desktop cells and action-strip presentation over both flat
//! inventories. The column schema, eligibility and labels are shared
//! with terminal layout, including disabled native-policy actions.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::{InventoryColumn, ListRow, PageKind};
use taskmanager_nsh_surface::ui::inventory::{inventory_choices, inventory_strip};

use super::super::{ShellUi, action_button, style_action_button};

pub(in crate::root) fn inventory_toolbar(ui: ShellUi, page: PageKind) -> impl IntoElement {
    let model = ui.model;
    view()
        .test_id("nsh-inventory-actions")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(inventory_strip(
            move || model.with(inventory_choices),
            style_action_button,
            move |choice| ui.dispatch(|session| choice.invoke(session)),
        ))
        .child(
            text(move || {
                model.with(|vm| {
                    if page == PageKind::Startup {
                        vm.startup_status_line.clone()
                    } else {
                        vm.inventory_controls
                            .receipt_or_notice()
                            .unwrap_or(&vm.session_status_line)
                            .to_owned()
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
