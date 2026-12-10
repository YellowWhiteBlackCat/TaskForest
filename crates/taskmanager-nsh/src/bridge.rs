//! Live/demo session bridge between the shared shell and the NSH root.
//!
//! [`Session`] owns the renderer-independent `ShellApp` plus the app-host
//! platform client. The shell is engine-thread affine (it carries `Rc`
//! memos), so the session lives in an `Rc<RefCell<…>>` on the NSH engine
//! thread: each tick performs the sanctioned bounded non-blocking drain
//! (`try_drain` + fold), while collection itself stays on the platform
//! runtime's threads behind the client. Demo mode seeds the shell's
//! canonical fixture (`taskmanager_shell::fixture::demo_app`) and
//! performs no host I/O. Unavailable facts stay `None` — never a
//! fabricated zero.

mod actions;
mod cells;
pub(crate) mod columns;
mod devices;
mod health;
use devices::LocalBar;
mod input;
mod overlay;
mod projections;
mod properties;
mod service_details;
mod settings_axes;

pub use cells::SidebarDeviceView;
pub use devices::HoverTexts;
use overlay::{OverlayInfo, overlay_info};
pub use projections::{ChartDialogInfo, ChartKind};
use projections::{
    SettingsInfo, about_app_text, affinity_text, alerts_data, diagnostic_text, disk_rows_data,
    help_text, history_data, service_details_text, service_rows, session_rows, sparkline,
    startup_rows,
};
use properties::{properties_text, unit_prefs};

use std::sync::Arc;
use std::time::SystemTime;

use taskforest_core::config::Config;
use taskforest_core::core::appearance::DesktopAppearance;
use taskforest_core::core::services::ServiceAction;
use taskforest_core::core::smart::SmartSelfTestKind;
use taskforest_core::core::time::{LocalTimeRulesObservation, unix_millis};
use taskmanager_app_host::{DiagnosticBundleClient, HistoryFrontendRuntime};
use taskmanager_application::diagnostics::{DiagnosticBundleSession, DiagnosticBundleUiState};
use taskmanager_application::first_run::FirstRunController;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::SystemHistoryWindow;
use taskmanager_application::{
    AppAction, AppPage, ConfigClient, ConfirmationKind, DesktopAppearanceEvent, PlatformClient,
    ProcessAffinityState,
};
use taskmanager_shell::presentation::smart::self_test_intent;
use taskmanager_shell::presentation::system_information::groups;
use taskmanager_shell::{SearchSlot, ShellApp, SortDir, queue_effect};

/// Maximum process rows the root surface binds per tick.
pub const MAX_ROWS: usize = 60;

pub use devices::SessionStatus;

/// The three pages the root surfaces today, mapped from `AppPage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKind {
    Applications,
    Performance,
    System,
    Services,
    Startup,
    Users,
    AppHistory,
    Other,
}

/// One bound process row.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcRow {
    pub pid: u32,
    pub name: String,
    /// Pre-formatted data cells for every non-Name contract column, in
    /// canonical token order. Missing facts render as the shared dash —
    /// never a fabricated zero — mirroring GPUI's `RowCellText`.
    pub cells: Vec<(&'static str, String)>,
    /// Typed-zero flags aligned with `cells` (gray-zero dimming).
    pub zero: Vec<bool>,
    pub spark: String,
}

/// One visible process-table column resolved for the root surface:
/// contract token, owner-locale label key, live width in points, and
/// the contract's resize/alignment facts.
#[derive(Clone, Debug, PartialEq)]
pub struct ColView {
    pub token: &'static str,
    pub label_key: &'static str,
    pub width: f32,
    pub resizable: bool,
    pub numeric: bool,
}

/// One bound row on a list page (services, startup entries, sessions).
#[derive(Clone, Debug, PartialEq)]
pub struct ListRow {
    pub key: String,
    pub title: String,
    pub detail: String,
    /// Startup entries only: the current enabled state (toggle target).
    pub enabled: bool,
}

/// The complete per-tick projection the root renders. Every field is a
/// typed shell fact or an honest absence.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewModel {
    pub status: SessionStatus,
    pub error: Option<String>,
    pub page: PageKind,
    pub rows: Vec<ProcRow>,
    pub services: Vec<ListRow>,
    pub startup: Vec<ListRow>,
    pub sessions: Vec<ListRow>,
    pub overlay: Option<OverlayInfo>,
    pub list_cursor: usize,
    /// System-information text while the frontend-local About surface is
    /// open (mirrors GPUI `WindowSurface::SystemAbout`); `None` when closed.
    pub about: Option<String>,
    /// Replay rows of the AppHistory page (empty until samples persist).
    pub history_rows: Vec<ListRow>,
    /// Localized status copy for the AppHistory empty state.
    pub history_status: Option<String>,
    /// Settings surface state while the frontend-local Settings bar is
    /// open; `None` when closed.
    pub settings: Option<SettingsInfo>,
    /// Persisted skin token from the owner configuration snapshot; the
    /// root applies the matching owner palette when it changes.
    /// Combined `skin|ui_font|mono_font` theme key from the snapshot.
    pub theme_key: String,
    /// Owner UI-size body font size and row-density line height.
    pub ui_font_size: f32,
    pub density_line_height: f32,
    /// Persisted motion token for dialog animation selection.
    pub motion_token: String,
    /// Persisted text-rendering token (owner config vocabulary).
    pub text_rendering: String,
    /// Visible process-table columns in canonical order (hidden-column
    /// config applied, drag preview widths resolved).
    pub columns: Vec<ColView>,
    /// Total table content width in points for the horizontal band.
    pub table_width: f32,
    /// Dim typed-zero numeric cells (owner `gray_zero_values` pref).
    pub gray_zero_values: bool,
    /// Performance graph category visibility (owner `show_*` prefs).
    pub show_cpu: bool,
    pub show_memory: bool,
    pub show_disks: bool,
    pub show_network: bool,
    pub show_gpus: bool,
    /// Visible Performance sidebar devices (persisted order applied).
    pub sidebar_devices: Vec<SidebarDeviceView>,
    /// Resolved sidebar width in points.
    pub sidebar_width: f32,
    /// Selected sidebar device key, when one is chosen.
    pub selected_device: Option<String>,
    /// Sidebar edit mode: show hidden devices with visibility and
    /// reorder affordances.
    pub sidebar_edit: bool,
    /// Shared chart hover sample index across chart surfaces.
    pub chart_hover: Option<usize>,
    /// Per-chart hover readout texts at the hover index.
    pub hover_texts: Option<HoverTexts>,
    /// Disk chart currently shows a selected device's activity %
    /// (peak 100) instead of the aggregate MiB/s rate.
    pub disk_peak100: bool,
    /// Folded process-properties text while the shared ProcessProperties
    /// surface is open for a still-live target; `None` when closed.
    /// Containers surface text while its bar is open.
    pub containers: Option<String>,
    /// System-health surface text while its bar is open.
    pub health: Option<String>,
    pub properties: Option<String>,
    /// Active-alert rows while the frontend-local Alerts surface is
    /// open; `None` when closed.
    pub alerts: Option<Vec<ListRow>>,
    /// Disk inventory rows for the Performance page (SMART targets).
    pub disk_rows: Vec<ListRow>,
    /// GPU and network device rows for the Performance page.
    pub device_rows: Vec<ListRow>,
    /// Current process-table sort label with direction arrow.
    pub sort_text: String,
    /// First-run setup text while its bar is open.
    pub first_run: Option<String>,
    /// Diagnostic-bundle review/export text while its bar is open.
    pub diagnostic: Option<String>,
    /// Product-about text while the frontend-local About bar is open.
    pub about_app: Option<String>,
    /// Command-help text while the frontend-local Help bar is open.
    pub help: Option<String>,
    /// Selected-service details text while the ServiceDetails bar is open.
    pub service_details: Option<String>,
    /// Run-task draft, its typed submission error, and affinity state text.
    pub run_task_active: bool,
    pub run_draft: String,
    pub run_error: Option<String>,
    pub affinity: Option<String>,
    pub affinity_draft: String,
    pub selected_pid: Option<u32>,
    pub selected_summary: Option<String>,
    pub selected_detail: Option<String>,
    pub search_query: String,
    pub search_active: bool,
    pub cpu_spark: String,
    pub mem_spark: String,
    /// Raw 60-minute timeline samples feeding the Performance canvases.
    pub cpu_series: Vec<f32>,
    pub mem_series: Vec<f32>,
    /// Session-local first-GPU utilization history (percent samples).
    /// Modal chart dialog projection while one is open.
    pub chart_dialog: Option<ChartDialogInfo>,
    pub gpu_series: Vec<f32>,
    /// Session-local aggregate network throughput history (bytes/sec).
    pub net_series: Vec<f32>,
    /// Aggregate disk throughput history (MiB/sec timeline samples).
    pub disk_series: Vec<f32>,
    pub total_processes: Option<usize>,
    pub cpu_percent: Option<f32>,
    pub mem_used_percent: Option<f32>,
    pub uptime_secs: Option<u64>,
}

pub use devices::{SharedSession, borrow_session};

/// One frontend session: shared shell state machine plus (live mode) the
/// platform client feeding it batches.
pub struct Session {
    shell: ShellApp,
    platform: Option<PlatformClient>,
    demo: bool,
    failed: Option<String>,
    list_cursor: usize,
    appearance: DesktopAppearance,
    history: HistoryFrontendRuntime,
    config: Option<ConfigClient>,
    config_snapshot: Arc<Config>,
    local_bar: LocalBar,
    run_draft: String,
    run_error: Option<String>,
    affinity_draft: String,
    first_run: FirstRunController,
    diag_session: Option<DiagnosticBundleSession<DiagnosticBundleClient>>,
    diag_state: Option<DiagnosticBundleUiState>,
    gpu_history: std::collections::VecDeque<f32>,
    net_history: std::collections::VecDeque<f32>,
    last_perf_stamp: u64,
    chart: Option<ChartKind>,
    col_drag: Option<columns::ColDrag>,
    col_preview: Option<(&'static str, f32)>,
    local_time_rules: LocalTimeRulesObservation,
    startup_page_applied: bool,
    selected_device: Option<String>,
    sidebar_drag: Option<(f32, f32)>,
    sidebar_preview: Option<f32>,
    chart_hover: Option<usize>,
    sidebar_edit: bool,
}

impl Session {
    fn with_defaults(
        shell: ShellApp,
        platform: Option<PlatformClient>,
        demo: bool,
        failed: Option<String>,
    ) -> Self {
        Self {
            shell,
            platform,
            demo,
            failed,
            list_cursor: 0,
            appearance: DesktopAppearance::default(),
            history: HistoryFrontendRuntime::default(),
            config: None,
            config_snapshot: Arc::new(Config::default()),
            local_bar: LocalBar::None,
            run_draft: String::new(),
            run_error: None,
            affinity_draft: String::new(),
            first_run: FirstRunController::from_observation(None),
            diag_session: None,
            diag_state: None,
            gpu_history: std::collections::VecDeque::new(),
            net_history: std::collections::VecDeque::new(),
            last_perf_stamp: 0,
            chart: None,
            col_drag: None,
            col_preview: None,
            local_time_rules: LocalTimeRulesObservation::unsupported(0),
            startup_page_applied: false,
            selected_device: None,
            sidebar_drag: None,
            sidebar_preview: None,
            chart_hover: None,
            sidebar_edit: false,
        }
    }

    pub const fn live_enabled(&self) -> bool {
        !self.demo && self.failed.is_none()
    }

    /// Fold every pending platform batch into the shell. Live mode only;
    /// bounded and non-blocking by construction (`try_drain`).
    pub fn drain(&mut self) {
        projections::record_perf_sample(
            &self.shell,
            &mut self.gpu_history,
            &mut self.net_history,
            &mut self.last_perf_stamp,
        );
        if let Some(result) = self
            .diag_session
            .as_mut()
            .and_then(|session| session.drain().into_iter().next())
            && let Some(state) = self.diag_state.as_mut()
        {
            state.complete(result);
        }
        self.history.drain_connector();
        self.history.drain_replay();
        self.history.drain_changes();
        self.drain_config();
        let Some(platform) = self.platform.as_mut() else {
            return;
        };
        self.shell
            .apply_capability_snapshot(platform.capabilities().snapshot());
        match platform.try_drain() {
            Ok(batch) => {
                self.first_run.fold_batch(&batch);
                if let Some(event) = batch.desktop_appearance_events.last() {
                    let DesktopAppearanceEvent::Snapshot(snapshot) = &event.event;
                    self.appearance = snapshot.value;
                }
                self.shell.apply_platform_batch(batch);
            }
            Err(_error) => {}
        }
        if !self.shell.paused() {
            platform.set_telemetry_interval(self.shell.telemetry_interval());
            let _ = platform.run_scheduled_refresh(unix_millis(SystemTime::now()));
        }
    }

    fn close_bar(&mut self, bar: LocalBar) {
        if self.local_bar == bar {
            self.local_bar = LocalBar::None;
        }
    }

    /// Apply one shell action and queue its platform effect, if any.
    pub fn act(&mut self, action: AppAction) {
        if action == AppAction::OpenAlerts {
            self.local_bar = LocalBar::Alerts;
        }
        if let AppAction::SelectPage(page) = action {
            let token = settings_axes::page_token(page);
            self.mutate_config(|config| config.last_page = token.to_owned());
        }
        let effect = self.shell.apply_action(action);
        if let Some(effect) = effect
            && let Some(platform) = self.platform.as_mut()
        {
            queue_effect(&mut self.shell, platform, effect);
        }
        self.open_history_if_needed();
    }

    /// Arm the shared end-task confirmation for the selected row.
    pub fn request_end_task(&mut self) {
        self.act(AppAction::RequestEndTask);
    }

    /// Arm the SMART self-test confirmation for the cursor disk. The
    /// owner intent freeze rejects unsupported or stale-generation
    /// devices; confirmation then runs the shared overlay flow.
    pub fn request_smart_test(&mut self) {
        let Some(disk) = self
            .shell
            .projection()
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.disks.get(self.list_cursor))
            .cloned()
        else {
            return;
        };
        if let Some(intent) = self_test_intent(&disk, SmartSelfTestKind::Short) {
            let _ = self.shell.arm_smart_self_test(intent);
        }
    }

    /// Move the list-page mouse cursor (services / startup / sessions).
    pub fn select_list_row(&mut self, index: usize) {
        self.list_cursor = index;
    }

    /// Current list-page cursor (root marker + action target).
    #[must_use]
    pub const fn list_cursor(&self) -> usize {
        self.list_cursor
    }

    /// Arm the gated confirmation for `action` on the cursor service.
    /// Read-only rows (empty provider id) arm nothing, by shell contract.
    pub fn request_service_control(&mut self, action: ServiceAction) {
        let Some(service) = self.shell.visible_service_at(self.list_cursor).cloned() else {
            return;
        };
        if self.shell.select_service_control(&service, action) {
            self.act(AppAction::RequestServiceControl);
        }
    }

    /// Arm the gated enable/disable confirmation for the cursor startup
    /// entry, freezing the exact clicked row.
    pub fn request_startup_toggle(&mut self) {
        let Some(entry) = self
            .shell
            .projection()
            .startup_entries
            .as_ref()
            .and_then(|rows| rows.get(self.list_cursor))
            .cloned()
        else {
            return;
        };
        let enabled = !entry.enabled;
        let effect = self.shell.request_startup_control_for(entry, enabled);
        self.queue(effect);
    }

    /// Confirm the pending shared overlay, routing by kind to the one
    /// shell confirm seam per kind (the only path to a platform effect).
    pub fn confirm_overlay(&mut self) {
        match self.shell.confirmation_kind() {
            Some(ConfirmationKind::EndTask) => self.act(AppAction::ConfirmEndTask),
            Some(ConfirmationKind::ServiceControl) => {
                self.act(AppAction::ConfirmServiceControl);
            }
            Some(ConfirmationKind::ProcessBatch) => {
                let effect = self.shell.confirm_process_batch();
                self.queue(effect);
            }
            Some(ConfirmationKind::StartupControl) => {
                let effect = self.shell.confirm_startup_control();
                self.queue(effect);
            }
            Some(ConfirmationKind::SessionControl) => {
                let effect = self.shell.confirm_session_control();
                self.queue(effect);
            }
            Some(ConfirmationKind::SmartSelfTest) => {
                let effect = self.shell.confirm_smart_self_test();
                self.queue(effect);
            }
            None => {}
        }
    }

    /// Dismiss the pending shared overlay without submitting anything.
    pub fn dismiss_overlay(&mut self) {
        self.act(AppAction::DismissOverlay);
    }

    /// Project the current shell state into the root's view model.
    #[must_use]
    pub fn view_model(&self) -> ViewModel {
        if let Some(error) = &self.failed {
            return ViewModel::failed(error.clone());
        }
        let store = self.shell.projection();
        let snapshot = store.snapshot.as_ref();
        let mem_used_percent = match (
            snapshot.and_then(|s| s.memory.current_used_bytes()),
            snapshot.and_then(|s| s.memory.current_total_bytes()),
        ) {
            (Some(used), Some(total)) if total > 0 => Some(used as f32 * 100.0 / total as f32),
            _ => None,
        };
        let status = if self.demo {
            SessionStatus::Demo
        } else if snapshot.is_some() {
            SessionStatus::Ready
        } else {
            SessionStatus::Waiting
        };
        let selected_pid = self
            .shell
            .selected_row_summary()
            .and_then(|summary| summary.split('\t').next().and_then(|pid| pid.parse().ok()));
        let timeline = self
            .shell
            .system_timeline_series(SystemHistoryWindow::SixtyMinutes);
        let overlay = self
            .shell
            .pending_confirmation()
            .map(|pending| overlay_info(pending, store.services.as_deref().unwrap_or_default()));
        let about = if self.local_bar == LocalBar::About {
            Some(match store.hardware.as_ref() {
                Some(hardware) => {
                    let mut out = t("system_about.title").to_owned();
                    for group in groups(hardware, self.appearance) {
                        out.push_str(&format!("\n{}", t(group.title_key)));
                        for row in group.rows {
                            out.push_str(&format!("\n{}: {}", t(row.label_key), row.value));
                        }
                    }
                    out
                }
                None => t("system_about.title").to_owned(),
            })
        } else {
            None
        };
        let (history_status, history_rows) = history_data(&self.history);
        let properties = properties_text(
            self.shell.process_properties_target(),
            store.processes.as_ref(),
            store.process_insights.as_ref(),
            unit_prefs(&self.config_snapshot),
        );
        let units = unit_prefs(&self.config_snapshot);
        let columns = self.columns();
        let table_width = columns::table_width(&columns);
        let alerts = (self.local_bar == LocalBar::Alerts)
            .then(|| alerts_data(store.alert_center.active_alerts()));
        let disk_rows = disk_rows_data(snapshot.map_or(&[], |snapshot| &snapshot.disks));
        let device_rows = snapshot.map_or_else(Vec::new, projections::device_rows);
        let diagnostic = (self.local_bar == LocalBar::Diagnostic)
            .then(|| diagnostic_text(self.diag_state.as_ref()));
        let about_app = (self.local_bar == LocalBar::AboutApp).then(about_app_text);
        let help = (self.local_bar == LocalBar::Help).then(help_text);
        let service_details = (self.local_bar == LocalBar::ServiceDetails)
            .then(|| service_details_text(&self.shell, self.list_cursor));
        let affinity = (self.local_bar == LocalBar::Affinity).then(|| {
            match self.shell.process_affinity_state() {
                ProcessAffinityState::Closed => t("status.waiting_for_snapshot").to_owned(),
                ProcessAffinityState::Loading { last_good, .. } => last_good.as_ref().map_or_else(
                    || t("status.waiting_for_snapshot").to_owned(),
                    affinity_text,
                ),
                ProcessAffinityState::Ready(ready) => affinity_text(ready),
                ProcessAffinityState::Failed {
                    failure, last_good, ..
                } => last_good.as_ref().map_or_else(
                    || format!("{}: {:?}", t("svc.result"), failure),
                    affinity_text,
                ),
            }
        });
        let containers = (self.local_bar == LocalBar::Containers)
            .then(|| health::containers_text(store.containers.as_ref(), units));
        let health_text = (self.local_bar == LocalBar::SystemHealth).then(|| {
            health::health_text(
                self.shell
                    .projection()
                    .storage_health_projection()
                    .map(|(snapshot, _)| snapshot),
                store.sensors.as_ref(),
                snapshot.map_or(&[], |snap| &snap.disks),
                units,
            )
        });
        let settings = (self.local_bar == LocalBar::Settings)
            .then(|| projections::settings_info(&self.shell, &self.config_snapshot));
        let points = self.config_snapshot.graph_data_points;
        let (cpu_tail, mem_tail, gpu_tail, net_tail, disk_tail) = cells::series_tails(
            &timeline.cpu_percent,
            &timeline.memory_percent,
            &self.gpu_history,
            &self.net_history,
            &timeline.disk_mib_per_sec,
            points,
        );
        let device_series =
            devices::selected_device_series(&self.shell, self.selected_device.as_deref(), snapshot);
        let selected_prefix = self
            .selected_device
            .as_deref()
            .and_then(|key| key.split_once(':').map(|(prefix, _)| prefix));
        let device_tail = device_series
            .as_ref()
            .map(|samples| cells::tail_points(samples, points));
        let is_device = |prefix: &str| device_tail.is_some() && selected_prefix == Some(prefix);
        let gpu_eff = if is_device("gpu") {
            device_tail.clone().unwrap_or_default()
        } else {
            gpu_tail.clone()
        };
        let net_eff = if is_device("network") {
            device_tail.clone().unwrap_or_default()
        } else {
            net_tail.clone()
        };
        let disk_eff = if is_device("disk") {
            device_tail.clone().unwrap_or_default()
        } else {
            disk_tail.clone()
        };
        let hover_texts = devices::hover_texts(devices::HoverTextsInput {
            hover: self.chart_hover,
            cpu: &cpu_tail,
            memory: &mem_tail,
            gpu: &gpu_eff,
            network: &net_eff,
            disk: &disk_eff,
            network_is_device: is_device("network"),
            disk_is_device: is_device("disk"),
            units,
        });
        ViewModel {
            status,
            error: None,
            page: match self.shell.page() {
                AppPage::Applications => PageKind::Applications,
                AppPage::Performance => PageKind::Performance,
                AppPage::System => PageKind::System,
                AppPage::Services => PageKind::Services,
                AppPage::Startup => PageKind::Startup,
                AppPage::Users => PageKind::Users,
                AppPage::AppHistory => PageKind::AppHistory,
            },
            services: service_rows(&self.shell),
            startup: startup_rows(store.startup_entries.as_deref().unwrap_or(&[])),
            sessions: session_rows(store.sessions.as_deref().unwrap_or(&[])),
            overlay,
            list_cursor: self.list_cursor,
            about,
            history_rows,
            history_status,
            settings,
            theme_key: projections::theme_key(&self.config_snapshot),
            ui_font_size: projections::ui_font_size(&self.config_snapshot),
            density_line_height: projections::density_line_height(&self.config_snapshot),
            motion_token: self.config_snapshot.motion.clone(),
            text_rendering: self.config_snapshot.text_rendering.clone(),
            columns,
            table_width,
            gray_zero_values: self.config_snapshot.gray_zero_values,
            show_cpu: self.config_snapshot.show_cpu,
            show_memory: self.config_snapshot.show_memory,
            show_disks: self.config_snapshot.show_disks,
            show_network: self.config_snapshot.show_network,
            show_gpus: self.config_snapshot.show_gpus,
            sidebar_devices: devices::sidebar_devices(
                snapshot,
                &self.config_snapshot,
                units,
                &self.shell,
                &timeline.cpu_percent,
                &timeline.memory_percent,
                self.sidebar_edit,
            ),
            sidebar_width: self.sidebar_width(),
            selected_device: self.selected_device.clone(),
            sidebar_edit: self.sidebar_edit,
            chart_hover: self.chart_hover,
            containers,
            health: health_text,
            properties,
            alerts,
            disk_rows,
            device_rows,
            sort_text: {
                let (column, direction) = self.shell.process_sort;
                format!(
                    "{} {}",
                    column.label(),
                    match direction {
                        SortDir::Asc => "↑",
                        SortDir::Desc => "↓",
                    }
                )
            },
            about_app,
            help,
            service_details,
            diagnostic,
            first_run: (self.local_bar == LocalBar::FirstRun)
                .then(|| projections::first_run_text(self.first_run.view())),
            run_task_active: self.local_bar == LocalBar::RunTask,
            run_draft: self.run_draft.clone(),
            run_error: self.run_error.clone(),
            affinity,
            affinity_draft: self.affinity_draft.clone(),
            rows: self
                .shell
                .visible_processes()
                .iter()
                .take(MAX_ROWS)
                .map(|item| {
                    let (cells, zero) = cells::proc_cells(item, units, &self.local_time_rules);
                    ProcRow {
                        pid: item.pid,
                        name: item.name.clone(),
                        cells,
                        zero,
                        spark: sparkline(&item.cpu_history),
                    }
                })
                .collect(),
            selected_pid,
            selected_summary: self.shell.selected_row_summary(),
            search_query: match self.shell.search_slot() {
                SearchSlot::Applications => self.shell.query.clone(),
                SearchSlot::Services => self.shell.services_query.clone(),
            },
            search_active: self.shell.search_active(),
            selected_detail: cells::selected_detail_text(
                store.processes.as_ref().map(|rows| rows.as_slice()),
                selected_pid,
            ),
            cpu_spark: sparkline(&timeline.cpu_percent),
            mem_spark: sparkline(&timeline.memory_percent),
            cpu_series: cpu_tail.clone(),
            mem_series: mem_tail.clone(),
            chart_dialog: self.chart.map(|kind| {
                projections::chart_dialog_info(
                    kind,
                    &cpu_tail,
                    &mem_tail,
                    &gpu_eff,
                    &net_eff,
                    &disk_eff,
                    if is_device("disk") { 100.0 } else { 0.0 },
                )
            }),
            gpu_series: gpu_eff,
            net_series: net_eff,
            disk_series: disk_eff,
            hover_texts,
            disk_peak100: is_device("disk"),
            total_processes: store.processes.as_ref().map(|rows| rows.len()),
            cpu_percent: snapshot.and_then(|s| s.cpu.current_global_usage_pct()),
            mem_used_percent,
            uptime_secs: snapshot.map(|s| s.uptime_secs),
        }
    }
}

#[cfg(test)]
#[path = "../tests/headless/bridge_tests.rs"]
mod tests;
