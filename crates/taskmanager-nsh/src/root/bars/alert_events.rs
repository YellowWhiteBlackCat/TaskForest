//! GPUI point geometry and shared Event Center publication.

use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::{ProcRow, SharedSession, ViewModel, borrow_session};
use taskmanager_nsh_surface::ui::events::{EventLayout, event_center};
use taskmanager_ui_contract::navigation::NavOrientation;

use super::publish;
use crate::root::Frame;

pub(crate) fn alert_events_bar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    let frame = use_context::<Memo<Frame>>();
    let layout = EventLayout::Points(computed(move || {
        frame.map_or_else(
            || model.with(|vm| Frame::for_window(window(), vm, NavOrientation::default()).chrome()),
            |frame| frame.get().chrome(),
        )
    }));
    event_center(
        computed(move || model.with(|vm| vm.event_center.clone())),
        layout,
        move |intent| {
            borrow_session(&session).event_center_action(intent);
            publish(&session, model, rows, search);
        },
    )
}
