//! NSH desktop cells and action-strip presentation over both flat
//! inventories. The column schema, eligibility and labels are shared
//! with terminal layout, including disabled native-policy actions.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::{InventoryColumn, ListRow, PageKind};
use taskmanager_nsh_surface::ui::inventory::{inventory_choices, inventory_strip};
use taskmanager_nsh_surface::ui::primitives::font_weight;
use taskmanager_theme::tokens::FONT_WEIGHT_HEADER;

use super::super::{ShellUi, style_action_button};

/// The inventory pages' action strip: the row-targeting action buttons.
///
/// The strip carries NO status prose. The control receipt, the provider
/// notice and the blocked reason live in the shared status band, so the
/// list keeps the vertical space instead of losing a line to them.
pub(in crate::root) fn inventory_toolbar(ui: ShellUi, _page: PageKind) -> impl IntoElement {
    let model = ui.model;
    view()
        .test_id("nsh-inventory-actions")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .min_w_0()
        .child(inventory_strip(
            move || model.with(inventory_choices),
            style_action_button,
            move |choice| ui.dispatch(|session| choice.invoke(session)),
        ))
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
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .bg(move || theme().secondary)
        .border_b_1()
        .border_color(move || theme().border)
        .children(
            InventoryColumn::for_page(page)
                .iter()
                .copied()
                .map(|column| {
                    let heading = move || model.with(|vm| column.heading(vm.inventory_sort));
                    let sorted = move || {
                        model.with(|vm| {
                            column
                                .sort()
                                .is_some_and(|s| vm.inventory_sort.is_some_and(|(col, _)| col == s))
                        })
                    };
                    let press = ui.clone();
                    cell(
                        column,
                        if column.sort().is_some() {
                            nsh_base::button()
                                .test_id(&format!("nsh-inventory-sort-{}", column.label_key()))
                                .flex_row()
                                .items_center()
                                .justify_start()
                                .px_1()
                                .py(px(2.0))
                                .rounded(move || theme().radius)
                                .hover(|s| s.bg(move || theme().muted))
                                .on_press(move || {
                                    press.dispatch(|session| session.sort_inventory(column))
                                })
                                .child(
                                    text(heading)
                                        .number_of_lines(1u32)
                                        .font_weight(font_weight(FONT_WEIGHT_HEADER))
                                        .text_color(move || {
                                            if sorted() {
                                                theme().primary
                                            } else {
                                                theme().foreground
                                            }
                                        }),
                                )
                                .into_element()
                        } else {
                            text(heading)
                                .number_of_lines(1u32)
                                .font_weight(font_weight(FONT_WEIGHT_HEADER))
                                .text_color(move || theme().muted_foreground)
                                .into_element()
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
