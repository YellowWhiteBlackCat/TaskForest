//! Shared NSH process action control: data, hint, disabled semantics and
//! explicit activation are identical on point and cell hosts.

use nsh_core::prelude::*;

use crate::bridge::{ProcessAction, ProcessActionItem};

pub fn process_action_button(
    id: &str,
    item: impl Fn() -> Option<ProcessActionItem> + 'static,
    caption: impl Fn(&ProcessActionItem) -> String + 'static,
    invoke: impl Fn(ProcessAction) + 'static,
) -> View {
    let item = computed(item);
    let enabled = move || {
        item.with(|item| {
            item.as_ref()
                .is_some_and(|item| item.availability.allows_request())
        })
    };
    view()
        .test_id(id)
        .role(AccessibilityRole::Button)
        .disabled(move || !enabled())
        .focusable(enabled)
        .optional_hint(move || {
            item.with(|item| {
                item.as_ref()
                    .and_then(|item| item.availability.label())
                    .map(SharedString::from)
            })
        })
        .on_press(move || {
            if let Some(item) = item.get_untracked()
                && item.availability.allows_request()
            {
                invoke(item.action);
            }
        })
        .child(
            text(move || item.with(|item| item.as_ref().map_or_else(String::new, &caption)))
                .number_of_lines(1),
        )
}
