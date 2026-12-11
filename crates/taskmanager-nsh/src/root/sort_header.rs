//! Applications column-header row of the NSH root.
//!
//! One header cell per visible contract column: the label button
//! sorts through the bridge seam (same column toggles direction,
//! otherwise switches), and every resizable column carries a drag
//! handle at its right edge. Press anchors the drag, moves over the
//! header row update the preview width, and release persists it —
//! GPUI's drag contract bound to the shared resize policy. The Name
//! column is the flexible identity column: no handle, like GPUI.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use nsh_core::{MouseEvent, PressEvent};
use taskmanager_application::i18n::t;
use taskmanager_shell::SortCol;
use taskmanager_shell::saved_views::sort_from_token;

use super::publish;
use crate::bridge::{ProcRow, SharedSession, ViewModel, borrow_session};

fn sort_button(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
    label_key: &'static str,
    column: SortCol,
) -> impl IntoElement {
    nsh_base::button()
        .on_press(move || {
            {
                let mut guard = borrow_session(&bar_session);
                guard.sort_by_column(column);
            }
            publish(&bar_session, bar_model, bar_rows, bar_search);
        })
        .child(text(t(label_key)).text_color(move || theme().foreground))
}

fn drag_handle(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
    token: &'static str,
) -> impl IntoElement {
    view()
        .w(px(12.0))
        .h(px(20.0))
        .bg(move || theme().muted)
        .on_press_down(move |_event: &PressEvent| {
            {
                let mut guard = borrow_session(&bar_session);
                guard.begin_col_drag(token);
            }
            publish(&bar_session, bar_model, bar_rows, bar_search);
        })
}

pub(super) fn header_row(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let move_session = bar_session.clone();
    let up_session = bar_session.clone();
    let up_model = bar_model;
    let up_rows = bar_rows;
    let up_search = bar_search;
    let mut cells: Vec<AnyElement> = vec![view().w(px(18.0)).h(px(20.0)).into_element()];
    for column in bar_model.get().columns {
        let mut cell = view().flex_row().items_center().w(px(column.width));
        if let Some(sort_col) = sort_from_token(column.token) {
            cell = cell.child(sort_button(
                bar_session.clone(),
                bar_model,
                bar_rows,
                bar_search,
                column.label_key,
                sort_col,
            ));
        }
        if column.resizable {
            cell = cell.child(drag_handle(
                bar_session.clone(),
                bar_model,
                bar_rows,
                bar_search,
                column.token,
            ));
        }
        cells.push(cell.into_element());
        if column.token == crate::bridge::columns::CPU_TOKEN {
            cells.push(view().w(px(56.0)).h(px(20.0)).into_element());
        }
    }
    let sort_model = bar_model;
    cells.push(
        text(move || sort_model.get().sort_text.clone())
            .w(px(96.0))
            .text_color(move || theme().foreground)
            .into_element(),
    );
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .on_mouse_move({
            let session = move_session.clone();
            move |event: &MouseEvent| {
                if event.pressed_button.is_some() {
                    {
                        let mut guard = borrow_session(&session);
                        guard.drag_col_to(event.page_position.x.0);
                    }
                    publish(&session, bar_model, bar_rows, bar_search);
                }
            }
        })
        .on_mouse_up({
            let session = up_session.clone();
            move |_event: &MouseEvent| {
                {
                    let mut guard = borrow_session(&session);
                    guard.end_col_drag();
                }
                publish(&session, up_model, up_rows, up_search);
            }
        })
        .children(cells)
}
