//! Frontend-local bar actions and command submission for the bridge.
//!
//! These methods own only presence state and draft text; every effect
//! still travels the shared shell/platform seams.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use taskforest_core::config::Config;
use taskforest_core::core::alerts::{NotificationPolicy, QuietHours};
use taskforest_core::core::config::{
    TEXT_RENDERING_GRAYSCALE, TEXT_RENDERING_PLATFORM_DEFAULT, TEXT_RENDERING_SUBPIXEL,
};
use taskforest_core::core::failure::FailureKind;
#[cfg(target_os = "linux")]
use taskforest_core::core::process::ProcessSignal;
use taskforest_core::core::process::{
    FrozenProcessIdentity, ProcessBatchAction, ProcessItem, ProcessLiveKey,
};
use taskforest_core::core::services::ServiceLogEntry;
use taskforest_core::core::setup::SetupScriptAction;
use taskforest_core::core::time::unix_millis;
use taskforest_core::core::{DiagnosticBundleErrorKind, DiagnosticBundlePlan, DiagnosticSource};
use taskmanager_application::diagnostics::{DiagnosticBundleTarget, DiagnosticBundleUiState};
use taskmanager_application::first_run::FirstRunPhase;
use taskmanager_application::i18n::{
    Language, current_language, language_from_locale, set_language, t,
};
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_application::{
    AppAction, AppPage, CommandLaunchRequest, ConfigDrain, ShellUiActionIntent, TelemetryInterval,
    request_submission_failure,
};
use taskmanager_theme::tokens::{MotionPolicy, RowDensity, UiSize};
use taskmanager_theme::{FontChoice, FontRole, Skin};

use super::devices::LocalBar;
use super::service_details::{
    ServiceFilter, ServiceLogCopyFeedback, service_logs_export_contents,
    service_logs_export_file_name, visible_log_lines,
};
use super::settings_axes::resolve_startup_page;
use super::{ChartKind, Session};
use crate::theme_binding::{font_availability, next_font_choice};
use taskforest_core::core::{DirectoryScanBounds, DirectoryScanSpec, DirectoryScanStatus};
use taskmanager_application::PlatformEffect;
use taskmanager_application::{
    DirectoryUsageRequest, RefreshRequest, ResourceRevealRequest, UrlOpenRequest,
};
#[cfg(target_os = "linux")]
use taskmanager_shell::ProcessControlAvailability;
use taskmanager_shell::ProcessStatusFilter;
use taskmanager_shell::presentation::search_url_for;
use taskmanager_shell::presentation::smart::smart_section_visible;
use taskmanager_shell::{ShellApp, SortCol, StartupStatusFilter, queue_effect};

impl Session {
    /// Open the frontend-local System Information surface (the shell has
    /// no about state; GPUI keeps the same surface window-local).
    pub fn open_about(&mut self) {
        self.local_bar = LocalBar::About;
    }

    /// Close the System Information surface.
    pub fn close_about(&mut self) {
        self.close_bar(LocalBar::About);
    }

    /// Open the frontend-local product About bar.
    pub fn open_about_app(&mut self) {
        self.local_bar = LocalBar::AboutApp;
    }

    /// Close the product About bar.
    pub fn close_about_app(&mut self) {
        self.close_bar(LocalBar::AboutApp);
    }

    /// Open the frontend-local Help bar (shared command-help rows).
    pub fn open_help(&mut self) {
        self.local_bar = LocalBar::Help;
    }

    /// Close the Help bar.
    pub fn close_help(&mut self) {
        self.close_bar(LocalBar::Help);
    }

    /// Open the frontend-local service-details bar for the cursor service:
    /// dependencies through the shared shell effect, then the shell-owned
    /// log stream (initial query) plus a one-shot snapshot fill — the
    /// renderer-neutral composed-track path every frontend drives.
    pub fn open_service_details(&mut self) {
        self.local_bar = LocalBar::ServiceDetails;
        self.service_log_copy_feedback = None;
        self.service_log_export_notice = None;
        let Some(service) = self.shell.visible_service_at(self.list_cursor).cloned() else {
            return;
        };
        let effect = ShellApp::request_service_dependencies(service.id.clone());
        self.queue(Some(effect));
        if service.id.as_str().is_empty() {
            return;
        }
        let stream_effect = self.shell.open_service_log_for(service.id.clone());
        self.queue(stream_effect);
        self.queue(Some(ShellApp::request_service_log_snapshot(
            service.id.clone(),
        )));
    }

    /// Close the service-details bar and its log stream.
    pub fn close_service_details(&mut self) {
        self.shell.service_dependencies.close();
        self.shell.close_service_log();
        if let Some(session) = self.service_log_export.as_mut() {
            session.close();
        }
        self.service_log_export_notice = None;
        self.close_bar(LocalBar::ServiceDetails);
    }

    /// Refresh the open log stream with a fresh one-shot snapshot.
    pub fn refresh_service_logs(&mut self) {
        let Some(service_id) = self
            .shell
            .service_log
            .as_ref()
            .and_then(|open| open.service_id().cloned())
        else {
            return;
        };
        self.queue(Some(ShellApp::request_service_log_snapshot(service_id)));
    }

    /// Toggle whether the feed polls for new entries.
    pub fn toggle_service_log_follow(&mut self) {
        self.shell.toggle_service_log_follow();
    }

    /// Toggle the open feed between running and paused.
    pub fn toggle_service_log_pause(&mut self) {
        self.shell.toggle_service_log_paused();
    }

    /// Cycle the open feed's level filter.
    pub fn cycle_service_log_level(&mut self) {
        self.shell.cycle_service_log_level();
        self.service_log_copy_feedback = None;
    }

    /// Cycle the open feed's time filter.
    pub fn cycle_service_log_time(&mut self) {
        self.shell.cycle_service_log_time();
        self.service_log_copy_feedback = None;
    }

    /// The visible log lines joined for clipboard copy (GPUI
    /// `copy_text` parity); `None` when the feed shows nothing.
    pub fn service_log_copy_text(&self, now_micros: u64) -> Option<String> {
        visible_log_lines(&self.shell, now_micros).map(|lines| lines.join("\n"))
    }

    /// Record the transient copy-outcome feedback line state.
    pub fn set_service_log_copy_feedback(&mut self, feedback: Option<ServiceLogCopyFeedback>) {
        self.service_log_copy_feedback = feedback;
    }

    /// Export the visible log entries as pretty JSON through the
    /// diagnostic-bundle file runtime (GPUI `export_logs` parity):
    /// `taskmanager-{name}-logs.json` in the current directory, with
    /// the typed notice folded into the details text. No installed
    /// runtime (demo) fails honestly with the Unavailable code.
    pub fn export_service_logs(&mut self, now_micros: u64) {
        let Some(service) = self.shell.visible_service_at(self.list_cursor) else {
            return;
        };
        let entries: Vec<ServiceLogEntry> = self
            .shell
            .visible_service_log_entries(now_micros)
            .map_or_else(Vec::new, |entries| {
                entries.iter().map(|entry| (*entry).clone()).collect()
            });
        if entries.is_empty() {
            self.service_log_export_notice = Some(t("svc.logs_nothing_to_export").to_owned());
            return;
        }
        let fail = |this: &mut Self, detail: String| {
            this.service_log_export_notice =
                Some(format!("{}: {detail}", t("svc.logs_export_failed")));
        };
        let contents = match service_logs_export_contents(&entries) {
            Ok(contents) => contents,
            Err(error) => {
                fail(self, error);
                return;
            }
        };
        let plan = match DiagnosticBundlePlan::prepare(
            vec![DiagnosticSource {
                name: "service-logs.json".to_owned(),
                contents,
            }],
            [],
        ) {
            Ok(plan) => plan,
            Err(error) => {
                fail(self, error.to_string());
                return;
            }
        };
        let file_name = service_logs_export_file_name(&service.name);
        let Some(session) = self.service_log_export.as_mut() else {
            fail(
                self,
                DiagnosticBundleErrorKind::Unavailable
                    .stable_code()
                    .to_owned(),
            );
            return;
        };
        match session.submit(
            plan,
            DiagnosticBundleTarget::current_directory(file_name.clone()),
        ) {
            Ok(_) => {
                self.service_log_export_notice =
                    Some(format!("{} · {}", t("svc.logs_exporting"), file_name));
            }
            Err(error) => fail(self, error.to_string()),
        }
    }

    /// Queue at most one incremental stream follow per second while the
    /// details bar is open (called from the drain tick, never rendering).
    pub fn poll_service_log_follow(&mut self) {
        if self.local_bar != LocalBar::ServiceDetails {
            return;
        }
        let effect = self.shell.poll_service_log(unix_millis(SystemTime::now()));
        self.queue(effect);
    }

    /// Open the shared ProcessProperties surface for the selected row
    /// and request its insight facets (refresh path de-duplicates while
    /// a collection for the same target is already running).
    pub fn open_properties(&mut self) {
        self.act(AppAction::OpenProperties);
        let effect = self.shell.request_properties_process_insights();
        self.queue(effect);
    }

    /// Close the shared ProcessProperties surface.
    pub fn close_properties(&mut self) {
        self.shell.dismiss_overlay();
    }

    /// Open the frontend-local Alerts surface (the shell reducer only
    /// acknowledges `OpenAlerts`; each frontend presents its own list
    /// from the shared alert-center projection).
    pub fn open_alerts(&mut self) {
        self.local_bar = LocalBar::Alerts;
    }

    /// Close the Alerts surface.
    pub fn close_alerts(&mut self) {
        self.close_bar(LocalBar::Alerts);
    }

    /// Open the frontend-local Containers surface.
    pub fn open_containers(&mut self) {
        self.local_bar = LocalBar::Containers;
    }

    /// Close the Containers surface.
    pub fn close_containers(&mut self) {
        self.close_bar(LocalBar::Containers);
    }

    /// Set the Services status filter (frontend-local state, GPUI parity).
    pub fn set_service_filter(&mut self, filter: ServiceFilter) {
        self.service_filter = filter;
    }

    /// Set the Startup status filter (frontend-local state, GPUI parity).
    pub fn set_startup_filter(&mut self, filter: StartupStatusFilter) {
        self.startup_filter = filter;
    }

    /// Set the System-page section (frontend-local state, GPUI parity:
    /// the section lives in the window's dashboard state there).
    pub fn set_system_section(&mut self, section: SystemPageSection) {
        self.system_section = section;
    }

    /// Queue a targeted refresh through the shared shell action (the
    /// source-notice retry affordance, GPUI `request_refresh` parity).
    pub fn request_refresh(&mut self, request: RefreshRequest) {
        self.act(AppAction::Refresh(request));
    }

    /// Open the frontend-local System Health surface.
    pub fn open_health(&mut self) {
        self.local_bar = LocalBar::SystemHealth;
    }

    /// Close the System Health surface.
    pub fn close_health(&mut self) {
        self.close_bar(LocalBar::SystemHealth);
    }

    /// Open the frontend-local SMART details surface for the selected
    /// disk, only when its SMART section is visible (GPUI enables the
    /// dialog affordance under the same gate).
    pub fn open_smart_details(&mut self) {
        let (Some(key), Some(snapshot)) = (
            self.selected_device.clone(),
            self.shell.projection().snapshot.clone(),
        ) else {
            return;
        };
        let Some(disk) = snapshot
            .disks
            .iter()
            .find(|disk| format!("disk:{}", disk.device_id) == key)
        else {
            return;
        };
        if smart_section_visible(disk) {
            self.local_bar = LocalBar::SmartDetails;
        }
    }

    /// Close the SMART details surface.
    pub fn close_smart_details(&mut self) {
        self.close_bar(LocalBar::SmartDetails);
    }

    /// Open the frontend-local Run Task bar.
    pub fn open_run_task(&mut self) {
        self.local_bar = LocalBar::RunTask;
        self.run_error = None;
    }

    /// Close the Run Task bar.
    pub fn close_run_task(&mut self) {
        self.close_bar(LocalBar::RunTask);
    }

    /// Store the Run Task draft from its text widget.
    pub fn set_run_draft(&mut self, text: &str) {
        self.run_draft = text.to_owned();
    }

    /// Submit the draft through the shell-ui action lane and the platform
    /// command-launch port — the sole launch path, mirroring GPUI.
    pub fn submit_run_command(&mut self) {
        let Some(request) = CommandLaunchRequest::from_draft(&self.run_draft) else {
            self.run_error = Some(t("search.run_command").to_owned());
            return;
        };
        self.run_error = None;
        let attempt = self
            .shell
            .begin_shell_ui_action(ShellUiActionIntent::Command(request.clone()));
        let Some(platform) = self.platform.as_mut() else {
            self.shell
                .reject_shell_ui_action(attempt, FailureKind::TemporarilyUnavailable);
            return;
        };
        match platform.submit_command_launch(request, unix_millis(SystemTime::now())) {
            Ok(request_id) => {
                self.shell.accept_shell_ui_action(attempt, request_id);
                self.local_bar = LocalBar::None;
            }
            Err(error) => {
                self.shell
                    .reject_shell_ui_action(attempt, request_submission_failure(error.kind));
            }
        }
    }

    /// Open the affinity editor for the selected row and queue the read.
    pub fn open_affinity(&mut self) {
        self.local_bar = LocalBar::Affinity;
        let effect = self.shell.request_process_affinity();
        self.queue(effect);
    }

    /// Close the affinity editor and its shell request session.
    pub fn close_affinity(&mut self) {
        self.shell.close_process_affinity();
        self.close_bar(LocalBar::Affinity);
    }

    /// Store the affinity draft (`"0,2,4"`) from its text widget.
    pub fn set_affinity_draft(&mut self, text: &str) {
        self.affinity_draft = text.to_owned();
    }

    /// Queue the affinity write for the parsed draft; an empty parse is a
    /// no-op (the shell keeps the last accepted editor state).
    pub fn apply_affinity(&mut self) {
        let cpus: Vec<u32> = self
            .affinity_draft
            .split(',')
            .filter_map(|part| part.trim().parse().ok())
            .collect();
        if cpus.is_empty() {
            return;
        }
        let effect = self.shell.request_process_affinity_control(cpus);
        self.queue(effect);
    }

    /// Enable or disable continuous history recording (Settings-owned
    /// preference; the shell sink follows the runtime capability).
    pub fn set_history_persistence(&mut self, enabled: bool) {
        self.history.request(enabled);
        let sink = self.history.record_sink();
        self.shell.set_history_persistence_sink(sink);
    }

    pub(super) fn open_history_if_needed(&mut self) {
        if self.shell.page() == AppPage::AppHistory && self.history.is_active() {
            self.history.open_replay();
        }
    }

    /// Fold pending owner-configuration publications into runtime
    /// language, history recording, and the local snapshot copy.
    pub(super) fn drain_config(&mut self) {
        let Some(client) = self.config.as_mut() else {
            return;
        };
        let snapshot = match client.drain() {
            ConfigDrain::Empty => None,
            ConfigDrain::Publications(publications) => {
                publications.last().map(|latest| latest.snapshot().clone())
            }
            ConfigDrain::ResyncRequired { latest, .. } => Some(latest.snapshot().clone()),
        };
        if let Some(snapshot) = snapshot {
            self.apply_config_snapshot(snapshot);
        }
    }

    pub(super) fn apply_config_snapshot(&mut self, snapshot: Arc<Config>) {
        if let Some(language) = snapshot.language.as_deref() {
            set_language(language_from_locale(language));
        }
        self.history.request(snapshot.history_persistence);
        let sink = self.history.record_sink();
        self.shell.set_history_persistence_sink(sink);
        // Runtime folds mirroring GPUI's config sync: the collector
        // interval and the alert notification policy follow the
        // persisted snapshot, and the startup-page policy applies once.
        let interval = TelemetryInterval::clamped(Duration::from_millis(snapshot.refresh_ms));
        self.shell.set_telemetry_interval(interval);
        let policy = self.shell.projection().alert_center.policy().clone();
        self.shell.set_alert_policy(NotificationPolicy {
            enabled: snapshot.notify_enabled,
            quiet_hours: snapshot.notify_quiet_hours.map(|(start, end)| QuietHours {
                start_minutes: start,
                end_minutes: end,
            }),
            ..policy
        });
        if !self.startup_page_applied {
            self.startup_page_applied = true;
            let page = resolve_startup_page(&snapshot);
            if page != self.shell.page() {
                let _ = self.shell.apply_action(AppAction::SelectPage(page));
            }
        }
        self.restore_saved_views_from(&snapshot);
        self.config_snapshot = snapshot;
    }

    pub(super) fn mutate_config(&mut self, mutate: impl FnOnce(&mut Config)) {
        let mut next = (*self.config_snapshot).clone();
        mutate(&mut next);
        self.config_snapshot = Arc::new(next.clone());
        if let Some(client) = self.config.as_ref() {
            let _ = client.try_submit(next);
        }
    }

    /// Open the frontend-local Settings bar.
    pub fn open_settings(&mut self) {
        self.local_bar = LocalBar::Settings;
    }

    /// Close the Settings bar.
    pub fn close_settings(&mut self) {
        self.close_bar(LocalBar::Settings);
    }

    /// Advance the runtime language to the next owner-catalog locale and
    /// persist the choice through the configuration client.
    pub fn toggle_language(&mut self) {
        let current = current_language();
        let next = Language::ALL
            .iter()
            .copied()
            .find(|language| *language != current)
            .unwrap_or(Language::En);
        set_language(next);
        self.mutate_config(|config| {
            config.language = Some(next.code().to_owned());
        });
    }

    /// Flip continuous history recording and persist the preference.
    pub fn toggle_history_persistence(&mut self) {
        let enabled = !self.config_snapshot.history_persistence;
        self.set_history_persistence(enabled);
        self.mutate_config(|config| config.history_persistence = enabled);
    }

    /// Advance to the next owner-catalog skin and persist its token; the
    /// root rebinds NSH tokens from the matching owner palette.
    pub fn cycle_skin(&mut self) {
        let current = Skin::from_config_token(&self.config_snapshot.skin).unwrap_or(Skin::Gnome);
        let index = Skin::ALL
            .iter()
            .position(|skin| *skin == current)
            .unwrap_or(0);
        let next = Skin::ALL[(index + 1) % Skin::ALL.len()];
        self.mutate_config(|config| config.skin = next.config_token().to_owned());
    }

    /// Open the diagnostic-bundle review bar with a freshly prepared
    /// sanitized plan (privacy review before any write).
    pub fn open_diagnostic(&mut self) {
        if let Some(session) = self.diag_session.as_mut() {
            session.close();
        }
        self.diag_state = Some(DiagnosticBundleUiState::prepared(
            self.shell
                .projection()
                .prepare_diagnostic_bundle(Some(&self.config_snapshot)),
        ));
        self.local_bar = LocalBar::Diagnostic;
    }

    /// Confirm the reviewed plan and queue the background bundle write.
    pub fn confirm_diagnostic(&mut self) {
        let stamp = self
            .shell
            .projection()
            .snapshot
            .as_ref()
            .map_or(0, |snapshot| snapshot.timestamp_ms);
        let target = DiagnosticBundleTarget::current_directory(format!(
            "taskmanager-diagnostics-{stamp}.json"
        ));
        if let Some(state) = self.diag_state.as_mut() {
            state.confirm(self.diag_session.as_mut(), target);
        }
    }

    /// Close the diagnostic bar and its background session.
    pub fn close_diagnostic(&mut self) {
        if let Some(session) = self.diag_session.as_mut() {
            session.close();
        }
        self.diag_state = None;
        self.close_bar(LocalBar::Diagnostic);
    }

    /// Open the first-run setup bar, starting discovery when idle.
    pub fn open_first_run(&mut self) {
        self.local_bar = LocalBar::FirstRun;
        if self.first_run.view().phase == FirstRunPhase::Hidden {
            let _ = self
                .first_run
                .observe(self.platform.as_mut(), unix_millis(SystemTime::now()));
        }
    }

    /// Close the first-run bar (controller state persists).
    pub fn close_first_run(&mut self) {
        self.close_bar(LocalBar::FirstRun);
    }

    /// Queue one explicit setup-script action through the controller.
    pub fn run_setup_action(&mut self, action: SetupScriptAction) {
        self.first_run.request(
            action,
            self.platform.as_mut(),
            unix_millis(SystemTime::now()),
        );
    }

    /// Open the modal chart dialog for one Performance series.
    pub fn open_chart(&mut self, kind: ChartKind) {
        self.chart = Some(kind);
    }

    /// Close the modal chart dialog.
    pub fn close_chart(&mut self) {
        self.chart = None;
    }

    /// Select the visible Applications row at `index` (mouse click).
    pub fn select_row(&mut self, index: usize) {
        let _ = self.shell.select_row(index);
        self.proc_action_feedback = None;
    }

    /// Select the Applications process-state bucket through the
    /// shell-owned filter (GPUI segmented-control parity; the shell
    /// resets its cursor to the first row of the new projection).
    pub fn set_process_status_filter(&mut self, filter: ProcessStatusFilter) {
        self.shell.set_process_status_filter(filter);
    }

    /// The selected process row resolved through its exact live
    /// identity (the menu-action target authority GPUI freezes).
    fn selected_process_item(&self) -> Option<ProcessItem> {
        let identity = self.shell.row_identity_at(self.shell.selected)?;
        self.shell
            .projection()
            .processes
            .as_ref()?
            .iter()
            .find(|process| ProcessLiveKey::from_process(process) == Some(identity))
            .cloned()
    }

    /// Record the transient process-action feedback line.
    pub fn set_proc_action_feedback(&mut self, feedback: Option<String>) {
        self.proc_action_feedback = feedback;
    }

    /// Arm (or immediately submit) a process batch action for the
    /// current selection through the one shell confirmation gate
    /// (GPUI Kill/Suspend/Resume menu parity).
    pub fn request_process_batch(&mut self, action: ProcessBatchAction) {
        self.proc_action_feedback = None;
        let effect = self.shell.request_process_batch(action);
        self.queue(effect);
    }

    /// Freeze the selected process tree into the shared batch
    /// confirmation slot (GPUI End-process-tree parity).
    pub fn request_process_tree_end(&mut self) {
        self.proc_action_feedback = None;
        let Some(identity) = self.shell.row_identity_at(self.shell.selected) else {
            return;
        };
        self.shell.request_process_tree_end(identity);
    }

    /// The selected process field for a Copy action, with GPUI's
    /// feedback noun; `None` when no exact row is selected.
    pub fn selected_process_copy_text(
        &self,
        field: super::ProcCopyField,
    ) -> (Option<String>, &'static str) {
        let text = self.selected_process_item().map(|item| match field {
            super::ProcCopyField::Name => item.name.clone(),
            super::ProcCopyField::Pid => item.pid.to_string(),
            super::ProcCopyField::Cmdline => item.cmdline.clone(),
        });
        (text, field.what())
    }

    /// Frozen exact identity of the selected row (menu-action target
    /// authority; `None` without a validated start token).
    #[cfg(target_os = "linux")]
    fn selected_frozen_process(&self) -> Option<FrozenProcessIdentity> {
        self.selected_process_item()
            .and_then(|item| FrozenProcessIdentity::from_process(&item))
    }

    /// Reveal the selected process's executable location through the
    /// shared effect lane (GPUI `request_reveal_process` parity).
    pub fn request_reveal_selected(&mut self) {
        self.proc_action_feedback = None;
        let Some(item) = self.selected_process_item() else {
            return;
        };
        let Some(target) = FrozenProcessIdentity::from_process(&item) else {
            self.proc_action_feedback = Some(format!(
                "{}: process identity unavailable",
                t("hint.could_not_open_location")
            ));
            return;
        };
        let request = ResourceRevealRequest {
            target,
            cached_executable: item.current_exe_path().map(ToOwned::to_owned),
        };
        self.queue(Some(PlatformEffect::RevealResource(request)));
    }

    /// Open a web search for the selected process name through the
    /// shared effect lane (GPUI `apply_search_online` parity); an
    /// empty name surfaces the typed no-name feedback instead.
    pub fn request_search_online_selected(&mut self) {
        self.proc_action_feedback = None;
        let Some(item) = self.selected_process_item() else {
            return;
        };
        if item.name.trim().is_empty() {
            self.proc_action_feedback = Some(t("hint.no_process_name").to_owned());
            return;
        }
        let request = UrlOpenRequest {
            url: search_url_for(&item.name),
        };
        self.queue(Some(PlatformEffect::OpenUrl(request)));
    }

    /// Send a signal to the selected process (GPUI Linux signal group
    /// parity): capability-gated, exact frozen target, no fabricated
    /// submission when the lane is unavailable.
    #[cfg(target_os = "linux")]
    pub fn request_process_signal(&mut self, signal: ProcessSignal) {
        self.proc_action_feedback = None;
        // Same capability gate GPUI's menu applies, read through the
        // composed availability projection (single authority).
        if matches!(
            self.shell.process_control_availability(),
            ProcessControlAvailability::CapabilityUnavailable { .. }
        ) {
            return;
        }
        let Some(target) = self.selected_frozen_process() else {
            return;
        };
        self.queue(Some(PlatformEffect::ProcessSignal { target, signal }));
    }

    /// Header-click sort: same column toggles direction, a new column
    /// switches directly (shared shell post-conditions).
    pub fn sort_by_column(&mut self, column: SortCol) {
        if self.shell.process_sort.0 == column {
            self.shell.toggle_sort_direction();
        } else {
            self.shell.set_sort_column(column);
        }
    }

    pub(super) fn queue(&mut self, effect: Option<PlatformEffect>) {
        if let Some(effect) = effect
            && let Some(platform) = self.platform.as_mut()
        {
            queue_effect(&mut self.shell, platform, effect);
        }
    }

    /// Start (or supersede with) a bounded directory-usage scan of
    /// `root` through the shared shell effect lane (GPUI
    /// `start_directory_scan` parity; demo/no-platform is a no-op).
    pub fn start_directory_scan(&mut self, root: String) {
        let spec = DirectoryScanSpec {
            root,
            bounds: DirectoryScanBounds::default(),
        };
        let effect = ShellApp::request_directory_usage(DirectoryUsageRequest::StartScan(spec));
        self.queue(Some(effect));
    }

    /// Cancel the currently-running scan, if any (GPUI
    /// `cancel_directory_scan` parity: terminal snapshots keep their
    /// result and are never cancellable).
    pub fn cancel_directory_scan(&mut self) {
        let Some(scan_id) = self
            .shell
            .projection()
            .directory_usage
            .as_ref()
            .filter(|snapshot| snapshot.status == DirectoryScanStatus::Scanning)
            .map(|snapshot| snapshot.scan_id)
        else {
            return;
        };
        let effect = ShellApp::request_directory_usage(DirectoryUsageRequest::Cancel(scan_id));
        self.queue(Some(effect));
    }

    /// Advance the interface font through the owner ladder (bundled →
    /// system → observed custom families) against the enumerated host
    /// catalog.
    pub fn cycle_ui_font(&mut self) {
        self.cycle_font(true);
    }

    /// Advance the monospace font through the same owner ladder.
    pub fn cycle_mono_font(&mut self) {
        self.cycle_font(false);
    }

    fn cycle_font(&mut self, ui_role: bool) {
        let availability = font_availability();
        let (token, role) = if ui_role {
            (self.config_snapshot.ui_font.clone(), FontRole::Ui)
        } else {
            (self.config_snapshot.mono_font.clone(), FontRole::Mono)
        };
        let current = FontChoice::from_config_token(&token, role, availability);
        let next = next_font_choice(current, availability);
        let persisted = next.config_token(role).to_owned();
        self.mutate_config(|config| {
            if ui_role {
                config.ui_font = persisted;
            } else {
                config.mono_font = persisted;
            }
        });
    }

    /// Advance the text-rendering axis (platform default → subpixel →
    /// grayscale) and persist its owner token. The root binds the token
    /// to the NSH `FontSmoothing` style; persistence is shared with the
    /// GPUI product, which honors the same config field.
    pub fn cycle_text_rendering(&mut self) {
        const LADDER: [&str; 3] = [
            TEXT_RENDERING_PLATFORM_DEFAULT,
            TEXT_RENDERING_SUBPIXEL,
            TEXT_RENDERING_GRAYSCALE,
        ];
        let current = self.config_snapshot.text_rendering.clone();
        let index = LADDER
            .iter()
            .position(|token| *token == current)
            .unwrap_or(0);
        let next = LADDER[(index + 1) % LADDER.len()];
        self.mutate_config(|config| config.text_rendering = next.to_owned());
    }

    /// Advance the UI-size axis and persist its token.
    pub fn cycle_ui_size(&mut self) {
        let current = UiSize::from_config_token(&self.config_snapshot.ui_size);
        let next = next_in(&UiSize::ALL, current);
        self.mutate_config(|config| config.ui_size = next.config_token().to_owned());
    }

    /// Advance the row-density axis and persist its token.
    pub fn cycle_density(&mut self) {
        let current = RowDensity::from_config_token(&self.config_snapshot.density)
            .unwrap_or(RowDensity::Comfortable);
        let next = next_in(&RowDensity::ALL, current);
        self.mutate_config(|config| config.density = next.config_token().to_owned());
    }

    /// Advance the motion-preference axis and persist its token.
    pub fn cycle_motion(&mut self) {
        let current = MotionPolicy::from_config_token(&self.config_snapshot.motion);
        let next = next_in(&MotionPolicy::ALL, current);
        self.mutate_config(|config| config.motion = next.config_token().to_owned());
    }
}

fn next_in<T: Copy + PartialEq>(all: &[T], current: T) -> T {
    let index = all.iter().position(|value| *value == current).unwrap_or(0);
    all[(index + 1) % all.len()]
}
