//! Shared NSH editor for the Performance device list.
//!
//! The cell host uses the same device projection and owner actions as the
//! desktop rail. Only geometry and the native focus budget vary by host.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::geometry::Axis;
use nsh_core::keymap::{Key, Keystroke, Modifiers};
use nsh_core::prelude::*;
use nsh_core::{KeyCapture, KeyEvent};
use taskmanager_application::i18n::t;

use crate::bridge::SidebarDeviceView;

#[derive(Clone, Copy)]
pub enum SidebarEditorLayout {
    Points,
    Cells { height: Points },
}

/// Actions are identity-keyed. A row index is not stable after a hide or
/// reorder mutation republishes the shared device projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SidebarEditorAction {
    ToggleVisibility(String),
    Move { key: String, up: bool },
    Select(String),
    Close,
}

pub fn editor(
    model: Memo<Vec<SidebarDeviceView>>,
    layout: SidebarEditorLayout,
    on_action: impl Fn(SidebarEditorAction) + 'static,
) -> impl IntoElement {
    let action = Rc::new(on_action);
    let close = action.clone();
    let rows_action = action.clone();
    let rows = each(
        move || model.with(|rows| rows.clone()),
        |row: &SidebarDeviceView| row.key.clone(),
        move |row: ReadSignal<SidebarDeviceView>, _: ReadSignal<usize>| {
            let key = row.get_untracked().key;
            let click = rows_action.clone();
            let keyboard = rows_action.clone();
            let click_key = key.clone();
            let keyboard_key = key.clone();
            let line = nsh_base::button()
                .test_id(&format!("nsh-sidebar-editor-{key}"))
                .on_press(move || {
                    click(SidebarEditorAction::ToggleVisibility(click_key.clone()));
                })
                .child(
                    text(move || {
                        row.with(|item| {
                            format!(
                                "{} [{}] {}",
                                if item.visible { ">" } else { " " },
                                if item.visible { "x" } else { " " },
                                item.title
                            )
                        })
                    })
                    .number_of_lines(1)
                    .text_color(move || theme().foreground),
                );
            // Enter selects a concrete device; Space toggles visibility.
            // Horizontal motion stays on the focused row so the vertical
            // toolbar can retain focus across identity-keyed reorder updates.
            let keys = view()
                .test_id(&format!("nsh-sidebar-editor-keys-{key}"))
                .capture_keys(move || {
                    KeyCapture::keys([
                        Keystroke {
                            modifiers: Modifiers::default(),
                            key: Key::Left,
                        },
                        Keystroke {
                            modifiers: Modifiers::default(),
                            key: Key::Right,
                        },
                        Keystroke {
                            modifiers: Modifiers::default(),
                            key: Key::Enter,
                        },
                        Keystroke {
                            modifiers: Modifiers::default(),
                            key: Key::Char(' '),
                        },
                    ])
                })
                .on_key_down(move |event: &KeyEvent| {
                    if event.repeat || event.modifiers != Modifiers::default() {
                        return;
                    }
                    let intent = match event.key.as_ref() {
                        "ArrowLeft" => SidebarEditorAction::Move {
                            key: keyboard_key.clone(),
                            up: true,
                        },
                        "ArrowRight" => SidebarEditorAction::Move {
                            key: keyboard_key.clone(),
                            up: false,
                        },
                        "Enter" => SidebarEditorAction::Select(keyboard_key.clone()),
                        " " => SidebarEditorAction::ToggleVisibility(keyboard_key.clone()),
                        _ => return,
                    };
                    keyboard(intent);
                });
            keys.child(match layout {
                SidebarEditorLayout::Cells { height } => line.h(height).flex_shrink_0(),
                SidebarEditorLayout::Points => line,
            })
        },
    );
    let heading = text(t("sidebar.edit_devices")).text_color(move || theme().foreground);
    let hint = text(move || {
        format!(
            "↑↓ · Space {}/{} · ←→ {}/{} · Enter {}",
            t("sidebar.show_device"),
            t("sidebar.hide_device"),
            t("sidebar.move_up"),
            t("sidebar.move_down"),
            t("common.details")
        )
    })
    .number_of_lines(1)
    .text_color(move || theme().muted_foreground);
    let close_button = nsh_base::button()
        .test_id("nsh-sidebar-editor-close")
        .on_press(move || close(SidebarEditorAction::Close))
        .child(text(t("common.close")).text_color(move || theme().foreground));
    let surface = view().test_id("nsh-sidebar-editor").flex_col().min_w_0();
    match layout {
        SidebarEditorLayout::Points => surface
            .gap_2()
            .child(heading)
            .child(hint)
            .child(nsh_base::toolbar().axis(Axis::Vertical).child(rows))
            .child(close_button),
        SidebarEditorLayout::Cells { height } => surface
            .child(heading.h(height).number_of_lines(1))
            .child(hint.h(height))
            .child(
                nsh_base::toolbar()
                    .axis(Axis::Vertical)
                    .accessibility_label(Some(SharedString::from(t("sidebar.edit_devices"))))
                    .child(rows),
            )
            .child(close_button.h(height).flex_shrink_0()),
    }
}
