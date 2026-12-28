//! Commands are bound to NSH's keymap, ahead of its default focus
//! navigation. A text input, confirmation or detail panel owns its keys
//! exclusively. No terminal handler submits an OS operation directly.

mod lookup;
mod navigation;
mod sidebar;

use lookup::{directory_action_for_key, filter, types_search_character};
use nsh_core::element::{KeyOptions, ParentElement, PressEvent, desktop, on_key_with};
use nsh_core::keymap::{OverFocused, When};
use nsh_core::prelude::{IntoElement, computed, view, when};
use taskmanager_application::system_timeline::{SystemHistoryWindow, SystemPageSection};
use taskmanager_application::{AppPage, ProcessDetailsSection, ProcessInsightFacet};
use taskmanager_nsh_surface::bridge::performance_replay::PerformanceReplayAction;
use taskmanager_nsh_surface::bridge::{
    GlobalAction, InsightDirection, PageKind, ProcRow, ProcessPick, ProcessProperties, ProcessView,
    PropertiesAction, PropertiesLease, ServiceDetailsLease, ServiceLogAction,
    ServiceLogCopyFeedback, Session, SmartAction, SystemIntent, SystemPlan, ViewModel,
    section_token,
};
use taskmanager_nsh_surface::ui::global::{GlobalHost, Shortcut, shortcuts};
use taskmanager_nsh_surface::ui::performance::directory_usage::{
    DirectoryUsageAction, directory_usage_rows,
};
use taskmanager_nsh_surface::ui::search::search_label;

use taskmanager_nsh_surface::bridge::app_history::HistoryAction;

use super::history::history_window_for_key;
use super::menu::Menu;
use super::navigation::{adjacent_page, step};
use super::{Controls, Hit, active_device, inventory};

impl Controls {
    pub(super) fn bind(&self) {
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
    pub(super) fn search_character_bindings(&self) -> impl IntoElement + use<> {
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

    pub(super) fn navigation_bindings(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let eligible = computed(move || {
            model.with(|vm| {
                vm.settings.is_none()
                    && vm.affinity.is_none()
                    && vm.global_panel().is_none()
                    && vm.event_center.is_none()
                    && vm.column_toggles.is_none()
                    && vm.saved_views.is_none()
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

    fn system_navigation_key(&self, key: &str) {
        let choices = self
            .model
            .with_untracked(|model| SystemPlan::build(model).choices());
        if choices.is_empty() {
            return;
        }
        if key == "enter" {
            let Some(cursor) = self.system_cursor.get_untracked() else {
                let model = self.model.with_untracked(|model| model.clone());
                self.open(&model);
                return;
            };
            if let Some(choice) = choices.into_iter().find(|choice| choice.id == cursor) {
                self.system_choice(choice.intent);
            }
            return;
        }
        let current = self
            .system_cursor
            .get_untracked()
            .and_then(|cursor| choices.iter().position(|choice| choice.id == cursor));
        let next = match (key, current) {
            ("shift+tab", None) => choices.len() - 1,
            ("shift+tab", Some(index)) => index.checked_sub(1).unwrap_or(choices.len() - 1),
            (_, None) => 0,
            (_, Some(index)) => (index + 1) % choices.len(),
        };
        self.system_cursor.set(Some(choices[next].id.clone()));
    }

    fn global_key(&self, binding: Shortcut) {
        if self.menu.get_untracked().is_some()
            || self.model.with_untracked(|vm| vm.overlay.is_some())
            || self.editing.get_untracked() && !binding.while_editing
            || self.saved_views_key(binding.stroke)
        {
            return;
        }
        let action = binding.action;
        match action {
            GlobalAction::Page(page) => self.goto(page),
            GlobalAction::Search => self.begin_search(),
            GlobalAction::Refresh => self.handle("f5"),
            GlobalAction::Help => {
                if self.editing.get_untracked() {
                    self.finish_search(false);
                }
                self.global_choice(action);
            }
            _ if !self.editing.get_untracked() => self.global_choice(action),
            _ => {}
        }
    }

    pub(super) fn global_choice(&self, action: GlobalAction) {
        if self.menu.get_untracked().is_some()
            || self.model.with_untracked(|vm| !vm.shortcut_allowed(action))
            || matches!(action, GlobalAction::RunTask | GlobalAction::Repository)
        {
            return;
        }
        self.offset.set(0);
        self.apply(|session| session.global_action(action));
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
            &intent,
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
        if !self.editing.get_untracked() {
            self.global_choice(GlobalAction::Page(page));
        }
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
        if key == "q" && !super::saved_views::accepts_text(&model) {
            desktop::quit();
            return;
        }
        if let Some(menu) = self.menu.get_untracked() {
            menu.handle(self, key);
            return;
        }
        if self.route_saved_views(&model, key) {
            return;
        }
        if key == "f3" && model.settings.is_some() {
            self.apply(Session::toggle_sidebar_edit);
            return;
        }
        if model.has_panel() {
            self.panel(&model, key);
            return;
        }
        if model.page == PageKind::Performance
            && (key == "r" || model.performance_replay.is_replay())
        {
            self.replay_key(key);
            return;
        }
        if model.page == PageKind::Performance
            && matches!(key, "up" | "down" | "home" | "end")
            && self.directory_cursor.get_untracked().is_some()
            && self.move_directory_cursor(&model, key)
        {
            return;
        }
        // The terminal has no pointer hover. On the CPU headline, the bare
        // horizontal keys therefore move the shared sample cursor instead of
        // changing the selected sidebar device. Other devices keep the
        // existing left/right page navigation semantics.
        if model.page == PageKind::Performance
            && active_device(&model) == Some("cpu")
            && matches!(key, "left" | "right")
        {
            let cursor = self.chart_cursor.get_untracked();
            self.chart_cursor
                .set(cursor.step(model.cpu_series.len(), key == "left"));
            return;
        }
        if super::performance::select_digit(self, &model, key)
            || super::system::select_history_digit(self, &model, key)
        {
            return;
        }
        // Match the desktop Performance action bar's short SMART test.
        // The shared session revalidates the selected disk and only arms a
        // generation-bound confirmation; the provider is never called here.
        if key == "t" && model.page == PageKind::Performance && model.smart_entry.is_some() {
            self.apply(Session::request_smart_test);
            return;
        }
        if model.page == PageKind::AppHistory {
            let action = match key {
                "w" => Some(HistoryAction::CycleWindow),
                "f" | "f5" => Some(HistoryAction::Refresh),
                "pageup" => Some(HistoryAction::PreviousPage),
                "pagedown" => Some(HistoryAction::NextPage),
                _ => history_window_for_key(key).map(HistoryAction::SelectWindow),
            };
            if let Some(action) = action {
                self.apply(|session| session.history_action(action));
                return;
            }
        }
        match key {
            "b" if model.page == PageKind::Startup && model.startup_evidence.is_some() => {
                self.offset.set(0);
                self.apply(Session::open_startup_boot);
            }

            "c" if model.page == PageKind::System
                && model.system_section == section_token(SystemPageSection::Hardware) =>
            {
                self.copy_system_body();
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
            "i" if let Some(lease) = &model.smart_entry => {
                self.smart_choice(SmartAction::Open(lease.clone()));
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
            "escape" if model.sidebar_edit => {
                self.offset.set(0);
                self.apply(Session::toggle_sidebar_edit);
            }
            "escape" if let Some(properties) = &model.properties => {
                self.properties_choice(properties.lease, PropertiesAction::Close);
            }
            "escape" => {
                self.offset.set(0);
                self.apply(Session::dismiss_panel);
            }
            "up" | "down" | "home" | "end" | "pagedown" | "pageup" => self.scroll(key),
            _ if let Some(properties) = &model.properties => self.property_key(properties, key),
            _ if let Some(details) = &model.service_details => {
                if let Some(action) = details.logs.action_for_shortcut(key) {
                    self.service_log_choice(details.lease.clone(), action);
                }
            }
            _ => {}
        }
    }

    pub(super) fn service_log_choice(&self, lease: ServiceDetailsLease, action: ServiceLogAction) {
        let mut copied = None;
        self.apply(|session| copied = session.service_log_action_for(&lease, action));
        if let Some(text) = copied {
            let controls = self.clone();
            self.task(async move {
                let feedback = if crate::clipboard::request(text).await {
                    ServiceLogCopyFeedback::Requested
                } else {
                    ServiceLogCopyFeedback::Failed
                };
                controls.apply(|session| session.finish_service_log_copy(&lease, feedback));
            });
        }
    }

    pub(super) fn directory_choice(&self, action: DirectoryUsageAction) {
        let valid = self.model.with_untracked(|model| {
            model.page == PageKind::Performance
                && !model.performance_replay.is_replay()
                && !self.pick_blocked(model)
                && directory_usage_rows(model)
                    .into_iter()
                    .any(|row| row.action() == action)
        });
        if !valid {
            return;
        }
        self.directory_cursor.set(Some(action.key()));
        self.offset.set(0);
        self.apply(move |session| match action {
            DirectoryUsageAction::Scan(root) | DirectoryUsageAction::Drill(root) => {
                session.start_directory_scan(root);
            }
            DirectoryUsageAction::Cancel => session.cancel_directory_scan(),
        });
    }

    pub(super) fn smart_choice(&self, action: SmartAction) {
        if self.model.with_untracked(|vm| {
            vm.overlay.is_some()
                || match &action {
                    SmartAction::Open(_) => {
                        vm.page != PageKind::Performance
                            || vm.performance_replay.is_replay()
                            || self.pick_blocked(vm)
                    }
                    SmartAction::Close => vm.smart_details.is_none(),
                }
        }) {
            return;
        }
        self.offset.set(0);
        self.apply(|session| session.smart_action(action));
    }

    fn property_key(&self, properties: &ProcessProperties, key: &str) {
        let section = properties.section_selected;
        let action = match key {
            "left" | "shift+tab" => Some(PropertiesAction::Section(section.prev())),
            "right" | "tab" => Some(PropertiesAction::Section(section.next())),
            "f5" | "r" => Some(PropertiesAction::Refresh),
            _ if section != ProcessDetailsSection::Insights => None,
            "e" if properties.insight.facet == ProcessInsightFacet::Network => {
                properties.network_escalation_action()
            }
            "[" => properties.insight.page_action(InsightDirection::Previous),
            "]" => properties.insight.page_action(InsightDirection::Next),
            _ => key
                .parse::<usize>()
                .ok()
                .and_then(|index| index.checked_sub(1))
                .and_then(|index| ProcessInsightFacet::ALL.get(index))
                .map(|&facet| PropertiesAction::Facet(facet)),
        };
        if let Some(action) = action {
            self.properties_choice(properties.lease, action);
        }
    }

    pub(super) fn properties_choice(&self, lease: PropertiesLease, action: PropertiesAction) {
        let mut accepted = false;
        self.apply(|session| accepted = session.apply_process_properties(lease, action));
        if accepted && action != PropertiesAction::Refresh {
            self.offset.set(0);
        }
    }

    fn replay_key(&self, key: &str) {
        let action = match key {
            "r" | "escape" => PerformanceReplayAction::Toggle,
            "w" => PerformanceReplayAction::CycleWindow,
            "f" | "f5" => PerformanceReplayAction::Refresh,
            "up" | "down" | "home" | "end" | "pageup" | "pagedown" => return self.scroll(key),
            _ => match history_window_for_key(key) {
                Some(window) => PerformanceReplayAction::SelectWindow(window),
                None => return,
            },
        };
        self.replay_choice(action);
    }

    pub(super) fn replay_choice(&self, action: PerformanceReplayAction) {
        if self
            .model
            .with_untracked(|vm| vm.page != PageKind::Performance || self.pick_blocked(vm))
        {
            return;
        }
        if !matches!(action, PerformanceReplayAction::Refresh) {
            self.offset.set(0);
        }
        self.apply(|session| session.performance_replay_action(action));
    }

    fn open(&self, model: &ViewModel) {
        self.offset.set(0);
        if model.page == PageKind::Performance
            && let Some(action) = self.directory_action_for_open(model)
        {
            self.directory_choice(action);
            return;
        }
        match model.page {
            PageKind::Applications => self.apply(Session::activate_focused_process),
            PageKind::Services if model.list_cursor < model.services.len() => {
                self.apply(Session::open_service_details);
            }
            PageKind::Performance | PageKind::System => self.navigate(model, "down"),
            _ => {}
        }
    }

    fn directory_action_for_open(&self, model: &ViewModel) -> Option<DirectoryUsageAction> {
        if model.page != PageKind::Performance {
            return None;
        }
        let rows = directory_usage_rows(model);
        let action =
            directory_action_for_key(&rows, self.directory_cursor.get_untracked().as_deref())?;
        self.directory_cursor.set(Some(action.key()));
        Some(action)
    }

    fn move_directory_cursor(&self, model: &ViewModel, key: &str) -> bool {
        let rows = directory_usage_rows(model);
        if rows.is_empty() {
            return false;
        }
        let current = self
            .directory_cursor
            .get_untracked()
            .and_then(|cursor| rows.iter().position(|row| row.key() == cursor))
            .unwrap_or_default();
        let next = step(current, key, 1, rows.len());
        self.directory_cursor.set(Some(rows[next].key()));
        true
    }
}

pub(super) fn shortcut() -> KeyOptions {
    lookup::shortcut()
}
