//! Recycled process rows. Keep a press tied to what was displayed when
//! it began, even if an incoming sample reorders or reuses this slot.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::columns::{
    COLUMN_GAP, CPU_TOKEN, NAME_TOKEN, SELECTION_WIDTH, TREND_WIDTH,
};
use taskmanager_nsh_surface::bridge::{ColView, ProcRow, ProcessPick};
use taskmanager_nsh_surface::ui::primitives::{chrome_metrics_context, read_metrics};
use taskmanager_nsh_surface::ui::process_tree::{
    process_tree_disclosure, process_tree_name, process_tree_row,
};
use taskmanager_theme::tokens::SPACE_8;

use super::ShellUi;

use super::table::Table;

fn cell_value(row: &ProcRow, token: &'static str) -> String {
    if token == NAME_TOKEN {
        return process_tree_name(row);
    }
    row.cells
        .iter()
        .find(|(cell_token, _)| *cell_token == token)
        .map_or_else(|| "—".to_owned(), |(_, value)| value.clone())
}

fn cell(
    item: Memo<Option<ProcRow>>,
    column: ReadSignal<ColView>,
    gray_zero: Memo<bool>,
    ui: ShellUi,
) -> Vec<AnyElement> {
    // Token and alignment are immutable for the lifetime of this keyed
    // column. Widths, readings and zero treatment remain live bindings.
    let (token, numeric) = column.with_untracked(|col| (col.token, col.numeric));
    if token == NAME_TOKEN {
        let name = view()
            .w(move || px(column.with(|col| col.width)))
            .flex_none()
            .flex_row()
            .items_center()
            .pl(move || {
                let depth = item.with(|row| {
                    row.as_ref()
                        .and_then(|r| r.tree.as_ref())
                        .map_or(0, |cell| cell.depth)
                });
                let width = column.with(|col| col.width);
                px((depth as f32 * SPACE_8.0).min(width / 3.0))
            })
            .child(when(
                move || {
                    item.with(|row| {
                        row.as_ref()
                            .and_then(|row| row.tree.as_ref())
                            .and_then(|cell| cell.expanded)
                            .is_some()
                    })
                },
                move || {
                    let toggle = ui.clone();
                    process_tree_disclosure(item, move |row| {
                        toggle.dispatch(|session| {
                            let _ = session.toggle_process_branch(&row);
                        });
                    })
                    .flex_none()
                    .px_1()
                },
            ))
            .child(
                text(move || {
                    item.with(|row| row.as_ref().map_or_else(String::new, process_tree_name))
                })
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(move || theme().foreground),
            );
        return vec![name.into_element()];
    }
    let mut value = text(move || {
        item.with(|row| {
            row.as_ref()
                .map_or_else(String::new, |row| cell_value(row, token))
        })
    })
    .w(move || px(column.with(|col| col.width)))
    .flex_none()
    .truncate()
    .text_color(move || {
        let dimmed = token != NAME_TOKEN
            && gray_zero.get()
            && item.with(|row| {
                row.as_ref().is_some_and(|row| {
                    row.zero
                        .iter()
                        .zip(&row.cells)
                        .any(|(zero, (cell_token, _))| *zero && *cell_token == token)
                })
            });
        if dimmed {
            theme().muted_foreground
        } else {
            theme().foreground
        }
    });
    if numeric {
        value = value.tabular_nums().text_right();
    }
    let mut cells = vec![value.into_element()];
    if token == CPU_TOKEN {
        cells.push(
            text(move || {
                item.with(|row| {
                    row.as_ref()
                        .map_or_else(String::new, |row| row.spark.clone())
                })
            })
            .w(px(TREND_WIDTH))
            .flex_none()
            .truncate()
            .text_color(move || theme().foreground)
            .into_element(),
        );
    }
    cells
}

pub(super) fn proc_row(table: Table, at: Position) -> impl IntoElement {
    let ui = table.ui;
    let metrics = chrome_metrics_context();
    let actions = ui.clone();
    let cells = ui.clone();
    let rows = ui.rows;
    let frame = ui.frame;
    let item = computed(move || rows.with(|rows| rows.get(at.index()).cloned()));
    let selected = computed(move || {
        item.with(|row| row.as_ref().is_some_and(|row| row.marked || row.focused))
    });
    process_tree_row(
        move || item.get(),
        move |row, pick, double| {
            let mut accepted = false;
            actions.dispatch(|session| {
                accepted = session.activate_process_row(&row, pick, double);
            });
            if accepted && pick == ProcessPick::Context && row.anchor.is_some() {
                actions.show_process_menu();
            }
        },
    )
    .text_size(move || read_metrics(metrics).table_font)
    .flex_row()
    .items_center()
    .h(move || px(frame.get().table_row))
    .gap(px(COLUMN_GAP))
    .border_b_1()
    .border_color(move || theme().border.opacity(0.28))
    .bg(move || {
        if selected.get() {
            theme().secondary
        } else if at.index() % 2 == 1 {
            theme().background
        } else {
            theme().card
        }
    })
    .hover(|s| s.bg(move || theme().muted))
    .child(
        text(move || {
            item.with(|row| match row {
                Some(row) if row.focused => "▸",
                Some(row) if row.marked => "✓",
                _ => "",
            })
        })
        .w(px(SELECTION_WIDTH))
        .flex_none()
        .text_color(move || theme().primary),
    )
    .child(each(
        table.columns,
        |col: &ColView| col.token,
        move |column, _| cell(item, column, table.gray_zero, cells.clone()),
    ))
}
