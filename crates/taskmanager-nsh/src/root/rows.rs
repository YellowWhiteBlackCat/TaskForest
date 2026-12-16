//! Recycled process rows. Keep a press tied to what was displayed when
//! it began, even if an incoming sample reorders or reuses this slot.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::columns::{
    COLUMN_GAP, CPU_TOKEN, NAME_TOKEN, SELECTION_WIDTH, TREND_WIDTH,
};
use taskmanager_nsh_surface::bridge::{ColView, ProcRow, ProcessPick};

use super::table::Table;

fn cell_value(row: &ProcRow, token: &'static str) -> String {
    if token == NAME_TOKEN {
        return row.name.clone();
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
) -> Vec<AnyElement> {
    // Token and alignment are immutable for the lifetime of this keyed
    // column. Widths, readings and zero treatment remain live bindings.
    let (token, numeric) = column.with_untracked(|col| (col.token, col.numeric));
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
    let context = ui.clone();
    let rows = ui.rows;
    let frame = ui.frame;
    let item = computed(move || rows.with(|rows| rows.get(at.index()).cloned()));
    let pressed = stored(None::<ProcRow>);
    let selected = computed(move || {
        item.with(|row| row.as_ref().is_some_and(|row| row.marked || row.focused))
    });
    view()
        .test_id("nsh-process-row")
        .role(AccessibilityRole::Row)
        .accessibility_state(move || AccessibilityState {
            selected: selected.get(),
            disabled: item.with(|row| row.as_ref().is_none_or(|row| row.anchor.is_none())),
            ..AccessibilityState::default()
        })
        .flex_row()
        .items_center()
        .h(move || px(frame.get().row))
        .gap(px(COLUMN_GAP))
        .bg(move || {
            if selected.get() {
                theme().secondary
            } else {
                theme().card
            }
        })
        .hover(|s| s.bg(move || theme().muted))
        .on_press_down(move |_: &PressEvent| {
            pressed.replace(item.get_untracked());
        })
        .on_context_menu(move |_: &ContextMenuEvent| {
            let Some(row) = item.get_untracked() else {
                return;
            };
            let mut accepted = false;
            context.dispatch(|session| {
                accepted = session.pick_process_row(&row, ProcessPick::Context);
            });
            if accepted {
                context.show_process_menu();
            }
        })
        .on_press(move |event: &PressEvent| {
            let row = if event.clicks == 0 {
                // Keyboard and accessibility activations have no press-down.
                item.get_untracked()
            } else {
                pressed.replace(None)
            };
            let Some(row) = row else {
                return;
            };
            let pick = if event.modifiers.shift {
                ProcessPick::Extend
            } else if event.modifiers.ctrl || event.modifiers.cmd {
                ProcessPick::Toggle
            } else {
                ProcessPick::Single
            };
            ui.dispatch(|session| {
                if session.pick_process_row(&row, pick)
                    && event.clicks == 2
                    && row.focused
                    && pick == ProcessPick::Single
                {
                    session.open_properties();
                }
            });
        })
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
            move |column, _| cell(item, column, table.gray_zero),
        ))
}
