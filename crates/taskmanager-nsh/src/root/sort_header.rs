//! Sticky header. Columns are keyed by contract token, never by position.
//! Handles live within the width shared with the corresponding data cell.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::columns::{COLUMN_GAP, SELECTION_WIDTH};
use taskmanager_nsh_surface::bridge::{ColView, borrow_session};
use taskmanager_nsh_surface::ui::primitives::{chrome_metrics_context, read_metrics};
use taskmanager_shell::saved_views::sort_from_token;

use super::table::Table;

pub(super) fn header_row(table: Table) -> impl IntoElement {
    let frame = table.ui.frame;
    let metrics = chrome_metrics_context();
    view()
        .test_id("nsh-process-header")
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(frame.get().table_row))
        .text_size(move || read_metrics(metrics).table_header_font)
        .gap(px(COLUMN_GAP))
        .bg(move || theme().secondary)
        .border_b_1()
        .border_color(move || theme().border)
        .child(view().flex_none().w(px(SELECTION_WIDTH)))
        .child(each(
            table.columns,
            |column: &ColView| column.token,
            move |column: ReadSignal<ColView>, _| {
                let (token, resizable) = column.with_untracked(|col| (col.token, col.resizable));
                let mut cell = view()
                    .role(AccessibilityRole::ColumnHeader)
                    .flex_row()
                    .flex_none()
                    .items_center()
                    .h_full()
                    .w(move || px(column.with(ColView::slot_width)));
                if let Some(sort_col) = sort_from_token(token) {
                    let ui = table.ui.clone();
                    cell = cell.child(
                        nsh_base::button()
                            .test_id(&format!("nsh-sort-{token}"))
                            .selected(move || column.with(|col| col.sorted))
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .justify_center()
                            .hover(|s| s.bg(move || theme().muted))
                            .on_press(move || {
                                ui.dispatch(|session| session.sort_by_column(sort_col))
                            })
                            .child(
                                text(move || column.with(|col| col.heading.clone()))
                                    .text_size(move || read_metrics(metrics).table_header_font)
                                    .truncate()
                                    .text_color(move || {
                                        if column.with(|col| col.sorted) {
                                            theme().primary
                                        } else {
                                            theme().foreground
                                        }
                                    }),
                            ),
                    );
                }
                if resizable {
                    let session = table.ui.session.clone();
                    cell = cell.child(
                        view()
                            .test_id(&format!("nsh-resize-{token}"))
                            .w(px(COLUMN_GAP))
                            .h_full()
                            .flex_none()
                            .items_center()
                            .hover(|s| s.bg(move || theme().muted))
                            .on_press_down(move |_: &PressEvent| {
                                borrow_session(&session).begin_col_drag(token);
                            })
                            .child(view().h_full().w(px(1.0)).bg(move || theme().border)),
                    );
                }
                cell
            },
        ))
}
