//! Desktop host adapter for the shared parity workbench inspector.

use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::{
    ProcRow, SharedSession, ViewModel, borrow_session, workbench::WorkbenchAction,
};
use taskmanager_nsh_surface::ui::workbench::{WorkbenchLayout, workbench_panel};

use super::publish;

pub(crate) fn workbench_bar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    workbench_panel(
        computed(move || model.with(|vm| vm.workbench.clone())),
        WorkbenchLayout::Points,
        move |action: WorkbenchAction| {
            borrow_session(&session).workbench_action(action);
            publish(&session, model, rows, search);
        },
    )
}
