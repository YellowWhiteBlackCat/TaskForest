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
pub mod affinity;
mod alert_events;
mod alert_rules;
pub mod app_history;
mod batch_history;
mod captions;
mod cells;
mod chart;
pub mod columns;
mod devices;
mod event_fixture;
pub mod file_occupation;
mod global;
mod health;
pub mod port_browser;
pub use health::{ContainerRow, ContainerSurface};
use panels::LocalBar;
mod hardware_tiles;
mod hardware_view;
mod history_bookmarks;
mod input;
mod inventory;
mod leaderboard_evolution;
use inventory::ListSelection;
pub use inventory::{
    InventoryAction, InventoryActionItem, InventoryColumn, InventoryControlBlock,
    InventoryControls, InventoryFacts,
};
mod notifications;
pub mod overlay;
mod panels;
pub(crate) mod perf;
pub mod performance_replay;
mod process_labels;
mod process_menu;
mod process_sort;
mod process_table;
mod projections;
mod properties;
pub mod resource_limits;
mod saved_views;
mod series;
mod service_details;
pub mod settings_axes;
mod signal_review;
mod snapshot_diff;
mod startup;
mod system;
mod system_copy;
mod users;
mod viewmodel;
mod warmup;
mod window_capture;
pub mod workbench;

use alert_events::EventCenterState;
pub use alert_events::{
    AlertEventRow, EventBatch, EventCenterDocument, EventCenterIntent, EventClearReview,
    EventFilter, lifecycle_trace_text,
};
pub use alert_rules::{AlertRuleRowView, RuleAdjustment};
pub use cells::{SidebarDeviceView, SidebarReadingLine};
pub use chart::chart_cards;
pub use chart::{ChartDialogInfo, ChartKind, ChartUnit};
pub use columns::{ColumnPickerAction, ColumnToggleView};
pub use file_occupation::{FileOccupationAction, FileOccupationMode, FileOccupationView};
pub use hardware_view::HardwareView;
pub use history_bookmarks::{HistoryBookmarkRow, PerformanceBookmarkAction};
pub use leaderboard_evolution::{LeaderboardAction, LeaderboardEvolutionView};
use overlay::OverlayInfo;
pub use perf::PerfDetailView;
pub use perf::UsageEntryView;
use perf::smart::SmartInspectTarget;
pub use perf::smart::{
    SmartAction, SmartDetails, SmartEvidence, SmartFact, SmartFactKind, SmartLease, SmartTone,
};
pub use port_browser::{PortBrowserAction, PortBrowserMode, PortBrowserView};
pub use process_labels::{ProcessLabelAction, ProcessLabelEditorView};
pub use process_menu::{
    ProcCopyField, ProcessAction, ProcessActionAvailability, ProcessActionGroup, ProcessActionItem,
    ProcessActionMenu, ProcessActionOutcome, ProcessCopy, ProcessCopyStatus,
};
use process_table::ProcessTreeState;
pub use process_table::{ProcessPage, ProcessPick};
pub use process_table::{ProcessRowTarget, ProcessTreeCell, ProcessView};
use properties::PropertiesState;
pub use properties::{
    InsightDirection, InsightPage, InsightState, ProcessInsightView, ProcessProperties,
    PropertiesAction, PropertiesLease,
};
use saved_views::SavedViewsState;
pub use saved_views::{
    SavedViewRowView, SavedViewsAction, SavedViewsCopyOutcome, SavedViewsDocument,
    SavedViewsHostIntent, SavedViewsLease, SavedViewsMove,
};
pub use series::GpuEngineLaneView;
pub use service_details::{
    ServiceColumn, ServiceControlBlock, ServiceControls, ServiceDetailSection, ServiceDetailsLease,
    ServiceDetailsView, ServiceFilter, ServiceLogAction, ServiceLogControl, ServiceLogCopyFeedback,
    ServiceLogLine, ServiceLogSource, ServiceLogView, ServicesSourceNotice,
};
use settings_axes::SettingsInfo;
pub use snapshot_diff::{SnapshotDiffAction, SnapshotDiffView};
pub use startup::{BootComparison, BootSegmentView, StartupEvidenceView};
pub use system::{
    DashboardCard, DashboardView, SYSTEM_SECTIONS, SystemChoice, SystemGroup, SystemIntent,
    SystemPlan, SystemRow, SystemTone, section_label_key, section_token,
};
pub use workbench::{WorkbenchAction, WorkbenchCapabilityView, WorkbenchView};

use crate::theme_binding::AppearanceBinding;
use crate::ui::toast::ToastReceipt;
use affinity::{AffinityStamp, AffinityView};
use app_history::HistoryView;
use performance_replay::{PerformancePresentation, PerformanceReplayView};
use resource_limits::{ResourceLimitsDrafts, ResourceLimitsStamp, ResourceLimitsView};

use std::sync::Arc;
use std::time::{Instant, SystemTime};

use taskforest_contract::RequestId;
use taskforest_core::config::Config;
use taskforest_core::core::appearance::DesktopAppearance;
use taskforest_core::core::process::{ProcessBatchAction, ProcessBatchHistory};
use taskforest_core::core::services::ServiceStatus;
use taskforest_core::core::startup::BootTimeline;
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::leaderboard_evolution::LeaderboardEvolutionController;
use taskmanager_application::snapshot_diff::SnapshotDiffController;
use taskmanager_shell::presentation::gpu_chart_metric::GpuChartMetricProjection;
use taskmanager_shell::{InfoSortCol, InventoryRowAnchor, SortDir};

use snapshot_diff::{SnapshotDiffExportSlot, TraceExportSlot};
use taskforest_core::core::{
    smart::SmartSelfTestKind,
    time::{LocalTimeRulesObservation, unix_millis},
};
use taskmanager_app_host::{DiagnosticBundleClient, HistoryFrontendRuntime, SnapshotExportClient};
use taskmanager_application::diagnostics::{DiagnosticBundleSession, DiagnosticBundleUiState};
use taskmanager_application::{
    AppAction, AppPage, ConfigClient, ConfirmationKind, DesktopAppearanceEvent, PlatformClient,
    first_run::FirstRunController,
    i18n::t,
    snapshot_export::SnapshotExportSession,
    system_timeline::{SystemHistoryWindow, SystemPageSection, TimelineSelection},
};
use taskmanager_shell::presentation::smart::self_test_intent;
use taskmanager_shell::{ProcessRowAnchor, ShellApp, StartupStatusFilter};

/// Maximum process rows the root surface binds per tick.
pub const MAX_ROWS: usize = 60;

pub use devices::{SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, SessionStatus};
pub use global::{GlobalAction, GlobalPanel, RunTaskAvailability};

/// Shared shell pages presented by the NSH hosts.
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
    /// Absolute position in the filtered and sorted shell projection, not
    /// the index within this bound page. Never sufficient to act on a row.
    pub index: usize,
    /// Exact provider identity and projection generation. Unverified rows
    /// remain readable but cannot be selected for actions.
    pub anchor: Option<ProcessRowAnchor>,
    pub focused: bool,
    pub marked: bool,
    pub pid: u32,
    pub name: String,
    /// Pre-formatted data cells for every non-Name contract column, in
    /// canonical token order. Missing facts render as the shared dash —
    /// never a fabricated zero — mirroring GPUI's `RowCellText`.
    pub cells: Vec<(&'static str, String)>,
    /// Typed-zero flags aligned with `cells` (gray-zero dimming).
    pub zero: Vec<bool>,
    pub spark: String,
    pub tree: Option<ProcessTreeCell>,
}

/// One visible process-table column resolved for the root surface:
/// contract token, owner-locale label key, live width in points, and
/// the contract's resize/alignment facts.
#[derive(Clone, Debug, PartialEq)]
pub struct ColView {
    pub token: &'static str,
    pub label_key: &'static str,
    /// Localized heading, including the current direction on the sorted column.
    pub heading: String,
    pub sorted: bool,
    pub width: f32,
    pub resizable: bool,
    pub numeric: bool,
}

/// One bound row on a list page (services, startup entries, sessions).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRow {
    /// Provider identity and shell projection for delayed inventory hits.
    pub anchor: Option<InventoryRowAnchor>,
    pub key: String,
    pub title: String,
    pub detail: String,
    /// Separate Startup/Users cells; other list surfaces keep their detail.
    pub inventory_facts: Option<InventoryFacts>,
    /// Services only: the distinct native status column (detail is the description).
    pub service_status: Option<ServiceStatus>,
    /// Startup entries only: the current enabled state (toggle target).
    pub enabled: bool,
}

/// The complete per-tick projection the root renders. Every field is a
/// typed shell fact or an honest absence.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewModel {
    local_bar: LocalBar,
    pub status: SessionStatus,
    warmup: Option<warmup::Phase>,
    pub error: Option<String>,
    /// Shared shell feedback line (window capture, persistence, source notices).
    pub feedback_line: String,
    pub page: PageKind,
    pub rows: Vec<ProcRow>,
    pub process_page: ProcessPage,
    pub process_view: ProcessView,
    pub services: Vec<ListRow>,
    pub startup: Vec<ListRow>,
    pub inventory_controls: InventoryControls,
    pub inventory_sort: Option<(InfoSortCol, SortDir)>,
    pub startup_status_line: String,
    pub inventory_empty: Option<String>,
    /// Active Startup status-filter token (`all`/`enabled`/`disabled`).
    pub startup_filter: String,
    /// Degraded-source explanation on the Startup page; `None` when every
    /// source is Available/Empty.
    pub startup_source_notice: Option<String>,
    /// Whether the Startup source notice offers a Refresh retry (owner
    /// retry policy, GPUI parity).
    pub startup_source_retryable: bool,
    /// Boot critical-chain timeline: untimed/collapsed text lines, the
    /// total measured span, and graphical waterfall segments;
    /// empty/`None` until typed evidence arrives.
    pub startup_evidence: Option<StartupEvidenceView>,
    pub startup_boot_lines: Vec<String>,
    pub startup_boot_total_ms: Option<u64>,
    pub startup_boot_segments: Vec<BootSegmentView>,
    /// Active Services status-filter token (`all`/`active`/`inactive`/`failed`).
    pub service_filter: String,
    pub services_source: Option<ServicesSourceNotice>,
    pub services_empty: Option<&'static str>,
    pub service_sort: Option<(InfoSortCol, SortDir)>,
    pub service_controls: ServiceControls,
    /// Localized snapshot-export notice line (queued/busy/failed/done,
    /// GPUI System page parity); `None` when idle.
    pub snapshot_export_notice: Option<String>,
    pub sessions: Vec<ListRow>,
    /// Merged sessions-source banner text (GPUI generic source notice);
    /// `None` when every sessions source answered.
    pub sessions_source_notice: Option<String>,
    /// Whether the sessions source notice offers a Refresh retry.
    pub sessions_source_retryable: bool,
    /// Users action-bar status line: typed session outcome feedback, or
    /// the selection hint when no outcome is pending.
    pub session_status_line: String,
    /// Active System-page section token (`dashboard`/`hardware`/`health`,
    /// GPUI pill order) and its text body.
    pub system_section: String,
    /// Clipboard/report compatibility text, never a fallback System renderer.
    pub system_body: String,
    pub dashboard: Option<DashboardView>,
    pub system_health: Vec<SystemGroup>,
    /// Structured Hardware body for the graphical card rendering
    /// while the Hardware section is active; `None` otherwise (the
    /// text body above stays the copy/export source).
    pub hardware_view: Option<HardwareView>,
    /// Active dashboard history window pill id (`history-15m` …) and
    /// its localized coverage line (GPUI window-controls row).
    pub dashboard_window: String,
    pub dashboard_coverage: String,
    /// Dashboard metric window + readout selection tokens (GPUI
    /// `DashboardMetricWindow` + `TimelineSelection` parity): the
    /// visible metric ids in product order, paging availability, and
    /// the selected metric/statistic ids.
    pub dashboard_visible_metrics: Vec<String>,
    pub dashboard_can_page_previous: bool,
    pub dashboard_can_page_next: bool,
    pub dashboard_selection_metric: String,
    pub dashboard_selection_latest: bool,
    pub overlay: Option<OverlayInfo>,
    /// Service, startup or user window in filtered order; same bounds
    /// convention as process_page. list_cursor always indexes this slice.
    pub list_page: ProcessPage,
    /// usize::MAX means no selection; a visible neighbor is not a fallback.
    pub list_cursor: usize,
    /// System-information text while the frontend-local About surface is
    /// open (mirrors GPUI `WindowSurface::SystemAbout`); `None` when closed.
    pub about: Option<String>,
    /// Durable replay status and rows; unobserved peaks remain missing.
    pub history: Arc<HistoryView>,
    pub snapshot_diff: Arc<SnapshotDiffView>,
    pub leaderboard_evolution: Arc<LeaderboardEvolutionView>,
    pub performance_replay: Arc<PerformanceReplayView>,
    /// Settings surface state while the frontend-local Settings bar is
    /// open; `None` when closed.
    pub settings: Option<SettingsInfo>,
    /// Persisted skin token from the owner configuration snapshot; the
    /// root applies the matching owner palette when it changes.
    /// Combined `skin|ui_font|mono_font` theme key from the snapshot.
    pub appearance: AppearanceBinding,
    /// Owner UI-size body font size and row-density line height.
    pub ui_font_size: f32,
    pub density_line_height: f32,
    /// Persisted motion token for dialog animation selection.
    pub motion_token: String,
    /// Persisted text-rendering token (owner config vocabulary).
    pub text_rendering: String,
    /// Visible process-table columns in the shared band order (hidden
    /// columns removed and current drag previews resolved).
    pub columns: Vec<ColView>,
    /// Column-visibility toggles while the columns bar is open
    /// (`None` closed; GPUI columns-dropdown parity).
    pub column_toggles: Option<Vec<ColumnToggleView>>,
    /// Total table content width in points for the horizontal band.
    ///
    /// This is the band's FLOOR: every visible column at its content width,
    /// with the identity column at its own floor. A host that knows how much
    /// room its table slot has flexes the identity column into the remainder
    /// (see [`columns::ColumnBand`]), so the painted band grows with the slot
    /// while the fixed columns keep their content widths.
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
    /// Shared rolling window and display preferences; the pointer itself
    /// belongs to each native canvas and never crosses a window boundary.
    pub chart_capacity: usize,
    pub chart_units: UnitPreferences,
    pub(crate) headline_clock: chart::ChartClock,
    /// Disk chart currently shows a selected device's activity %
    /// (peak 100) instead of the aggregate MiB/s rate.
    pub disk_peak100: bool,
    /// The shell's active point-of-action feedback notice, projected once
    /// so the floating desktop toast does not re-derive its severity.
    pub feedback_toast: Option<ToastReceipt>,
    /// Containers surface text while its bar is open.
    pub containers: Option<String>,
    /// The containers surface's typed rows while its bar is open.
    pub container_surface: Option<ContainerSurface>,
    /// System-health surface text while its bar is open.
    pub health: Option<String>,
    /// Present only while the frozen target is still live.
    pub properties: Option<Arc<ProcessProperties>>,
    /// The Applications action menu bound to the exact rendered selection.
    pub process_menu: Option<Arc<ProcessActionMenu>>,
    /// Active-alert rows while the frontend-local Alerts surface is
    /// open; `None` when closed.
    pub alerts: Option<Vec<ListRow>>,
    /// Alert-rules manager rows while its bar is open; `None` when closed.
    pub alert_rules: Option<Vec<AlertRuleRowView>>,
    /// Localized alert-rule transfer feedback line while pending
    /// display (export/import outcome); `None` when idle.
    pub alert_transfer_feedback: Option<String>,
    /// Live Event Center document; LocalBar owns its presence.
    pub event_center: Option<Arc<EventCenterDocument>>,
    /// Unread alert transitions, even while the inspector is closed.
    pub alert_events_unread: usize,
    /// The shared Saved Views review only while its panel owns input.
    pub saved_views: Option<Arc<SavedViewsDocument>>,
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
    /// Competitive-parity workbench view while its inspector is open.
    pub workbench: Option<WorkbenchView>,
    /// File-occupation reverse-lookup workflow while its inspector is open.
    pub file_occupation: Option<FileOccupationView>,
    /// Port/connection browser workflow while its inspector is open.
    pub port_browser: Option<PortBrowserView>,
    /// Capabilities of the installed UI integration, not demo outcomes.
    pub run_task_availability: RunTaskAvailability,
    pub repository_available: bool,
    /// Selected-service details text while the ServiceDetails bar is open.
    pub service_details: Option<ServiceDetailsView>,
    /// Run-task draft, its typed submission error, and affinity state text.
    pub run_task_active: bool,
    pub run_draft: String,
    pub run_error: Option<String>,
    pub affinity: Option<AffinityView>,
    pub resource_limits: Option<ResourceLimitsView>,
    pub selected_pid: Option<u32>,
    pub selected_summary: Option<String>,
    pub selected_detail: Option<String>,
    pub search_query: String,
    pub search_active: bool,
    /// Active Applications process-status filter token
    /// (`all`/`running`/`sleeping`/`stopped`/`zombie`/`other`).
    pub proc_status_filter: String,
    /// Transient process-action feedback line (copy outcome / no-name
    /// search) for the Applications action bar; `None` when idle.
    pub proc_action_feedback: Option<String>,
    pub cpu_spark: String,
    pub mem_spark: String,
    /// Capacity-bounded live history feeding the Performance canvases.
    pub cpu_series: Vec<f32>,
    pub mem_series: Vec<f32>,
    /// The single detached chart window's read-only projection.
    pub chart_dialog: Option<ChartDialogInfo>,
    /// The shell's selected GPU family and availability. With no GPU
    /// selection the history is the host utilization aggregate.
    pub gpu_metric: Option<GpuChartMetricProjection>,
    pub gpu_series: Vec<f32>,
    /// Selected-GPU memory-utilization history samples (percent,
    /// NaN gaps) for the compact GPU memory chart; empty unless a GPU
    /// device is selected and a memory counter pair was observed.
    pub gpu_memory_series: Vec<f32>,
    /// Network throughput: host bytes/s or selected device in decimal MB/s.
    pub net_series: Vec<f32>,
    /// Host throughput (MiB/s) or selected disk activity (%).
    pub disk_series: Vec<f32>,
    /// Selected-disk read/write throughput lanes (decimal MB/s graph
    /// coordinates); empty unless a disk device is selected.
    pub disk_read_series: Vec<f32>,
    pub disk_write_series: Vec<f32>,
    /// Selected-adapter receive/transmit lanes (decimal MB/s); empty
    /// unless a network device is selected.
    pub net_rx_series: Vec<f32>,
    pub net_tx_series: Vec<f32>,
    /// Shared lane ceilings (GPUI dual-headline max): the greater finite
    /// peak floored at 1.0, with the network link-speed ceiling when
    /// dynamic scaling is off.
    pub disk_lane_peak: f32,
    pub net_lane_peak: f32,
    /// Swap-usage percentage series (memory swap headline lane) and its
    /// presence gate (swap total observed above zero).
    pub swap_series: Vec<f32>,
    pub has_swap: bool,
    /// Per-logical-core utilization tails for the CPU per-core grid.
    pub per_core_series: Vec<Vec<f32>>,
    /// Selected battery capacity % / power W and selected fan RPM /
    /// companion temperature series (empty unless that device is selected).
    pub battery_series: Vec<f32>,
    pub battery_power_series: Vec<f32>,
    pub fan_series: Vec<f32>,
    pub fan_temperature_series: Vec<f32>,
    /// Fan headline peak: greatest finite RPM sample floored at 1000.
    pub fan_peak: f32,
    /// Per-engine GPU lanes for the selected GPU.
    pub gpu_engine_series: Vec<GpuEngineLaneView>,
    /// Aggregate throughput lane for the selected disk (dual headline).
    pub disk_aggregate_series: Vec<f32>,
    /// Partition panel body lines for the selected disk (GPUI lower band).
    pub disk_partition_lines: Vec<String>,
    /// Directory-usage panel body lines for the selected disk.
    pub disk_usage_lines: Vec<String>,
    /// Directory-usage scan controls for the selected disk: visible mount
    /// targets, whether its own scan is running, and drillable entries.
    pub disk_usage_mounts: Vec<String>,
    pub disk_usage_scanning: bool,
    pub disk_usage_entries: Vec<UsageEntryView>,
    /// Read-only SMART action from the current Performance disk generation.
    pub smart_entry: Option<SmartLease>,
    /// Inspector for the frozen disk, including an unavailable target.
    pub smart_details: Option<SmartDetails>,
    /// Selected-device detail-page projection (title/vital/stats/footer).
    pub perf_detail: Option<PerfDetailView>,
    pub total_processes: Option<usize>,
    /// Process-page aggregate diagnostic line (uninterruptible-sleep
    /// count and share) mirroring the GPUI page subtitle; `None` when
    /// the inventory has not arrived or is empty.
    pub uninterruptible_summary: Option<String>,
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
    warmup_started: Instant,
    feedback_tick: Instant,
    replay_tick: Instant,
    failed: Option<String>,
    list_selection: ListSelection,
    appearance: DesktopAppearance,
    history: HistoryFrontendRuntime,
    history_page: usize,
    snapshot_diff: SnapshotDiffController,
    leaderboard_evolution: LeaderboardEvolutionController,
    performance_presentation: PerformancePresentation,
    smart_inspect: Option<SmartInspectTarget>,
    config: Option<ConfigClient>,
    config_snapshot: Arc<Config>,
    local_bar: LocalBar,
    signal_review: Option<signal_review::SignalReview>,
    run_draft: String,
    run_error: Option<String>,
    affinity_draft: Option<(AffinityStamp, String)>,
    resource_limits_drafts: Option<(ResourceLimitsStamp, ResourceLimitsDrafts)>,
    workbench: workbench::WorkbenchState,
    file_occupation: file_occupation::FileOccupationState,
    port_browser: port_browser::PortBrowserState,
    details: PropertiesState,
    process_tree: ProcessTreeState,
    first_run: FirstRunController,
    diag_session: Option<DiagnosticBundleSession<DiagnosticBundleClient>>,
    diag_state: Option<DiagnosticBundleUiState>,
    service_log_export: Option<DiagnosticBundleSession<DiagnosticBundleClient>>,
    service_log_export_notice: Option<String>,
    snapshot_export: Option<SnapshotExportSession<SnapshotExportClient>>,
    snapshot_export_notice: Option<String>,
    trace_export: TraceExportSlot,
    snapshot_diff_export: SnapshotDiffExportSlot,
    proc_action_feedback: Option<String>,
    batch_history: ProcessBatchHistory,
    last_recorded_batch_request: Option<RequestId>,
    alert_transfer_feedback: Option<String>,
    events: EventCenterState,
    saved_views: SavedViewsState,
    chart: Option<chart::ChartTarget>,
    col_drag: Option<columns::ColDrag>,
    col_preview: Option<(&'static str, f32)>,
    local_time_rules: LocalTimeRulesObservation,
    startup_page_applied: bool,
    service_filter: ServiceFilter,
    startup_filter: StartupStatusFilter,
    startup_query: String,
    startup_boot_baseline: Option<BootTimeline>,
    service_log_copy_feedback: Option<ServiceLogCopyFeedback>,
    service_details_opening: u64,
    window_capture: window_capture::NshWindowCaptureRuntime,
    system_section: SystemPageSection,
    dashboard_window: SystemHistoryWindow,
    dashboard_first_metric: usize,
    dashboard_selection: TimelineSelection,
    selected_device: Option<String>,
    sidebar_drag: Option<(f32, f32)>,
    sidebar_preview: Option<f32>,
    sidebar_edit: bool,
}

impl Session {
    fn with_defaults(
        mut shell: ShellApp,
        platform: Option<PlatformClient>,
        demo: bool,
        failed: Option<String>,
    ) -> Self {
        let config_snapshot = Arc::new(Config::default());
        shell.set_history_capacity(config_snapshot.graph_data_points as usize);
        // The shell's historical numeric cursor is not a selection in the
        // canonical NSH tree, even if a fixture already has process data.
        shell.clear_process_selection();
        let mut session = Self {
            shell,
            platform,
            demo,
            warmup_started: Instant::now(),
            feedback_tick: Instant::now(),
            replay_tick: Instant::now(),
            failed,
            list_selection: ListSelection::Position(0),
            appearance: DesktopAppearance::default(),
            history: HistoryFrontendRuntime::default(),
            history_page: 0,
            snapshot_diff: SnapshotDiffController::default(),
            leaderboard_evolution: LeaderboardEvolutionController::default(),
            performance_presentation: PerformancePresentation::default(),
            smart_inspect: None,
            config: None,
            config_snapshot,
            local_bar: LocalBar::None,
            signal_review: None,
            run_draft: String::new(),
            run_error: None,
            affinity_draft: None,
            resource_limits_drafts: None,
            workbench: workbench::WorkbenchState::default(),
            file_occupation: file_occupation::FileOccupationState::default(),
            port_browser: port_browser::PortBrowserState::default(),
            details: PropertiesState::default(),
            process_tree: ProcessTreeState::default(),
            first_run: FirstRunController::from_observation(None),
            diag_session: None,
            diag_state: None,
            service_log_export: None,
            service_log_export_notice: None,
            snapshot_export: None,
            snapshot_export_notice: None,
            trace_export: TraceExportSlot::default(),
            snapshot_diff_export: SnapshotDiffExportSlot::default(),
            proc_action_feedback: None,
            batch_history: ProcessBatchHistory::default(),
            last_recorded_batch_request: None,
            alert_transfer_feedback: None,
            events: EventCenterState::default(),
            saved_views: SavedViewsState::default(),
            chart: None,
            col_drag: None,
            col_preview: None,
            local_time_rules: LocalTimeRulesObservation::unsupported(0),
            startup_page_applied: false,
            service_filter: ServiceFilter::All,
            startup_filter: StartupStatusFilter::All,
            startup_query: String::new(),
            startup_boot_baseline: None,
            service_log_copy_feedback: None,
            service_details_opening: 0,
            window_capture: window_capture::NshWindowCaptureRuntime::default(),
            system_section: SystemPageSection::Dashboard,
            dashboard_window: SystemHistoryWindow::FifteenMinutes,
            dashboard_first_metric: 0,
            dashboard_selection: TimelineSelection::default(),
            selected_device: None,
            sidebar_drag: None,
            sidebar_preview: None,
            sidebar_edit: false,
        };
        if session.shell.page() == AppPage::Applications {
            session.reset_tree_cursor();
        }
        session
    }

    pub const fn live_enabled(&self) -> bool {
        !self.demo && self.failed.is_none()
    }

    fn advance_process_receipt_tick(&mut self, now: Instant) {
        let elapsed = now.saturating_duration_since(self.feedback_tick);
        self.feedback_tick = now;
        if self.shell.feedback_notice().is_some() {
            self.shell.advance_feedback_time(elapsed);
        }
    }

    fn advance_replay_tick(&mut self, now: Instant) {
        let elapsed = now.saturating_duration_since(self.replay_tick);
        self.replay_tick = now;
        if elapsed.is_zero() {
            return;
        }
        let elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        self.advance_replay_playback(elapsed_ms);
        self.advance_leaderboard_playback(elapsed_ms);
    }

    /// Fold every pending platform batch into the shell. Live mode only;
    /// bounded and non-blocking by construction (`try_drain`).
    pub fn drain(&mut self) {
        let now = Instant::now();
        self.advance_process_receipt_tick(now);
        self.advance_replay_tick(now);
        if let Some(result) = self
            .diag_session
            .as_mut()
            .and_then(|session| session.drain().into_iter().next())
            && let Some(state) = self.diag_state.as_mut()
        {
            state.complete(result);
        }
        if let Some(result) = self
            .service_log_export
            .as_mut()
            .and_then(|session| session.drain().into_iter().next())
        {
            self.service_log_export_notice = Some(match result.result {
                Ok(()) => t("svc.logs_exported")
                    .replace("{path}", &result.destination.display().to_string()),
                Err(error) => format!("{}: {}", t("svc.logs_export_failed"), error),
            });
        }
        self.drain_snapshot_export();
        self.drain_trace_export();
        self.drain_snapshot_diff_export();
        self.drain_window_capture_completions();
        self.drain_history_io();
        self.drain_config();
        let Some(mut platform) = self.platform.take() else {
            self.reconcile_gpu_metric();
            self.reconcile_list_selection();
            self.reconcile_properties();
            self.reconcile_process_selection();
            return;
        };
        self.shell
            .apply_capability_snapshot(platform.capabilities().snapshot());
        if let Ok(batch) = platform.try_drain() {
            self.first_run.fold_batch(&batch);
            if let Some(event) = batch.desktop_appearance_events.last() {
                let DesktopAppearanceEvent::Snapshot(snapshot) = &event.event;
                self.appearance = snapshot.value;
            }
            self.observe_on_demand_batch(&batch);
            self.shell.apply_platform_batch(batch);
        }
        if !self.shell.paused() {
            platform.set_telemetry_interval(self.shell.telemetry_interval());
            let _ = platform.run_scheduled_refresh(unix_millis(SystemTime::now()));
        }
        self.platform = Some(platform);
        self.rescan_after_socket_control();
        self.drain_inventory_refreshes();
        self.reconcile_gpu_metric();
        self.reconcile_list_selection();
        self.reconcile_properties();
        self.reconcile_process_selection();
        self.drain_alert_notifications();
        self.record_completed_batch();
        self.poll_service_log_follow();
        self.record_snapshot_history();
    }

    fn close_bar(&mut self, bar: LocalBar) {
        if self.local_bar == bar {
            self.local_bar = LocalBar::None;
        }
    }

    /// Arm the shared end-task confirmation for the selected row.
    pub fn request_end_task(&mut self) {
        if !self.process_actions_available()
            || !self.shell.process_control_availability().is_ready()
        {
            return;
        }
        if self.shell.selected_identities().len() > 1 {
            self.request_process_batch(ProcessBatchAction::End);
        } else {
            self.act(AppAction::RequestEndTask);
        }
    }

    /// Arm the SMART self-test confirmation for the cursor disk. The
    /// owner intent freeze rejects unsupported or stale-generation
    /// devices; confirmation then runs the shared overlay flow.
    pub fn request_smart_test(&mut self) {
        if self.shell.page() != AppPage::Performance || !self.base_page_owns_input() {
            return;
        }
        // The Performance sidebar is keyed by stable device identity, not
        // the inventory cursor. Using list_cursor here could arm a test for
        // a different disk after a sidebar selection or persisted reorder.
        let Some(disk) = self.selected_storage_disk().cloned() else {
            return;
        };
        if let Some(intent) = self_test_intent(&disk, SmartSelfTestKind::Short) {
            let _ = self.shell.arm_smart_self_test(intent);
        }
    }

    /// Confirm the pending shared overlay, routing by kind to the one
    /// shell confirm seam per kind (the only path to a platform effect).
    pub fn confirm_overlay(&mut self) {
        // Only the rendered Event Center review can authorize a local
        // history clear. An older unrelated platform dialog cannot do it.
        if self.events.reviewing() {
            return;
        }
        if self.signal_review.is_some() {
            let effect = self.confirm_signal_effect();
            self.queue(effect);
            return;
        }
        if !self.inventory_confirmation_current() {
            self.dismiss_overlay();
            return;
        }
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
            Some(ConfirmationKind::SocketDisconnect) => self.confirm_socket_disconnect_overlay(),
            None => {}
        }
    }

    /// Dismiss the pending shared overlay without submitting anything.
    pub fn dismiss_overlay(&mut self) {
        if self.signal_review.take().is_none() && !self.events.cancel_review() {
            self.act(AppAction::DismissOverlay);
        }
    }
}

#[cfg(test)]
#[path = "../tests/headless/bridge_tests.rs"]
mod tests;
