//! Review the available action for a selected inventory owner in the
//! footer. Enter only requests the shell's separate confirmation dialog.

use taskforest_core::core::services::ServiceAction;
use taskforest_core::core::session::SessionControlAction;
use taskmanager_application::i18n::{service_action_label, session_control_action_label};
use taskmanager_nsh_surface::bridge::{PageKind, Session, ViewModel};
use taskmanager_shell::InventoryRowId;
use unicode_width::UnicodeWidthStr;

use super::{Controls, Frame, Grid, inventory};

#[derive(Clone, Copy)]
enum Action {
    Service(ServiceAction),
    User(SessionControlAction),
}

impl Action {
    fn choices(page: PageKind) -> &'static [Self] {
        match page {
            PageKind::Services => &[
                Self::Service(ServiceAction::Start),
                Self::Service(ServiceAction::Stop),
                Self::Service(ServiceAction::Restart),
                Self::Service(ServiceAction::Enable),
                Self::Service(ServiceAction::Disable),
            ],
            PageKind::Users => &[
                Self::User(SessionControlAction::Lock),
                Self::User(SessionControlAction::Disconnect),
            ],
            _ => &[],
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Service(action) => service_action_label(action),
            Self::User(action) => session_control_action_label(action),
        }
    }

    fn request(self, session: &mut Session) {
        match self {
            Self::Service(action) => session.request_service_control(action),
            Self::User(action) => session.request_session_control(action),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Menu {
    owner: InventoryRowId,
    at: usize,
}

impl Menu {
    pub(super) fn open(model: &ViewModel, frame: &Frame, grid: Grid) -> Option<Self> {
        let owner = inventory(model)
            .get(model.list_cursor)?
            .anchor
            .as_ref()?
            .id()
            .clone();
        let menu = Self { owner, at: 0 };
        menu.hint(model, frame, grid).map(|_| menu)
    }

    pub(super) fn current(&self, model: &ViewModel) -> bool {
        inventory(model)
            .get(model.list_cursor)
            .and_then(|row| row.anchor.as_ref())
            .is_some_and(|anchor| anchor.id() == &self.owner)
    }

    pub(super) fn hint(&self, model: &ViewModel, frame: &Frame, grid: Grid) -> Option<String> {
        if !grid.footer || !frame.focused() || !self.current(model) {
            return None;
        }
        let choices = Action::choices(model.page);
        let label = choices.get(self.at)?.label();
        let hint = format!(
            "← [{}/{} {label}] →  Enter · Esc",
            self.at + 1,
            choices.len()
        );
        (hint.width() <= usize::from(grid.width)).then_some(hint)
    }

    pub(super) fn handle(mut self, controls: &Controls, model: &ViewModel, key: &str) {
        let choices = Action::choices(model.page);
        let grid = controls.grid.get_untracked();
        if controls
            .frame
            .with_untracked(|f| self.hint(model, f, grid))
            .is_none()
        {
            controls.menu.set(None);
            return;
        }
        match key {
            "left" | "up" | "shift+tab" => self.at = (self.at + choices.len() - 1) % choices.len(),
            "right" | "down" | "tab" => self.at = (self.at + 1) % choices.len(),
            "escape" | "f9" => return controls.menu.set(None),
            "enter" => {
                controls.menu.set(None);
                if let Some(row) = inventory(model).get(model.list_cursor) {
                    controls.apply(|session| {
                        if session.select_list_item(model.page, model.list_cursor, row) {
                            choices[self.at].request(session);
                        }
                    });
                }
                return;
            }
            _ => return,
        }
        controls.menu.set(Some(self));
    }
}
