//! GPUI's desktop keymap runs before a focused editor or control. An
//! editor never bubbles raw keys. Register shortcuts at the window and
//! leave its normal text edits, focus traversal and IME to the platform.

use super::ShellUi;
use nsh_core::element::KeyEvent;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use taskmanager_application::AppAction;
use taskmanager_nsh_surface::bridge::{GlobalAction, PageKind, ProcessView, Session, ViewModel};
use taskmanager_nsh_surface::ui::global::{GlobalHost, shortcuts};
use taskmanager_nsh_surface::ui::search::search_label;

impl ShellUi {
    pub(super) fn bind_shortcuts(&self) {
        let ui = self.clone();
        // Each change disposes the previous scoped bindings. Don't even
        // consume Escape during composition: the IME owns that transition.
        let blocked = computed(move || ui.model.with(|vm| vm.overlay.is_some() || vm.has_panel()));
        let tree_view = computed(move || ui.model.with(|vm| vm.process_view == ProcessView::Tree));
        let replay_available =
            computed(move || ui.model.with(|vm| vm.performance_replay.can_open()));
        let keys = shortcuts(GlobalHost::Desktop);
        let available = computed(move || {
            let tool_menu = ui.tools.get();
            let page = ui.page.get();
            let search_editing = ui.editing.get();
            ui.model.with(|vm| {
                keys.iter()
                    .copied()
                    .filter(|key| {
                        vm.shortcut_allowed(key.action)
                            && (!search_editing || key.while_editing)
                            && (key.action != GlobalAction::Search
                                || (!tool_menu && search_label(page).is_some()))
                    })
                    .collect::<Vec<_>>()
            })
        });
        effect(move || {
            if ui.composing.get() {
                return;
            }
            let global = KeyOptions {
                when: When::Always,
                ..Default::default()
            };
            let close = ui.clone();
            on_key_with("escape", global, move |_| close.escape());
            for key in available.get() {
                let action = ui.clone();
                on_key_with(
                    key.stroke,
                    KeyOptions {
                        when: if key.while_editing {
                            When::Always
                        } else {
                            When::NotEditing
                        },
                        ..Default::default()
                    },
                    move |_| {
                        if key.while_editing || !action.editing.get_untracked() {
                            action.run_global(key.action);
                        }
                    },
                );
            }
            if blocked.get() || ui.tools.get() {
                return;
            }
            // A new window may have no focused NSH node yet. Bind the
            // table's keys even then. Enter yields to a focused button.
            let current = ui.page.get();
            if current == PageKind::Performance && replay_available.get() {
                for key in ["r", "w"] {
                    let replay = ui.clone();
                    on_key_with(
                        key,
                        KeyOptions {
                            when: When::NotEditing,
                            ..Default::default()
                        },
                        move |_| {
                            replay.dispatch(|session| {
                                session.handle_key(key, false, false, false, false)
                            })
                        },
                    );
                }
            }
            if matches!(
                current,
                PageKind::Applications | PageKind::Services | PageKind::Startup | PageKind::Users
            ) {
                for key in [
                    "ArrowUp",
                    "ArrowDown",
                    "PageUp",
                    "PageDown",
                    "Home",
                    "End",
                    "Delete",
                    "Enter",
                ] {
                    if current != PageKind::Applications && matches!(key, "Enter" | "Delete") {
                        continue;
                    }
                    let table = ui.clone();
                    let options = KeyOptions {
                        when: When::NotEditing,
                        repeat: !matches!(key, "Enter" | "Delete"),
                        ..Default::default()
                    };
                    on_key_with(key, options, move |_| {
                        table.dispatch(|session| {
                            session.handle_key(key, false, false, false, false)
                        });
                    });
                }
            }
            if current == PageKind::Applications {
                if tree_view.get() {
                    for (stroke, key) in [
                        ("left", "ArrowLeft"),
                        ("right", "ArrowRight"),
                        ("space", " "),
                    ] {
                        let tree = ui.clone();
                        on_key_with(
                            stroke,
                            KeyOptions {
                                when: When::NotEditing,
                                ..Default::default()
                            },
                            move |_| {
                                tree.dispatch(|session| {
                                    session.handle_key(key, false, false, false, false)
                                })
                            },
                        );
                    }
                }
                let menu = ui.clone();
                on_key_with(
                    "shift+f10",
                    KeyOptions {
                        when: When::NotEditing,
                        ..Default::default()
                    },
                    move |_| menu.toggle_process_menu(),
                );
                for (stroke, key) in [("shift+up", "ArrowUp"), ("shift+down", "ArrowDown")] {
                    let table = ui.clone();
                    on_key_with(
                        stroke,
                        KeyOptions {
                            when: When::NotEditing,
                            repeat: true,
                            ..Default::default()
                        },
                        move |_| {
                            table.dispatch(|session| {
                                session.handle_key(key, false, false, true, false)
                            })
                        },
                    );
                }
            }
        });
    }

    pub(super) fn run_global(&self, action: GlobalAction) {
        if self.composing.get_untracked()
            || !self.model.with_untracked(|vm| vm.shortcut_allowed(action))
        {
            return;
        }
        match action {
            GlobalAction::Refresh => self.refresh(),
            GlobalAction::Search => self.search_field.focus(),
            _ => {
                self.reset_transients();
                self.dispatch(|session| session.global_action(action));
            }
        }
    }

    pub(super) fn select_page(&self, action: AppAction) {
        if self
            .model
            .with_untracked(|vm| vm.overlay.is_some() || vm.has_panel())
        {
            return;
        }
        self.reset_transients();
        self.dispatch(|session| session.act(action));
    }

    fn escape(&self) {
        if self.composing.get_untracked() {
            return;
        }
        if self.model.with_untracked(|vm| vm.overlay.is_some()) {
            self.dispatch(Session::dismiss_overlay);
        } else if self.model.with_untracked(ViewModel::has_panel) {
            self.dispatch(Session::dismiss_panel);
        } else if self.tools.get_untracked() {
            self.tools.set(false);
        } else if self.editing.get_untracked() {
            self.search_field.blur();
            self.editing.set(false);
            self.dispatch(Session::finish_search);
        } else if self
            .model
            .with_untracked(|vm| vm.performance_replay.is_replay())
        {
            self.dispatch(|session| session.handle_key("Escape", false, false, false, false));
        } else if self.expanded.get_untracked() {
            if self.page.get_untracked() == PageKind::Applications {
                self.toggle_process_menu();
            } else {
                self.expanded.set(false);
            }
        } else {
            self.dispatch(|session| session.handle_key("Escape", false, false, false, false));
        }
    }

    pub(super) fn key_down(&self, event: &KeyEvent) {
        if event.default_prevented || self.composing.get_untracked() {
            return;
        }
        if event.key == "Escape" {
            self.escape();
            return;
        }
        let modifiers = &event.modifiers;
        // A non-US layout can produce the literal question mark without
        // the US slash key. A focused editor keeps that character.
        if event.key == "?" {
            if !event.repeat
                && !self.editing.get_untracked()
                && !(modifiers.ctrl || modifiers.alt || modifiers.cmd || modifiers.alt_graph)
            {
                self.run_global(GlobalAction::Help);
            }
            return;
        }
        // Never route keys from panels, a draft, or an editor to live
        // controls. A focused button's activation must not double as a
        // command on the process row behind it.
        if self
            .model
            .with_untracked(|vm| vm.overlay.is_some() || vm.has_panel())
            || self.tools.get_untracked()
            || self.editing.get_untracked()
            || matches!(event.key.as_ref(), "Enter" | " " | "Tab")
        {
            return;
        }
        self.dispatch(|session| {
            session.handle_key(
                &event.key,
                modifiers.ctrl,
                modifiers.alt,
                modifiers.shift,
                modifiers.cmd,
            );
        });
    }
}
