//! One checkable column picker for both NSH viewport types. The view
//! proposes a desired state; the existing column/config owner admits it.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::geometry::Axis;
use nsh_core::keymap::{Key, Keystroke, Modifiers};
use nsh_core::prelude::*;
use nsh_core::{KeyCapture, KeyEvent};
use taskmanager_application::i18n::t;

use crate::bridge::columns::ColumnMove;
use crate::bridge::{ColumnPickerAction, ColumnToggleView};

#[derive(Clone, Copy)]
pub enum ColumnPickerLayout {
    Points,
    Cells { height: Points },
}

pub fn picker(
    flags: Memo<Option<Vec<ColumnToggleView>>>,
    layout: ColumnPickerLayout,
    action: impl Fn(ColumnPickerAction) + 'static,
) -> impl IntoElement {
    let action = Rc::new(action);
    when(
        move || flags.with(Option::is_some),
        move || panel(flags, layout, action.clone()),
    )
}

fn panel(
    flags: Memo<Option<Vec<ColumnToggleView>>>,
    layout: ColumnPickerLayout,
    action: Rc<dyn Fn(ColumnPickerAction)>,
) -> impl IntoElement {
    let list_action = action.clone();
    let heading = text(t("proc.choose_columns")).text_color(move || theme().foreground);
    let close = nsh_base::button()
        .test_id("nsh-close-columns")
        .on_press(move || action(ColumnPickerAction::Close))
        .child(text(t("common.close")).text_color(move || theme().foreground));
    let choices = each(
        move || flags.with(|rows| rows.clone().unwrap_or_default()),
        |row: &ColumnToggleView| row.token,
        move |row: ReadSignal<ColumnToggleView>, _: ReadSignal<usize>| {
            let action = list_action.clone();
            let shift = list_action.clone();
            let token = row.get_untracked().token;
            let button = nsh_base::button()
                .test_id(&format!("nsh-column-{token}"))
                .selected(move || row.with(|item| !item.hidden))
                .disabled(move || row.with(|item| item.disabled))
                .on_press(move || {
                    let item = row.get_untracked();
                    if !item.disabled {
                        action(ColumnPickerAction::SetVisible {
                            token: item.token,
                            visible: item.hidden,
                        });
                    }
                })
                .child(
                    text(move || {
                        row.with(|item| {
                            let marker = if item.hidden { "□" } else { "▸" };
                            format!("{marker} {}", item.label)
                        })
                    })
                    .number_of_lines(1)
                    .text_color(move || {
                        if row.with(|item| item.disabled) {
                            theme().muted_foreground
                        } else {
                            theme().foreground
                        }
                    }),
                );
            // The focused button's raw transition bubbles to this row;
            // the vertical terminal toolbar still owns Up/Down focus.
            let keys = view()
                .test_id(&format!("nsh-column-keys-{token}"))
                .capture_keys(move || row.with(move_capture))
                .on_key_down(move |event: &KeyEvent| {
                    if let Some(intent) = row.with_untracked(|item| move_intent(item, event)) {
                        shift(intent);
                    }
                });
            keys.child(match layout {
                ColumnPickerLayout::Cells { height } => button.h(height).flex_shrink_0(),
                ColumnPickerLayout::Points => button,
            })
        },
    );
    let surface = view().test_id("nsh-column-picker").flex_col().min_w_0();
    let hint = text(t("proc.reorder_columns_hint"))
        .number_of_lines(1)
        .text_color(move || theme().muted_foreground);
    match layout {
        ColumnPickerLayout::Points => surface
            .gap_2()
            .child(heading)
            .child(hint)
            .child(view().flex_row().flex_wrap().gap_2().child(choices))
            .child(close),
        ColumnPickerLayout::Cells { height } => surface
            .child(heading.h(height).number_of_lines(1))
            .child(hint.h(height))
            .child(
                nsh_base::toolbar()
                    .axis(Axis::Vertical)
                    .accessibility_label(Some(SharedString::from(t("proc.choose_columns"))))
                    .child(choices),
            )
            .child(close.h(height).flex_shrink_0()),
    }
}

fn move_capture(row: &ColumnToggleView) -> KeyCapture {
    if row.disabled {
        return KeyCapture::None;
    }
    KeyCapture::keys(
        [(row.earlier, Key::Left), (row.later, Key::Right)]
            .into_iter()
            .filter_map(|(neighbor, key)| {
                neighbor.map(|_| Keystroke {
                    modifiers: Modifiers::default(),
                    key,
                })
            }),
    )
}

fn move_intent(row: &ColumnToggleView, event: &KeyEvent) -> Option<ColumnPickerAction> {
    if row.disabled || event.repeat || event.modifiers != Modifiers::default() {
        return None;
    }
    let (direction, neighbor) = match event.key.as_ref() {
        "ArrowLeft" => (ColumnMove::Earlier, row.earlier?),
        "ArrowRight" => (ColumnMove::Later, row.later?),
        _ => return None,
    };
    Some(ColumnPickerAction::Move {
        token: row.token,
        direction,
        neighbor,
    })
}
