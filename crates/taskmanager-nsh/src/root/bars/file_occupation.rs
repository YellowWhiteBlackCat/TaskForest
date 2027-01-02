//! Desktop host adapter for the shared file-occupation workflow inspector.

use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::{
    FileOccupationAction, ProcRow, SharedSession, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::ui::file_occupation::{FileOccupationLayout, file_occupation_panel};

use super::publish;

pub(crate) fn file_occupation_bar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    file_occupation_panel(
        computed(move || model.with(|vm| vm.file_occupation.clone())),
        FileOccupationLayout::Points,
        move |action: FileOccupationAction| {
            borrow_session(&session).file_occupation_action(action);
            publish(&session, model, rows, search);
        },
    )
}
