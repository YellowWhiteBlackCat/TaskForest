//! Exhaustive per-command binding declaration for both NSH products.
//!
//! [`taskmanager_ui_contract::keybindings`] owns the anti-drift matrix; this
//! module supplies the one declaration per frontend shape so the contract is
//! actually checked instead of sitting unused. Page and global strokes are
//! resolved from [`super::keys::shortcuts`] (the same table that registers
//! host keymaps), while table and contextual strokes name the host dialect
//! that its keyboard handler binds. Nothing here registers a keystroke.

#[cfg_attr(not(test), allow(dead_code))]
use taskmanager_application::AppPage;
use taskmanager_application::CommandId;
#[cfg_attr(not(test), allow(dead_code))]
use taskmanager_ui_contract::Binding;
use taskmanager_ui_contract::{BindingEntry, FrontendBindingDeclaration, FrontendShape};

use super::GlobalHost;
use super::keys::{contextual_rows, shortcuts};
use crate::bridge::GlobalAction;

/// The complete command-to-binding decision for one NSH product.
#[must_use]
pub fn binding_declaration(host: GlobalHost) -> FrontendBindingDeclaration {
    let frontend = match host {
        GlobalHost::Desktop => FrontendShape::Nsh,
        GlobalHost::Terminal => FrontendShape::Tui,
    };
    let rows = shortcuts(host);
    let contextual = contextual_rows(host);
    let global = |action: GlobalAction| {
        rows.iter()
            .find(|key| key.action == action)
            .map(|key| key.stroke)
    };
    let table = |desktop: &'static str, terminal: &'static str| match host {
        GlobalHost::Desktop => desktop,
        GlobalHost::Terminal => terminal,
    };
    let entries = CommandId::ALL
        .into_iter()
        .map(|command| {
            let token = match command {
                CommandId::ShowPerformance => Some("alt+1"),
                CommandId::ShowApplications => Some("alt+2"),
                CommandId::ShowServices => Some("alt+3"),
                CommandId::ShowSystem => Some("alt+4"),
                CommandId::ShowStartup => Some("alt+5"),
                CommandId::ShowUsers => Some("alt+6"),
                CommandId::ShowAppHistory => Some("alt+7"),
                CommandId::ShowAlerts => global(GlobalAction::Alerts),
                CommandId::ShowContainers => global(GlobalAction::Containers),
                CommandId::ShowHealth => global(GlobalAction::Health),
                CommandId::FocusSearch => global(GlobalAction::Search),
                CommandId::Refresh => global(GlobalAction::Refresh),
                CommandId::ShowSystemAbout => global(GlobalAction::SystemInformation),
                CommandId::EndTask => contextual.get(2).map(|row| row.0),
                CommandId::Dismiss => contextual.first().map(|row| row.0),
                CommandId::PageUp => Some(table("PageUp", "pageup")),
                CommandId::PageDown => Some(table("PageDown", "pagedown")),
                CommandId::ArrowDown => Some(table("ArrowDown", "down")),
                CommandId::ArrowUp => Some(table("ArrowUp", "up")),
                CommandId::MoveToFirst => Some(table("Home", "home")),
                CommandId::MoveToLast => Some(table("End", "end")),
                CommandId::OpenProperties | CommandId::Confirm => Some(table("Enter", "enter")),
                CommandId::TogglePause => match host {
                    GlobalHost::Terminal => Some("p"),
                    GlobalHost::Desktop => None,
                },
                // Toolkit focus traversal and frontend-owned shortcuts that
                // neither NSH shape binds as a command stroke.
                CommandId::FocusNext
                | CommandId::FocusPrevious
                | CommandId::ToggleSidebar
                | CommandId::CopySelectedRow => None,
            };
            match token {
                Some(token) => BindingEntry::bound(command, token),
                None => BindingEntry::unbound(command),
            }
        })
        .collect();
    FrontendBindingDeclaration { frontend, entries }
}

/// The commands whose stroke token must always come from the shared host
/// keymap table. Used by the binding tests to detect a declaration that
/// drifted from the keystrokes the host actually registers.
#[cfg_attr(not(test), allow(dead_code))]
#[must_use]
pub fn global_action_for(command: CommandId) -> Option<GlobalAction> {
    Some(match command {
        CommandId::ShowPerformance => GlobalAction::Page(AppPage::Performance),
        CommandId::ShowApplications => GlobalAction::Page(AppPage::Applications),
        CommandId::ShowServices => GlobalAction::Page(AppPage::Services),
        CommandId::ShowSystem => GlobalAction::Page(AppPage::System),
        CommandId::ShowStartup => GlobalAction::Page(AppPage::Startup),
        CommandId::ShowUsers => GlobalAction::Page(AppPage::Users),
        CommandId::ShowAppHistory => GlobalAction::Page(AppPage::AppHistory),
        CommandId::ShowAlerts => GlobalAction::Alerts,
        CommandId::ShowContainers => GlobalAction::Containers,
        CommandId::ShowHealth => GlobalAction::Health,
        CommandId::FocusSearch => GlobalAction::Search,
        CommandId::Refresh => GlobalAction::Refresh,
        CommandId::ShowSystemAbout => GlobalAction::SystemInformation,
        _ => return None,
    })
}

/// Whether a declared token names a real bound entry for this host.
#[cfg_attr(not(test), allow(dead_code))]
#[must_use]
pub fn is_wired(host: GlobalHost, command: CommandId, token: &str) -> bool {
    let Some(action) = global_action_for(command) else {
        return false;
    };
    shortcuts(host)
        .iter()
        .any(|key| key.action == action && key.stroke.eq_ignore_ascii_case(token))
}

/// The declared decision for `command`, for callers and gates.
#[cfg_attr(not(test), allow(dead_code))]
#[must_use]
pub fn declared_binding(decl: &FrontendBindingDeclaration, command: CommandId) -> Binding {
    decl.entries
        .iter()
        .find(|entry| entry.command == command)
        .map_or(Binding::Unbound, |entry| entry.binding)
}

#[cfg_attr(not(test), allow(dead_code))]
#[path = "../../../tests/headless/global_bindings_tests.rs"]
mod tests;
