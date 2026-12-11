//! Applications process rows of the NSH root.
//!
//! Each row is a flex line aligned to the resolved column band: the
//! selection marker, one fixed-width cell per visible contract column
//! (numeric cells right-aligned like GPUI's), and the CPU trend span
//! after the CPU cell. Cell text comes pre-formatted from the bridge
//! (`RowCellText` parity); the whole row selects on press.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;

use super::publish;
use crate::bridge::columns::{CPU_TOKEN, NAME_TOKEN};
use crate::bridge::{ProcRow, SharedSession, ViewModel, borrow_session};

fn cell_value(row: &ProcRow, token: &'static str) -> String {
    if token == NAME_TOKEN {
        return row.name.chars().take(28).collect();
    }
    row.cells
        .iter()
        .find(|(cell_token, _)| *cell_token == token)
        .map_or_else(|| "—".to_owned(), |(_, value)| value.clone())
}

pub(super) fn proc_row(
    row_session: SharedSession,
    row_model: Signal<ViewModel>,
    row_rows: Signal<Vec<ProcRow>>,
    row_search: Signal<String>,
    item: ReadSignal<ProcRow>,
    index: ReadSignal<usize>,
) -> impl IntoElement {
    let press_session = row_session.clone();
    let columns = row_model.get().columns;
    let mut cells: Vec<AnyElement> = vec![
        text(move || {
            if row_model.get().selected_pid == Some(item.get().pid) {
                "▸"
            } else {
                " "
            }
        })
        .w(px(18.0))
        .text_color(move || theme().foreground)
        .into_element(),
    ];
    for column in &columns {
        let token = column.token;
        let cell_item = item;
        let dimmed = token != NAME_TOKEN
            && row_model.get().gray_zero_values
            && item
                .get()
                .zero
                .iter()
                .zip(item.get().cells.iter())
                .any(|(zero, (cell_token, _))| *zero && *cell_token == token);
        let mut cell = text(move || cell_value(&cell_item.get(), token))
            .w(px(column.width))
            .text_color(move || {
                if dimmed {
                    theme().muted_foreground
                } else {
                    theme().foreground
                }
            });
        if column.numeric {
            cell = cell.text_right();
        }
        cells.push(cell.into_element());
        if token == CPU_TOKEN {
            let spark_item = item;
            cells.push(
                text(move || spark_item.get().spark.clone())
                    .w(px(56.0))
                    .text_color(move || theme().foreground)
                    .into_element(),
            );
        }
    }
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .on_press(move || {
            let at = index.get();
            {
                let mut guard = borrow_session(&press_session);
                guard.select_row(at);
            }
            publish(&press_session, row_model, row_rows, row_search);
        })
        .children(cells)
}
