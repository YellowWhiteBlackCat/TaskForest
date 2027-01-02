//! Terminal host adapters for the shared parity workbench, file-occupation
//! and port-browser inspectors. Geometry and input stay here; facts, typed
//! states and actions belong to the shared NSH surface.

use nsh_core::prelude::*;
use taskmanager_nsh_surface::ui::file_occupation::{FileOccupationLayout, file_occupation_panel};
use taskmanager_nsh_surface::ui::port_browser::{PortBrowserLayout, port_browser_panel};
use taskmanager_nsh_surface::ui::workbench::{WorkbenchLayout, workbench_panel};

use super::Controls;

pub(super) fn panel_or_fallback(controls: Controls, height: Points) -> impl IntoElement {
    let model = controls.model;
    let workbench_controls = controls.clone();
    let file_occupation_controls = controls.clone();
    let port_browser_controls = controls.clone();
    let fallback = controls;
    when(
        move || model.with(|vm| vm.workbench.is_some()),
        move || {
            scroll()
                .min_h_0()
                .flex_1()
                .child(workbench(workbench_controls.clone(), height))
        },
    )
    .otherwise(move || {
        let file_occupation_controls = file_occupation_controls.clone();
        let port_browser_controls = port_browser_controls.clone();
        let fallback = fallback.clone();
        when(
            move || model.with(|vm| vm.file_occupation.is_some()),
            move || {
                scroll()
                    .min_h_0()
                    .flex_1()
                    .child(file_occupation(file_occupation_controls.clone(), height))
            },
        )
        .otherwise(move || {
            let port_browser_controls = port_browser_controls.clone();
            let fallback = fallback.clone();
            when(
                move || model.with(|vm| vm.port_browser.is_some()),
                move || {
                    scroll()
                        .min_h_0()
                        .flex_1()
                        .child(port_browser(port_browser_controls.clone(), height))
                },
            )
            .otherwise(move || super::editor_or_body(fallback.clone(), height))
        })
    })
}

pub(super) fn workbench(controls: Controls, height: Points) -> impl IntoElement {
    let model = controls.model;
    let grid = controls.grid;
    let actions = controls.clone();
    workbench_panel(
        computed(move || model.with(|vm| vm.workbench.clone())),
        WorkbenchLayout::Cells {
            columns: computed(move || grid.get().width),
            height,
        },
        move |action| actions.apply(|session| session.workbench_action(action)),
    )
}

pub(super) fn file_occupation(controls: Controls, height: Points) -> impl IntoElement {
    let model = controls.model;
    let grid = controls.grid;
    let actions = controls.clone();
    file_occupation_panel(
        computed(move || model.with(|vm| vm.file_occupation.clone())),
        FileOccupationLayout::Cells {
            columns: computed(move || grid.get().width),
            height,
        },
        move |action| actions.apply(|session| session.file_occupation_action(action)),
    )
}

pub(super) fn port_browser(controls: Controls, height: Points) -> impl IntoElement {
    let model = controls.model;
    let grid = controls.grid;
    let actions = controls.clone();
    port_browser_panel(
        computed(move || model.with(|vm| vm.port_browser.clone())),
        PortBrowserLayout::Cells {
            columns: computed(move || grid.get().width),
            height,
        },
        move |action| actions.apply(|session| session.port_browser_action(action)),
    )
}
