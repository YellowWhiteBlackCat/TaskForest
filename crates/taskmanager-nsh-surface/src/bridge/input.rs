//! Keyboard, refresh and search-box routing for the bridge session.
//!
//! The input entry points feed the shared shell routers; consumed pure
//! transitions are already applied by the shell before returning.

use std::time::Instant;

use taskmanager_application::{
    AppAction, AppPage, ConfirmationKind, KeyCode, Modifiers, RefreshRequest,
};
use taskmanager_shell::app::search_input::SEARCH_QUERY_MAX;
use taskmanager_shell::presentation::gpu_engine_rows::GpuEngineRowsAction;
use taskmanager_shell::{SearchSlot, ShellKeyEvent, queue_effect};

use super::app_history::HistoryAction;
use super::performance_replay::PerformanceReplayAction;
use super::settings_axes;
use super::{GlobalAction, LocalBar, PageKind, ProcessView, Session, ViewModel};

impl ViewModel {
    /// Shared target for Refresh on either NSH host. Loading detailed
    /// inventory or health data is opt-in, never an all-providers refresh.
    #[must_use]
    pub fn refresh_request(&self) -> RefreshRequest {
        match self.page {
            PageKind::Applications => RefreshRequest::Processes,
            PageKind::Startup => RefreshRequest::Startup,
            PageKind::Services => RefreshRequest::Services,
            PageKind::Users => RefreshRequest::Sessions,
            PageKind::Performance if self.can_retry_first_frame() => RefreshRequest::Dashboard,
            PageKind::Performance => RefreshRequest::Telemetry,
            PageKind::System if self.system_section == "hardware" => {
                RefreshRequest::HardwareInventory
            }
            PageKind::System if self.system_section == "health" => RefreshRequest::Health,
            _ => RefreshRequest::Dashboard,
        }
    }
}

impl Session {
    /// Apply one shell action and queue its platform effect, if any.
    pub fn act(&mut self, action: AppAction) {
        if self.signal_review.is_some() || self.events.reviewing() {
            if action == AppAction::DismissOverlay {
                self.signal_review = None;
                let _ = self.events.cancel_review();
            }
            return;
        }
        // A programmatic command cannot bypass the same frozen review
        // that owns the NSH keymap. Match the kind before revalidating:
        // a delayed Service confirmation must not dismiss a Startup review.
        if let Some(kind) = self.shell.confirmation_kind()
            && !matches!(
                (kind, action),
                (_, AppAction::DismissOverlay)
                    | (ConfirmationKind::EndTask, AppAction::ConfirmEndTask)
                    | (
                        ConfirmationKind::ServiceControl,
                        AppAction::ConfirmServiceControl
                    )
            )
        {
            return;
        }
        if action == AppAction::ConfirmServiceControl && !self.inventory_confirmation_current() {
            self.dismiss_overlay();
            return;
        }
        if matches!(
            action,
            AppAction::SelectPage(_)
                | AppAction::FocusSearch
                | AppAction::MoveFocus(_)
                | AppAction::MoveSelection(_)
                | AppAction::Refresh(_)
        ) && !self.base_page_owns_input()
        {
            return;
        }
        if !self.accepts_process_command(action) {
            return;
        }
        if action == AppAction::OpenAlerts {
            self.open_alerts();
        }
        if action == AppAction::OpenContainers {
            self.open_containers();
        }
        if action == AppAction::OpenHealth {
            self.open_health();
        }
        if let AppAction::SelectPage(page) = action {
            let token = settings_axes::page_token(page);
            self.mutate_config(|config| config.last_page = token.to_owned());
        }
        let opening_properties =
            action == AppAction::OpenProperties && self.shell.process_properties_target().is_none();
        let before = self.shell.page();
        let effect = self.shell.apply_action(action);
        if opening_properties {
            self.process_properties_opened();
        }
        if before != self.shell.page() || matches!(action, AppAction::SelectPage(_)) {
            self.reset_table_cursor();
        }
        if let Some(effect) = effect
            && let Some(platform) = self.platform.as_mut()
        {
            queue_effect(&mut self.shell, platform, effect);
        }
        self.open_history_if_needed();
    }

    /// Queue a targeted refresh through the shared shell action (the
    /// source-notice retry affordance, GPUI `request_refresh` parity).
    pub fn request_refresh(&mut self, request: RefreshRequest) {
        // This is manual input. Owner completions and scheduled telemetry
        // still arrive through the ordinary drain without any modal gate.
        if !self.base_page_owns_input() {
            return;
        }
        if self.shell.page() == AppPage::AppHistory {
            self.history_action(HistoryAction::Refresh);
            return;
        }
        if self.shell.page() == AppPage::Performance && self.replay_is_presented() {
            self.performance_replay_action(PerformanceReplayAction::Refresh);
            return;
        }
        if matches!(request, RefreshRequest::Dashboard) && self.warmup_phase().is_some() {
            self.warmup_started = Instant::now();
        }
        self.act(AppAction::Refresh(request));
    }

    /// The last focused search slot is not necessarily the active page.
    pub(super) fn page_query(&self) -> &str {
        match self.shell.page() {
            AppPage::Applications => &self.shell.query,
            AppPage::Services => &self.shell.services_query,
            AppPage::Startup => &self.startup_query,
            AppPage::Performance | AppPage::System | AppPage::Users | AppPage::AppHistory => "",
        }
    }

    /// An active inspector or review owns the shell instead of the page.
    /// Reject older page commands and text before they change hidden state.
    pub(super) fn base_page_owns_input(&self) -> bool {
        self.local_bar == LocalBar::None
            && !self.confirmation_active()
            && self.shell.interaction_surface().is_none()
    }

    /// End text editing without discarding this page's filter.
    pub fn finish_search(&mut self) {
        self.shell.close_search();
    }

    /// Replace the active page-owned search query from the text widget.
    pub fn set_search(&mut self, text: &str) {
        if !self.base_page_owns_input() {
            return;
        }
        let slot = match self.shell.page() {
            AppPage::Applications => SearchSlot::Applications,
            AppPage::Services => SearchSlot::Services,
            AppPage::Startup => {
                // The shell owns no Startup search slot.
                let bounded: String = text.chars().take(SEARCH_QUERY_MAX).collect();
                if self.startup_query != bounded {
                    self.startup_query = bounded;
                    self.reset_list_cursor();
                }
                return;
            }
            AppPage::Performance | AppPage::System | AppPage::Users | AppPage::AppHistory => return,
        };
        if !self.shell.search_active() || self.shell.search_slot() != slot {
            self.shell.open_search_for(slot);
        }
        if text != self.page_query() {
            self.proc_action_feedback = None;
            match slot {
                SearchSlot::Applications => {
                    self.shell.set_query(text);
                    if self.process_view() == ProcessView::Tree {
                        self.reset_tree_cursor();
                    }
                }
                SearchSlot::Services => {
                    self.shell.set_services_query(text);
                    self.reset_list_cursor();
                }
            }
        }
    }

    /// Route one normalized key transition through the shared shell
    /// keyboard entry points (the same router every frontend feeds).
    /// `key` is the platform's logical key name or single character.
    pub fn handle_key(&mut self, key: &str, ctrl: bool, alt: bool, shift: bool, platform: bool) {
        let modifiers = Modifiers::new(ctrl, alt, shift, platform);
        if self.confirmation_active() {
            let plain_choice = !ctrl && !alt && !platform;
            match key {
                "Escape" if modifiers == Modifiers::NONE => self.dismiss_overlay(),
                "n" | "N" if plain_choice && self.shell.confirmation_kind().is_some() => {
                    self.dismiss_overlay();
                }
                "y" | "Y"
                    if plain_choice
                        && !self.events.reviewing()
                        && (self.signal_review.is_none() || modifiers == Modifiers::NONE) =>
                {
                    self.confirm_overlay();
                }
                _ => {}
            }
            return;
        }
        if !ctrl
            && !alt
            && !platform
            && ((key == "F1" && !shift) || (key == "?" && !self.shell.search_active()))
        {
            self.global_action(GlobalAction::Help);
            return;
        }
        if self.local_bar != LocalBar::None
            || (self.shell.interaction_surface().is_some() && key != "Escape")
        {
            return;
        }
        let old_page = self.shell.page();
        let old_sort = self.shell.process_sort;
        let old_cursor = self.shell.selected;
        let editing = self.shell.search_active() && self.shell.interaction_surface().is_none();
        let content = self.shell.interaction_surface().is_none()
            && !editing
            && !self.shell.help_open()
            && !self.shell.suggestions_open();
        let table = content && old_page == AppPage::Applications;
        if table && key == "s" && modifiers == Modifiers::NONE {
            return self.cycle_visible_process_sort();
        }
        if table && shift && !ctrl && !alt && !platform {
            let delta = match key {
                "ArrowUp" => -1,
                "ArrowDown" => 1,
                _ => 0,
            };
            if delta != 0 {
                return self.extend_process_selection_by(delta);
            }
        }
        if modifiers == Modifiers::NONE {
            if table && self.accepts_tree_keyboard() {
                match key {
                    "ArrowLeft" | "ArrowRight" => {
                        return self.navigate_process_branch(key == "ArrowRight");
                    }
                    "Enter" | " " => return self.activate_focused_process(),
                    "ArrowUp" | "ArrowDown" | "Home" | "End" | "PageUp" | "PageDown" => {
                        return self.navigate_process_tree(key, 0);
                    }
                    _ => {}
                }
            }
            if content && old_page == AppPage::Performance {
                let replay = self.replay_is_presented();
                let action = match key {
                    "r" if self.history.is_active() => Some(PerformanceReplayAction::Toggle),
                    "Escape" if replay => Some(PerformanceReplayAction::Toggle),
                    "w" if replay => Some(PerformanceReplayAction::CycleWindow),
                    "F5" if replay => Some(PerformanceReplayAction::Refresh),
                    _ => None,
                };
                if let Some(action) = action {
                    return self.performance_replay_action(action);
                }
                if replay && key == "g" {
                    return;
                }
            }
            match key {
                "ArrowUp" | "ArrowDown" | "Home" | "End" | "PageUp" | "PageDown"
                    if content
                        && matches!(
                            old_page,
                            AppPage::Services | AppPage::Startup | AppPage::Users
                        ) =>
                {
                    return self.move_inventory_cursor(key);
                }
                "Delete" if table => return self.request_end_task(),
                "Enter" if table => {
                    if self.focused_process().is_some() {
                        self.open_properties();
                    }
                    return;
                }
                "e" if content
                    && old_page == AppPage::Performance
                    && self
                        .selected_device
                        .as_deref()
                        .is_some_and(|key| key.starts_with("gpu:"))
                    && self.gpu_engine_rows_action() != GpuEngineRowsAction::None =>
                {
                    let _ = self.toggle_gpu_engine_rows();
                    return;
                }
                "g" if content
                    && old_page == AppPage::Performance
                    && self
                        .selected_device
                        .as_deref()
                        .is_some_and(|key| key.starts_with("gpu:")) =>
                {
                    let _ = self.cycle_gpu_chart_metric();
                    return;
                }
                "Backspace" | "Delete" if editing => {
                    if key == "Backspace" {
                        self.shell.pop_search_char();
                    } else {
                        self.shell.delete_search_char();
                    }
                    if old_page == AppPage::Services {
                        self.reset_list_cursor();
                    } else if old_page == AppPage::Applications
                        && self.process_view() == ProcessView::Tree
                    {
                        self.reset_tree_cursor();
                    }
                    return;
                }
                "ArrowLeft" if editing => return self.shell.move_search_cursor_left(),
                "ArrowRight" if editing => return self.shell.move_search_cursor_right(),
                "Home" if editing => return self.shell.move_search_cursor_home(),
                "End" if editing => return self.shell.move_search_cursor_end(),
                _ => {}
            }
        }
        let shell_key = |code: KeyCode| ShellKeyEvent::new(code, modifiers);
        let service_query =
            (editing && old_page == AppPage::Services).then(|| self.shell.services_query.clone());
        let tree_query = (editing
            && old_page == AppPage::Applications
            && self.process_view() == ProcessView::Tree)
            .then(|| self.shell.query.clone());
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
            "F5" => self.shell.handle_local_key(shell_key(KeyCode::F5)),
            "F9" => self.shell.handle_local_key(shell_key(KeyCode::F9)),
            " " if !editing => self.shell.handle_local_key(shell_key(KeyCode::Space)),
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
        let sort_changed = self.shell.process_sort != old_sort;
        if service_query.is_some_and(|old| old != self.shell.services_query) {
            self.reset_list_cursor();
        } else if tree_query.is_some_and(|old| old != self.shell.query) {
            self.reset_tree_cursor();
        } else if self.shell.page() != old_page || sort_changed {
            self.reset_table_cursor();
        } else if self.shell.selected != old_cursor {
            self.proc_action_feedback = None;
            self.reconcile_process_selection();
        }
        if sort_changed {
            self.persist_process_sort();
        }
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
        '9' => KeyCode::Digit9,
        '0' => KeyCode::Digit0,
        _ => return None,
    })
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_modal_routes_tests.rs"]
mod modal_routes_tests;

#[cfg(test)]
#[path = "../../tests/headless/bridge_inspector_input_tests.rs"]
mod inspector_input_tests;
