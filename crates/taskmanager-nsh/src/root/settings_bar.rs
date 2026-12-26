//! Desktop host adapter. The Settings tree and owner actions also run in
//! the terminal; the desktop inspector supplies the scroll viewport.

use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::{ProcRow, SharedSession, ViewModel, borrow_session};
use taskmanager_nsh_surface::ui::settings::{SettingsLayout, settings};
use taskmanager_ui_contract::navigation::NavOrientation;

use super::{Frame, publish};

pub(super) fn settings_bar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    let frame = use_context::<Memo<Frame>>();
    let layout = SettingsLayout::Points(computed(move || {
        frame.map_or_else(
            || model.with(|vm| Frame::for_window(window(), vm, NavOrientation::default()).chrome()),
            |frame| frame.get().chrome(),
        )
    }));
    settings(
        computed(move || model.with(|vm| vm.settings.clone())),
        layout,
        move |action| {
            action.apply(&mut borrow_session(&session));
            publish(&session, model, rows, search);
        },
    )
}
