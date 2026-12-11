//! Applications table band of the NSH root: a horizontally scrolling
//! content band whose width is the resolved column sum, carrying the
//! sticky header row and the vertically scrolling process rows — the
//! GPUI table's `process_table_content_width` band bound to NSH
//! scroll views.

use nsh_core::geometry::px;
use nsh_core::prelude::*;

use super::rows::proc_row;
use super::sort_header::header_row;
use crate::bridge::{ProcRow, SharedSession, ViewModel};

pub(super) fn applications_table(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let width_model = bar_model;
    let row_session = bar_session.clone();
    let row_model = bar_model;
    let row_rows = bar_rows;
    let row_search = bar_search;
    scroll().horizontal().flex_1().child(
        view()
            .flex_col()
            .w(move || px(width_model.get().table_width))
            .child(header_row(
                bar_session.clone(),
                bar_model,
                bar_rows,
                bar_search,
            ))
            .child(
                scroll()
                    .flex_1()
                    .child(each(bar_rows, |row: &ProcRow| row.pid, {
                        let row_session = row_session.clone();
                        move |item: ReadSignal<ProcRow>, index: ReadSignal<usize>| {
                            proc_row(
                                row_session.clone(),
                                row_model,
                                row_rows,
                                row_search,
                                item,
                                index,
                            )
                        }
                    })),
            ),
    )
}
