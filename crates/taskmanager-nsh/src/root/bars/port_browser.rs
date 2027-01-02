//! Desktop host adapter for the shared port/connection browser workflow
//! inspector.

use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::{
    PortBrowserAction, ProcRow, SharedSession, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::ui::port_browser::{PortBrowserLayout, port_browser_panel};

use super::publish;

pub(crate) fn port_browser_bar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    port_browser_panel(
        computed(move || model.with(|vm| vm.port_browser.clone())),
        PortBrowserLayout::Points,
        move |action: PortBrowserAction| {
            borrow_session(&session).port_browser_action(action);
            publish(&session, model, rows, search);
        },
    )
}
