//! Device editor actions for the terminal control lane.

use nsh_core::element::on_key_with;
use nsh_core::prelude::{IntoElement, when};
use taskmanager_application::{AppAction, AppPage};
use taskmanager_nsh_surface::bridge::Session;
use taskmanager_nsh_surface::ui::sidebar_editor::SidebarEditorAction;

use super::super::Controls;
use super::shortcut;

impl Controls {
    pub(in crate::root) fn sidebar_editor_action(&self, action: SidebarEditorAction) {
        match action {
            SidebarEditorAction::Close => self.apply(Session::toggle_sidebar_edit),
            SidebarEditorAction::ToggleVisibility(key) => {
                self.apply(move |session| session.toggle_device_override(&key));
            }
            SidebarEditorAction::Move { key, up } => {
                self.apply(move |session| session.move_device(&key, up));
            }
            SidebarEditorAction::Select(key) => {
                let visible = self.model.with_untracked(|vm| {
                    vm.sidebar_devices
                        .iter()
                        .find(|device| device.key == key)
                        .is_some_and(|device| device.visible)
                });
                if !visible {
                    return;
                }
                self.offset.set(0);
                self.apply(move |session| {
                    session.close_settings();
                    session.act(AppAction::SelectPage(AppPage::Performance));
                    session.select_device(&key);
                    session.toggle_sidebar_edit();
                });
            }
        }
    }

    /// The shared device editor renders the rows and owns the actions; the
    /// cell host owns the row the keyboard is on. A cell toolbar has no
    /// pointer focus ring, and the panel that replaces the focused subtree
    /// leaves the keyboard without a target, so the host keeps the cursor and
    /// routes the editor's documented shortcuts (`↑↓`, `Space`, `←→`, `Enter`)
    /// to the shared actions.
    pub(in crate::root) fn sidebar_editor_bindings(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let controls = self.clone();
        when(
            move || model.with(|vm| vm.settings.is_some() && vm.sidebar_edit),
            move || {
                for key in ["up", "down", "left", "right", "enter", "space"] {
                    let controls = controls.clone();
                    let mut options = shortcut();
                    options.repeat = matches!(key, "up" | "down");
                    on_key_with(key, options, move |stroke| {
                        controls.sidebar_editor_key(stroke);
                    });
                }
            },
        )
    }

    fn sidebar_editor_key(&self, key: &str) {
        let model = self.model.get_untracked();
        if !(model.settings.is_some() && model.sidebar_edit) {
            return;
        }
        let rows: Vec<String> = model
            .sidebar_devices
            .iter()
            .map(|device| device.key.clone())
            .collect();
        if rows.is_empty() {
            return;
        }
        let current = self
            .sidebar_cursor
            .with_untracked(|cursor| cursor.clone())
            .and_then(|cursor| rows.iter().position(|row| *row == cursor))
            .unwrap_or(0);
        match key {
            "up" => {
                let next = current.saturating_sub(1);
                self.sidebar_cursor.set(Some(rows[next].clone()));
            }
            "down" => {
                let next = (current + 1).min(rows.len() - 1);
                self.sidebar_cursor.set(Some(rows[next].clone()));
            }
            "left" | "right" => {
                let target = rows[current].clone();
                let up = key == "left";
                self.sidebar_editor_action(SidebarEditorAction::Move { key: target, up });
            }
            "space" => {
                let target = rows[current].clone();
                self.sidebar_editor_action(SidebarEditorAction::ToggleVisibility(target));
            }
            "enter" => {
                let target = rows[current].clone();
                self.sidebar_editor_action(SidebarEditorAction::Select(target));
            }
            _ => {}
        }
    }
}
