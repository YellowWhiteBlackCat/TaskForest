//! Keyboard and search-box input routing for the bridge session.
//!
//! Both entry points feed the shared shell routers; consumed pure
//! transitions are already applied by the shell before returning.

use taskmanager_application::{AppPage, KeyCode, Modifiers};
use taskmanager_shell::{SearchSlot, ShellKeyEvent, queue_effect};

use super::Session;

impl Session {
    /// Replace the active page-owned search query from the text widget.
    pub fn set_search(&mut self, text: &str) {
        if self.shell.page() == AppPage::Startup {
            // GPUI keeps the Startup query frontend-local (RootView state);
            // the shell owns no Startup search slot.
            self.startup_query = text.to_owned();
            return;
        }
        if !self.shell.search_active() {
            let slot = if self.shell.page() == AppPage::Services {
                SearchSlot::Services
            } else {
                SearchSlot::Applications
            };
            self.shell.open_search_for(slot);
        }
        match self.shell.search_slot() {
            SearchSlot::Applications => self.shell.set_query(text.to_owned()),
            SearchSlot::Services => self.shell.set_services_query(text.to_owned()),
        }
    }

    /// Route one normalized key transition through the shared shell
    /// keyboard entry points (the same router every frontend feeds).
    /// `key` is the platform's logical key name or single character.
    pub fn handle_key(&mut self, key: &str, ctrl: bool, alt: bool, shift: bool, platform: bool) {
        let modifiers = Modifiers::new(ctrl, alt, shift, platform);
        let shell_key = |code: KeyCode| ShellKeyEvent::new(code, modifiers);
        let dispatch = match key {
            "ArrowDown" => self.shell.handle_local_key(shell_key(KeyCode::ArrowDown)),
            "ArrowUp" => self.shell.handle_local_key(shell_key(KeyCode::ArrowUp)),
            "ArrowLeft" => self.shell.handle_local_key(shell_key(KeyCode::ArrowLeft)),
            "ArrowRight" => self.shell.handle_local_key(shell_key(KeyCode::ArrowRight)),
            "PageDown" => self.shell.handle_local_key(shell_key(KeyCode::PageDown)),
            "PageUp" => self.shell.handle_local_key(shell_key(KeyCode::PageUp)),
            "Home" => self.shell.handle_local_key(shell_key(KeyCode::Home)),
            "End" => self.shell.handle_local_key(shell_key(KeyCode::End)),
            "Enter" => self.shell.handle_local_key(shell_key(KeyCode::Enter)),
            "Escape" => self.shell.handle_local_key(shell_key(KeyCode::Escape)),
            "Tab" => self.shell.handle_local_key(shell_key(KeyCode::Tab)),
            "Delete" => self.shell.handle_local_key(shell_key(KeyCode::Delete)),
            "F1" => self.shell.handle_local_key(shell_key(KeyCode::F1)),
            "F5" => self.shell.handle_local_key(shell_key(KeyCode::F5)),
            "F9" => self.shell.handle_local_key(shell_key(KeyCode::F9)),
            " " => self.shell.handle_local_key(shell_key(KeyCode::Space)),
            _ => {
                let mut chars = key.chars();
                let (first, rest) = (chars.next(), chars.next());
                match (first, rest) {
                    (Some(character), None) => {
                        if ctrl || alt || platform {
                            match key_code_for(character) {
                                Some(code) => self.shell.handle_local_key(shell_key(code)),
                                None => return,
                            }
                        } else {
                            self.shell.handle_local_char(character, modifiers)
                        }
                    }
                    _ => return,
                }
            }
        };
        if let Some(effect) = dispatch.into_effect()
            && let Some(client) = self.platform.as_mut()
        {
            queue_effect(&mut self.shell, client, effect);
        }
    }
}

/// Map a chorded character onto the shared `KeyCode` vocabulary. Bare
/// characters never reach here — they take the char path in `handle_key`.
fn key_code_for(character: char) -> Option<KeyCode> {
    Some(match character {
        'a' | 'A' => KeyCode::A,
        'c' | 'C' => KeyCode::C,
        'f' | 'F' => KeyCode::F,
        '1' => KeyCode::Digit1,
        '2' => KeyCode::Digit2,
        '3' => KeyCode::Digit3,
        '4' => KeyCode::Digit4,
        '5' => KeyCode::Digit5,
        '6' => KeyCode::Digit6,
        '7' => KeyCode::Digit7,
        '8' => KeyCode::Digit8,
        _ => return None,
    })
}
