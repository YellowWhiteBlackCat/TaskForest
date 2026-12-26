//! Point-host adapter for the shared NSH column picker.

use nsh_core::prelude::*;

use super::publish;
use taskmanager_nsh_surface::bridge::{ProcRow, SharedSession, ViewModel, borrow_session};
use taskmanager_nsh_surface::ui::columns::{ColumnPickerLayout, picker};

pub(crate) fn columns_bar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    picker(
        computed(move || model.with(|vm| vm.column_toggles.clone())),
        ColumnPickerLayout::Points,
        move |action| {
            borrow_session(&session).column_picker_action(action);
            publish(&session, model, rows, search);
        },
    )
}
