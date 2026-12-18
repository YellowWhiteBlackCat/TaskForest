//! Pure keyboard-lookup helpers for the terminal control lane.

use nsh_core::element::KeyOptions;
use nsh_core::keymap::{OverFocused, When};
use taskmanager_nsh_surface::bridge::{GlobalAction, PageKind, ServiceFilter, Session, ViewModel};
use taskmanager_nsh_surface::ui::global::Shortcut;
use taskmanager_nsh_surface::ui::performance::directory_usage::{
    DirectoryUsageAction, DirectoryUsageRow,
};
use taskmanager_shell::{ProcessStatusFilter, StartupStatusFilter};

pub(super) fn directory_action_for_key(
    rows: &[DirectoryUsageRow],
    cursor: Option<&str>,
) -> Option<DirectoryUsageAction> {
    rows.iter()
        .find(|row| cursor.is_none_or(|key| row.key() == key))
        .or_else(|| rows.first())
        .map(DirectoryUsageRow::action)
}

#[cfg(test)]
#[path = "../../../tests/headless/terminal_control_lookup_tests.rs"]
mod tests;

pub(super) fn types_search_character(binding: Shortcut) -> bool {
    matches!(binding.action, GlobalAction::Help | GlobalAction::Columns) && !binding.while_editing
}

pub(super) fn shortcut() -> KeyOptions {
    KeyOptions {
        when: When::NotEditing,
        over_focused: OverFocused::Always,
        ..KeyOptions::default()
    }
}

pub(super) fn shell_motion(key: &str) -> Option<&'static str> {
    Some(match key {
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        _ => return None,
    })
}

pub(super) fn filter(session: &mut Session, model: &ViewModel) {
    match model.page {
        PageKind::Applications => session.set_process_status_filter(next(
            &ProcessStatusFilter::ALL,
            &model.proc_status_filter,
            ProcessStatusFilter::key,
        )),
        PageKind::Services => {
            session.set_service_filter(next(
                &ServiceFilter::ALL,
                &model.service_filter,
                ServiceFilter::id_str,
            ));
        }
        PageKind::Startup => {
            session.set_startup_filter(next(
                &StartupStatusFilter::ALL,
                &model.startup_filter,
                StartupStatusFilter::key,
            ));
        }
        _ => {}
    }
}

fn next<T: Copy + Default>(values: &[T], current: &str, token: fn(T) -> &'static str) -> T {
    let at = values
        .iter()
        .position(|v| token(*v) == current)
        .map_or(0, |at| at + 1);
    values.get(at).copied().unwrap_or_default()
}
