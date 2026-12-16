//! Commands are bound to NSH's keymap, ahead of its default focus
//! navigation. A text input, confirmation or detail panel owns its keys
//! exclusively. No terminal handler submits an OS operation directly.

use nsh_core::element::{KeyOptions, PressEvent, desktop, on_key_with};
use nsh_core::keymap::{OverFocused, When};
use nsh_core::prelude::{IntoElement, when};
use taskmanager_application::system_timeline::{SystemHistoryWindow, SystemPageSection};
use taskmanager_application::{AppAction, AppPage};
use taskmanager_nsh_surface::bridge::{
    PageKind, ProcRow, ProcessPick, ProcessView, SYSTEM_SECTIONS, ServiceFilter,
    ServiceLogCopyFeedback, Session, SystemIntent, ViewModel, section_token,
};
use taskmanager_nsh_surface::ui::navigation::active_page;
use taskmanager_nsh_surface::ui::search::search_label;
use taskmanager_shell::{ProcessStatusFilter, StartupStatusFilter, page_help};

use taskmanager_nsh_surface::bridge::app_history::HistoryAction;

use super::menu::Menu;
use super::{Controls, Hit, active_device, inventory};

impl Controls {
    pub(super) fn bind(&self) {
        for page in page_help() {
            let controls = self.clone();
            on_key_with(page.shortcut, shortcut(), move |_| controls.goto(page.page));
        }
        for key in [
            "escape",
            "/",
            "ctrl+f",
            "f2",
            "f5",
            "f9",
            "delete",
            "f",
            "g",
            "w",
            "p",
            "l",
            "t",
            "e",
            "c",
            "b",
            "s",
            "shift+s",
            "shift+up",
            "shift+down",
            "m",
            "q",
        ] {
            let mut options = shortcut();
            options.repeat = matches!(
                key,
                "up" | "down" | "pageup" | "pagedown" | "shift+up" | "shift+down"
            );
            if key == "escape" {
                options.when = When::Always;
            }
            let controls = self.clone();
            on_key_with(key, options, move |key| controls.handle(key));
        }
    }

    pub(super) fn navigation_bindings(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let controls = self.clone();
        when(
            move || model.with(|vm| vm.settings.is_none() && vm.affinity.is_none()),
            move || {
                for key in [
                    "up",
                    "down",
                    "home",
                    "end",
                    "pageup",
                    "pagedown",
                    "left",
                    "right",
                    "tab",
                    "shift+tab",
                    "enter",
                ] {
                    let mut options = shortcut();
                    options.repeat = matches!(key, "up" | "down" | "pageup" | "pagedown");
                    let controls = controls.clone();
                    on_key_with(key, options, move |key| controls.handle(key));
                }
            },
        )
    }

    fn pick_blocked(&self, model: &ViewModel) -> bool {
        self.menu.get_untracked().is_some()
            || self.editing.get_untracked()
            || model.has_panel()
            || model.overlay.is_some()
    }

    pub(super) fn pick_process(&self, row: ProcRow, pick: ProcessPick, open: bool) {
        if self.model.with_untracked(|model| self.pick_blocked(model)) {
            return;
        }
        let mut accepted = false;
        self.apply(|session| accepted = session.activate_process_row(&row, pick, open));
        if accepted && pick == ProcessPick::Context {
            self.open_menu();
        }
    }

    pub(super) fn system_choice(&self, intent: SystemIntent) {
        if self
            .model
            .with_untracked(|model| model.page != PageKind::System || self.pick_blocked(model))
        {
            return;
        }
        if matches!(
            intent,
            SystemIntent::Section(_)
                | SystemIntent::Window(_)
                | SystemIntent::DashboardDestination(_)
        ) {
            self.offset.set(0);
        }
        self.apply(|session| session.system_intent(intent));
    }

    fn open_menu(&self) {
        let model = self.model.get_untracked();
        let grid = self.grid.get_untracked();
        self.menu.set(
            self.frame
                .with_untracked(|frame| Menu::open(&model, frame, grid)),
        );
    }

    pub(super) fn goto(&self, page: AppPage) {
        let model = self.model.get_untracked();
        if self.menu.get_untracked().is_some()
            || self.editing.get_untracked()
            || model.overlay.is_some()
            || model.has_panel()
        {
            return;
        }
        self.offset.set(0);
        self.apply(|session| session.act(AppAction::SelectPage(page)));
    }

    pub(super) fn begin_search(&self) {
        let model = self.model.get_untracked();
        if search_label(model.page).is_some()
            && self.menu.get_untracked().is_none()
            && self.grid.get_untracked().search_input
        {
            self.editing.set(true);
            self.apply(|session| session.set_search(&model.search_query));
        }
    }

    pub(super) fn edit(&self, value: &str) {
        if self.editing.get_untracked() {
            let cleaned = value.replace(char::is_control, "");
            self.apply(|session| session.set_search(&cleaned));
        }
    }

    pub(super) fn finish_search(&self, clear: bool) {
        self.editing.set(false);
        self.apply(|session| {
            if clear {
                session.set_search("");
            }
            session.finish_search();
        });
    }

    pub(super) fn pick(&self, hit: &Hit, event: &PressEvent) {
        let model = self.model.get_untracked();
        if self.pick_blocked(&model) {
            return;
        }
        self.offset.set(0);
        self.apply(|session| match hit {
            Hit::Device(key)
                if model.page == PageKind::Performance
                    && model
                        .sidebar_devices
                        .iter()
                        .any(|device| &device.key == key) =>
            {
                session.select_device(key);
            }
            Hit::List(page, at, ..) if Hit::at(&model, *at).as_ref() == Some(hit) => {
                if let Some(row) = inventory(&model).get(*at)
                    && session.select_list_item(model.page, *at, row)
                    && *at == model.list_cursor
                    && *page == AppPage::Services
                    && event.clicks == 2
                    && let Some(anchor) = &row.anchor
                {
                    session.open_service_details_for(anchor);
                }
            }
            _ => {}
        });
    }

    fn handle(&self, key: &str) {
        let model = self.model.get_untracked();
        if model.overlay.is_some() {
            if key == "escape" {
                self.apply(Session::dismiss_overlay);
            }
            return;
        }
        if self.editing.get_untracked() {
            if key == "escape" {
                self.finish_search(true);
            }
            return;
        }
        if key == "q" {
            desktop::quit();
            return;
        }
        if let Some(menu) = self.menu.get_untracked() {
            menu.handle(self, key);
            return;
        }
        if model.has_panel() {
            self.panel(&model, key);
            return;
        }
        if model.page == PageKind::AppHistory {
            let action = match key {
                "w" => Some(HistoryAction::CycleWindow),
                "f5" => Some(HistoryAction::Refresh),
                "pageup" => Some(HistoryAction::PreviousPage),
                "pagedown" => Some(HistoryAction::NextPage),
                _ => None,
            };
            if let Some(action) = action {
                self.apply(|session| session.history_action(action));
                return;
            }
        }
        match key {
            "f2" => self.apply(Session::open_settings),
            "b" if model.page == PageKind::Startup && model.startup_evidence.is_some() => {
                self.offset.set(0);
                self.apply(Session::open_startup_boot);
            }

            "w" if model.page == PageKind::System
                && model.system_section == section_token(SystemPageSection::Dashboard) =>
            {
                let windows = SystemHistoryWindow::ALL;
                let current = windows
                    .iter()
                    .position(|window| window.id() == model.dashboard_window);
                let next = current.map_or(0, |index| (index + 1) % windows.len());
                self.system_choice(SystemIntent::Window(windows[next]));
            }

            "left" | "right"
                if model.page == PageKind::Applications
                    && model.process_view == ProcessView::Tree =>
            {
                self.apply(|session| session.navigate_process_branch(key == "right"));
            }
            "t" if model.page == PageKind::Applications => self.apply(Session::toggle_process_view),
            "tab" | "right" => self.goto(adjacent_page(model.page, true)),
            "shift+tab" | "left" => self.goto(adjacent_page(model.page, false)),
            "/" | "ctrl+f" => self.begin_search(),
            "escape" if !model.search_query.is_empty() => self.finish_search(true),
            "up" | "down" | "home" | "end" | "pagedown" | "pageup" => self.navigate(&model, key),
            "enter" => self.open(&model),
            "f5" => self.apply(|session| session.request_refresh(model.refresh_request())),
            "f9" | "delete"
                if !self.grid.get_untracked().footer
                    || !self.frame.with_untracked(super::Frame::focused) => {}
            "delete" if model.page == PageKind::Applications => {
                self.apply(Session::request_end_task);
            }
            "f9" => self.open_menu(),
            "shift+up" | "shift+down" if model.page == PageKind::Applications => {
                let delta = if key == "shift+up" { -1 } else { 1 };
                self.apply(|session| session.extend_process_selection_by(delta));
            }
            "m" if model.page == PageKind::Applications => {
                self.apply(Session::toggle_focused_process_mark);
            }
            "s" | "shift+s" if matches!(model.page, PageKind::Startup | PageKind::Users) => {
                self.apply(|session| session.cycle_inventory_sort(key != "s"));
            }
            "s" | "shift+s" if model.page == PageKind::Services => {
                self.apply(|session| session.cycle_service_sort(key != "s"));
            }
            "s" | "shift+s" if model.page == PageKind::Applications => {
                let sort = if key == "s" { "s" } else { "S" };
                self.apply(|session| session.handle_key(sort, false, false, key != "s", false));
            }
            "g" if model.page == PageKind::Performance && model.gpu_metric.is_some() => {
                self.apply(|session| {
                    let _ = session.cycle_gpu_chart_metric();
                });
            }
            "f" => self.apply(|session| filter(session, &model)),
            _ => {}
        }
    }

    fn panel(&self, model: &ViewModel, key: &str) {
        match key {
            "escape" => {
                self.offset.set(0);
                self.apply(Session::dismiss_panel);
            }
            "up" | "down" | "home" | "end" | "pagedown" | "pageup" => self.scroll(key),
            _ if let Some(properties) = &model.properties => {
                let section = properties.section_selected;
                let selected = match key {
                    "left" | "shift+tab" => section.prev(),
                    "right" | "tab" => section.next(),
                    "f5" => return self.apply(Session::refresh_process_properties),
                    _ => return,
                };
                self.offset.set(0);
                self.apply(|session| session.select_process_details_section(selected));
            }
            _ if let Some(details) = &model.service_details => {
                let action = details
                    .logs
                    .controls
                    .iter()
                    .find(|control| control.enabled && control.action.key() == key);
                if let Some(control) = action {
                    let mut copied = None;
                    self.apply(|session| {
                        copied = session.service_log_action_for(&details.id, control.action);
                    });
                    if let Some(text) = copied {
                        let controls = self.clone();
                        let id = details.id.clone();
                        self.task(async move {
                            let feedback = if crate::clipboard::request(text).await {
                                ServiceLogCopyFeedback::Requested
                            } else {
                                ServiceLogCopyFeedback::Failed
                            };
                            controls
                                .apply(|session| session.finish_service_log_copy(&id, feedback));
                        });
                    }
                }
            }
            _ => {}
        }
    }

    fn open(&self, model: &ViewModel) {
        self.offset.set(0);
        match model.page {
            PageKind::Applications => self.apply(Session::activate_focused_process),
            PageKind::Services if model.list_cursor < model.services.len() => {
                self.apply(Session::open_service_details);
            }
            PageKind::Performance | PageKind::System => self.navigate(model, "down"),
            _ => {}
        }
    }

    fn navigate(&self, model: &ViewModel, key: &str) {
        if matches!(key, "pageup" | "pagedown")
            && matches!(model.page, PageKind::Performance | PageKind::System)
        {
            return self.scroll(key);
        }
        self.offset.set(0);
        let slots = self.frame.with_untracked(|f| f.list_rows.max(1));
        self.apply(|session| match model.page {
            PageKind::Applications if model.process_view == ProcessView::Tree => {
                if let Some(key) = shell_motion(key) {
                    session.navigate_process_tree(key, slots);
                }
            }
            PageKind::Applications if matches!(key, "pageup" | "pagedown") => {
                session.page_processes_by(key == "pagedown", slots);
            }
            PageKind::Applications => {
                let Some(key) = shell_motion(key) else { return };
                session.handle_key(key, false, false, false, false);
            }
            PageKind::System => {
                let current = SYSTEM_SECTIONS
                    .iter()
                    .position(|s| section_token(*s) == model.system_section)
                    .unwrap_or_default();
                let index = match key {
                    "up" => (current + SYSTEM_SECTIONS.len() - 1) % SYSTEM_SECTIONS.len(),
                    "down" => (current + 1) % SYSTEM_SECTIONS.len(),
                    _ => step(current, key, slots, SYSTEM_SECTIONS.len()),
                };
                session.system_intent(SystemIntent::Section(SYSTEM_SECTIONS[index]));
            }
            PageKind::Performance => {
                let rows = &model.sidebar_devices;
                let current = rows
                    .iter()
                    .position(|row| Some(row.key.as_str()) == active_device(model));
                let index = current.map_or(0, |at| step(at, key, slots, rows.len()));
                if let Some(device) = rows.get(index) {
                    session.select_device(&device.key);
                }
            }
            PageKind::Startup | PageKind::Users | PageKind::Services => {
                if let Some(key) = shell_motion(key) {
                    session.navigate_inventory(key, slots);
                }
            }
            PageKind::AppHistory | PageKind::Other => {}
        });
    }

    fn scroll(&self, key: &str) {
        let (at, slots) = self
            .frame
            .with_untracked(|f| (f.offset, f.document_rows.max(1)));
        self.offset.set(step(at, key, slots, usize::MAX));
    }
}

pub(super) fn shortcut() -> KeyOptions {
    KeyOptions {
        when: When::NotEditing,
        over_focused: OverFocused::Always,
        ..KeyOptions::default()
    }
}

fn shell_motion(key: &str) -> Option<&'static str> {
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

fn step(at: usize, key: &str, page: usize, len: usize) -> usize {
    let last = len.saturating_sub(1);
    if at >= len {
        return if key == "end" { last } else { 0 };
    }
    match key {
        "up" => at.saturating_sub(1),
        "down" => at.saturating_add(1),
        "home" => 0,
        "end" => last,
        "pageup" => at.saturating_sub(page),
        "pagedown" => at.saturating_add(page),
        _ => at,
    }
    .min(last)
}

fn adjacent_page(page: PageKind, next: bool) -> AppPage {
    let pages = AppPage::ALL;
    let current = pages
        .iter()
        .position(|p| Some(*p) == active_page(page))
        .unwrap_or_default();
    let delta = if next { 1 } else { pages.len() - 1 };
    pages[(current + delta) % pages.len()]
}

fn filter(session: &mut Session, model: &ViewModel) {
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
