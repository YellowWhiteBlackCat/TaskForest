//! Keymap registration for the terminal root: local commands, shared page
//! shortcuts and the terminal-only navigation bindings.

use nsh_core::element::{ParentElement, on_key_with};
use nsh_core::keymap::{OverFocused, When};
use nsh_core::prelude::{IntoElement, computed, view, when};
use taskmanager_nsh_surface::bridge::PageKind;
use taskmanager_nsh_surface::ui::global::{GlobalHost, Shortcut, shortcuts};

use super::Controls;
use super::lookup::types_search_character;
use super::shortcut;

impl Controls {
    pub(in crate::root) fn bind(&self) {
        for binding in shortcuts(GlobalHost::Terminal) {
            if !types_search_character(binding) {
                self.bind_global(binding);
            }
        }
        for key in [
            "escape",
            "f4",
            "f3",
            "f6",
            "f9",
            "delete",
            "f",
            "g",
            "i",
            "w",
            "p",
            "l",
            "t",
            "e",
            "c",
            "b",
            "r",
            "s",
            "shift+s",
            "shift+up",
            "shift+down",
            "shift+f",
            "f7",
            "f8",
            "k",
            "m",
            "q",
            "1",
            "2",
            "3",
            "4",
            "5",
            "6",
            "7",
            "8",
            "[",
            "]",
        ] {
            let mut options = shortcut();
            options.repeat = matches!(key, "shift+up" | "shift+down");
            if key == "escape" {
                options.when = When::Always;
            }
            let controls = self.clone();
            on_key_with(key, options, move |key| controls.handle(key));
        }
    }

    // Typable shortcuts belong to the field while focus is handed off.
    // Non-character shortcuts such as F1 can remain global.
    pub(in crate::root) fn search_character_bindings(&self) -> impl IntoElement + use<> {
        let editing = self.editing;
        let controls = self.clone();
        when(
            move || !editing.get(),
            move || {
                for binding in shortcuts(GlobalHost::Terminal) {
                    if types_search_character(binding) {
                        controls.bind_global(binding);
                    }
                }
            },
        )
    }

    fn bind_global(&self, binding: Shortcut) {
        let controls = self.clone();
        let mut options = shortcut();
        if binding.while_editing {
            options.when = When::Always;
        }
        on_key_with(binding.stroke, options, move |_| {
            controls.global_key(binding)
        });
    }

    pub(in crate::root) fn navigation_bindings(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let eligible = computed(move || {
            model.with(|vm| {
                vm.settings.is_none()
                    && vm.affinity.is_none()
                    && vm.global_panel().is_none()
                    && vm.event_center.is_none()
                    && vm.column_toggles.is_none()
                    && vm.saved_views.is_none()
                    && vm.workbench.is_none()
                    && vm.file_occupation.is_none()
                    && vm.port_browser.is_none()
            })
        });
        let ordinary = computed(move || {
            eligible.get()
                && model.with(|vm| {
                    vm.service_details.is_none()
                        && vm.smart_details.is_none()
                        && vm.page != PageKind::System
                        && (vm.page != PageKind::Performance || !vm.performance_replay.is_replay())
                })
        });
        let system = computed(move || {
            eligible.get()
                && model.with(|vm| {
                    vm.service_details.is_none()
                        && vm.smart_details.is_none()
                        && vm.page == PageKind::System
                })
        });
        let controls = self.clone();
        let system_controls = controls.clone();
        let ordinary_controls = controls.clone();
        view()
            .child(when(eligible, move || {
                controls.bind_navigation(&["up", "down", "home", "end", "pageup", "pagedown"]);
            }))
            .child(when(ordinary, move || {
                ordinary_controls.bind_navigation(&["left", "right", "tab", "shift+tab", "enter"]);
            }))
            .child(when(system, move || {
                system_controls.bind_system_navigation();
            }))
    }

    fn bind_navigation(&self, keys: &[&'static str]) {
        for &key in keys {
            let mut options = shortcut();
            options.repeat = matches!(key, "up" | "down" | "pageup" | "pagedown");
            let controls = self.clone();
            on_key_with(key, options, move |key| controls.handle(key));
        }
    }

    fn bind_system_navigation(&self) {
        for key in ["tab", "shift+tab", "enter"] {
            let controls = self.clone();
            let mut options = shortcut();
            if key == "enter" {
                options.over_focused = OverFocused::Never;
            }
            on_key_with(key, options, move |key| controls.system_navigation_key(key));
        }
    }
}
