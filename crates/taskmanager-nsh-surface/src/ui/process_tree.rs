//! The same semantic tree row and disclosure actions on both NSH hosts.
//! Hosts allocate points/cells; only this component interprets a press.

use nsh_base::{ButtonElement, button};
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use crate::bridge::{ProcRow, ProcessPick, ProcessTreeCell, ProcessView};

#[must_use]
pub fn view_toggle_label(mode: ProcessView) -> &'static str {
    t(match mode {
        ProcessView::Flat => "proc.view_tree",
        ProcessView::Tree => "proc.view_flat",
    })
}

pub fn process_tree_switch(
    mode: impl Fn() -> ProcessView + Copy + 'static,
    toggle: impl Fn() + 'static,
) -> ButtonElement {
    button()
        .test_id("nsh-process-tree-switch")
        .selected(move || mode() == ProcessView::Tree)
        .on_press(toggle)
        .child(text(move || view_toggle_label(mode())))
}

fn disclosure(expanded: bool) -> &'static str {
    if expanded { "▾" } else { "▸" }
}

#[must_use]
pub fn process_tree_name(row: &ProcRow) -> String {
    if let Some(count) = row.tree.as_ref().and_then(|cell| cell.member_count) {
        format!("{} ×{count}", row.name)
    } else {
        row.name.clone()
    }
}

/// Prefix in whole cells. Keep room for the name even on deeply nested rows.
#[must_use]
pub fn process_tree_prefix(cell: &ProcessTreeCell, width: usize) -> String {
    if width < 4 {
        return String::new();
    }
    let indent = cell
        .depth
        .saturating_mul(2)
        .min(width.saturating_sub(3) / 2);
    let arrow = cell.expanded.map_or(" ", disclosure);
    format!("{}{arrow} ", " ".repeat(indent))
}

pub fn process_tree_row(
    row: impl Fn() -> Option<ProcRow> + 'static,
    activate: impl Fn(ProcRow, ProcessPick, bool) + Clone + 'static,
) -> View {
    let row = computed(row);
    let pressed = stored(None::<ProcRow>);
    let context = activate.clone();
    view()
        .test_id("nsh-process-row")
        .role(move || {
            row.with(|item| {
                if item.as_ref().is_some_and(|row| row.tree.is_some()) {
                    AccessibilityRole::TreeItem
                } else {
                    AccessibilityRole::Row
                }
            })
        })
        .accessibility_state(move || {
            row.with(|item| AccessibilityState {
                selected: item.as_ref().is_some_and(|row| row.focused || row.marked),
                disabled: item
                    .as_ref()
                    .is_none_or(|row| row.tree.is_none() && row.anchor.is_none()),
                expanded: item
                    .as_ref()
                    .and_then(|row| row.tree.as_ref())
                    .and_then(|tree| tree.expanded),
                ..AccessibilityState::default()
            })
        })
        .on_press_down(move |_: &PressEvent| {
            pressed.replace(row.get_untracked());
        })
        .on_context_menu(move |_: &ContextMenuEvent| {
            if let Some(row) = row.get_untracked() {
                context(row, ProcessPick::Context, false);
            }
        })
        .on_press(move |event: &PressEvent| {
            let item = if event.clicks == 0 {
                row.get_untracked()
            } else {
                pressed.replace(None)
            };
            let Some(item) = item else {
                return;
            };
            let pick = if event.modifiers.shift {
                ProcessPick::Extend
            } else if event.modifiers.ctrl || event.modifiers.cmd {
                ProcessPick::Toggle
            } else {
                ProcessPick::Single
            };
            activate(item, pick, event.clicks == 2);
        })
}

pub fn process_tree_disclosure(
    row: Memo<Option<ProcRow>>,
    toggle: impl Fn(ProcRow) + 'static,
) -> View {
    let expanded = move || {
        row.with(|row| {
            row.as_ref()
                .and_then(|row| row.tree.as_ref())
                .and_then(|cell| cell.expanded)
        })
    };
    let pressed = stored(None::<ProcRow>);
    view()
        .test_id("nsh-process-tree-disclosure")
        .role(AccessibilityRole::Button)
        .focusable(move || expanded().is_some())
        .label(move || {
            SharedString::from(t(if expanded() == Some(true) {
                "proc.collapse_branch"
            } else {
                "proc.expand_branch"
            }))
        })
        .accessibility_state(move || AccessibilityState {
            expanded: expanded(),
            ..Default::default()
        })
        .on_press_down(move |_: &PressEvent| {
            pressed.replace(row.get_untracked());
        })
        .on_press(move |event: &PressEvent| {
            let item = if event.clicks == 0 {
                row.get_untracked()
            } else {
                pressed.replace(None)
            };
            if let Some(item) = item {
                toggle(item);
            }
        })
        .child(text(move || expanded().map_or(" ", disclosure)).number_of_lines(1))
}
