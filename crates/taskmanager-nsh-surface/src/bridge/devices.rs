//! Performance sidebar state for the bridge: selected device,
//! sidebar width drag and edit mode. Selection and drag
//! are frontend-local presence state (GPUI keeps the same state
//! window-local); the width persists through the owner config.

use taskmanager_ui_contract::presentation::vocabulary::PERFORMANCE_SIDEBAR_MAX_WIDTH;

use taskforest_core::core::config::sidebar::{move_sidebar_order, set_sidebar_override};
use taskforest_core::core::identity::DeviceId;
use taskforest_core::core::metrics::NetworkAdapterType;
use taskforest_core::core::metrics::SystemSnapshot;
use taskmanager_telemetry_store::{
    CorrelatedMetricSample, CorrelatedSystemTelemetryHistory, DeviceMetricHistory,
};

use std::time::SystemTime;

use taskforest_core::core::time::unix_millis;
use taskmanager_app_host::{HistoryFrontendRuntime, NativeAppHost};
use taskmanager_application::diagnostics::DiagnosticBundleSession;
use taskmanager_application::first_run::FirstRunController;
use taskmanager_application::snapshot_diff_export::SnapshotDiffExportSession;
use taskmanager_application::snapshot_export::SnapshotExportSession;
use taskmanager_application::system_timeline::SystemHistoryWindow;
use taskmanager_application::trace_export::TraceExportSession;
use taskmanager_application::window_capture::WindowCaptureSession;
use taskmanager_application::{AppAction, AppPage, PlatformClient, PlatformEffect, RefreshRequest};
use taskmanager_shell::fixture;
use taskmanager_shell::{ShellApp, queue_effect};

use super::Session;
use super::captions::sidebar_devices;
use super::cells::SidebarDeviceView;
use super::event_fixture::seed_event_history;

/// Sidebar width floor mirroring GPUI's load clamp.
pub const SIDEBAR_MIN_WIDTH: f32 = 200.0;
/// Sidebar width ceiling (ui-contract presentation vocabulary).
pub const SIDEBAR_MAX_WIDTH: f32 = PERFORMANCE_SIDEBAR_MAX_WIDTH;

impl Session {
    /// Toggle sidebar edit mode (transient frontend-local state).
    pub fn toggle_sidebar_edit(&mut self) {
        self.sidebar_edit = !self.sidebar_edit;
    }

    /// Flip one device's effective visibility through a concrete
    /// override (the edit-mode Show/Hide affordance).
    pub fn toggle_device_override(&mut self, key: &str) {
        let Some(row) = self
            .sidebar_devices_including_hidden()
            .into_iter()
            .find(|row| row.key == key)
        else {
            return;
        };
        let next = !row.visible;
        self.mutate_config(|config| {
            set_sidebar_override(&mut config.sidebar_device_overrides, key, next);
        });
    }

    /// Move one device up/down in the persisted sidebar order.
    pub fn move_device(&mut self, key: &str, up: bool) {
        let live: Vec<String> = self
            .sidebar_devices_including_hidden()
            .into_iter()
            .map(|row| row.key)
            .collect();
        let delta = if up { -1 } else { 1 };
        let Some(order) =
            move_sidebar_order(&live, &self.config_snapshot.sidebar_order, key, delta)
        else {
            return;
        };
        self.mutate_config(|config| config.sidebar_order = order);
    }

    fn sidebar_devices_including_hidden(&self) -> Vec<SidebarDeviceView> {
        let store = self.shell.projection();
        let snapshot = store.snapshot.as_ref();
        let timeline = self
            .shell
            .system_timeline_series(SystemHistoryWindow::SixtyMinutes);
        let units = super::properties::unit_prefs(&self.config_snapshot);
        sidebar_devices(
            snapshot,
            &self.config_snapshot,
            units,
            &self.shell,
            &timeline.cpu_percent,
            &timeline.memory_percent,
            true,
        )
    }

    /// Select one sidebar device by owner key (`cpu`, `disk:<id>`, …).
    pub fn select_device(&mut self, key: &str) {
        self.selected_device = Some(key.to_owned());
        self.reconcile_gpu_metric();
    }

    /// Nudge the persisted sidebar width by one host-defined step. This is
    /// the keyboard/accessibility counterpart to the pointer drag and shares
    /// the same 0.6.x clamp and config owner.
    pub fn resize_sidebar_by(&mut self, delta: f32) {
        if !delta.is_finite() {
            return;
        }
        self.cancel_sidebar_drag();
        let next = (self.sidebar_width() + delta).clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
        self.mutate_config(|config| config.sidebar_width = next);
    }

    /// Compose a session over an existing shell projection and platform
    /// client. Hosts with their own composition root and behavior tests use
    /// this seam; [`Session::live_or_failed`] remains the production shortcut.
    #[must_use]
    pub fn with_platform(shell: ShellApp, platform: PlatformClient) -> Self {
        Self::with_defaults(shell, Some(platform), false, None)
    }

    /// Live session over the app-host composition seam. On failure the
    /// returned session carries the typed failure instead of panicking.
    #[must_use]
    pub fn live_or_failed() -> Self {
        let host = NativeAppHost::production();
        match host.spawn_client() {
            Ok(mut platform) => {
                let mut shell = ShellApp::new();
                let mut history = HistoryFrontendRuntime::default();
                history.install_connector(host.history_frontend_connector());
                let config = host.config_client().ok();
                let diag_session = host
                    .diagnostic_bundle_client()
                    .ok()
                    .map(DiagnosticBundleSession::new);
                let service_log_export = host
                    .diagnostic_bundle_client()
                    .ok()
                    .map(DiagnosticBundleSession::new);
                let snapshot_export = host
                    .snapshot_export_client()
                    .ok()
                    .map(SnapshotExportSession::new);
                let trace_export = host.trace_export_client().ok().map(TraceExportSession::new);
                let snapshot_diff_export = host
                    .snapshot_diff_export_client()
                    .ok()
                    .map(SnapshotDiffExportSession::new);
                let mut window_capture = super::window_capture::NshWindowCaptureRuntime::default();
                if let Ok(client) = host.window_capture_client() {
                    window_capture.install_with(|| WindowCaptureSession::new(client));
                }
                let mut first_run = FirstRunController::from_observation(None);
                first_run.observe(Some(&mut platform), unix_millis(SystemTime::now()));
                queue_effect(
                    &mut shell,
                    &mut platform,
                    PlatformEffect::ObserveDesktopAppearance,
                );
                queue_effect(
                    &mut shell,
                    &mut platform,
                    PlatformEffect::Refresh(RefreshRequest::Dashboard),
                );
                let mut session = Self::with_defaults(shell, Some(platform), false, None);
                session.history = history;
                session.config = config;
                session.diag_session = diag_session;
                session.service_log_export = service_log_export;
                session.snapshot_export = snapshot_export;
                session.trace_export.session = trace_export;
                session.snapshot_diff_export.session = snapshot_diff_export;
                session.window_capture = window_capture;
                session.first_run = first_run;
                session.local_time_rules = host.local_time_rules();
                session
            }
            Err(error) => Self::failed(error.to_string()),
        }
    }

    /// Resolved sidebar width in points: live drag preview wins, then
    /// the persisted width clamped to the shared band; non-finite or
    /// below-floor values fall back to the 260px serde default.
    #[must_use]
    pub fn sidebar_width(&self) -> f32 {
        if let Some(preview) = self.sidebar_preview {
            return preview;
        }
        let persisted = self.config_snapshot.sidebar_width;
        if persisted.is_finite() && persisted >= SIDEBAR_MIN_WIDTH {
            persisted.min(SIDEBAR_MAX_WIDTH)
        } else {
            260.0
        }
    }

    /// Begin a sidebar width drag at root-view x `page_x`.
    pub fn begin_sidebar_drag(&mut self, page_x: f32) {
        self.begin_sidebar_drag_at(page_x, self.sidebar_width());
    }

    /// Start at the allocated rail width, not a saved preference the
    /// current window may be too small to display.
    pub fn begin_sidebar_drag_at(&mut self, page_x: f32, rendered_width: f32) {
        self.cancel_sidebar_drag();
        if page_x.is_finite() && rendered_width.is_finite() {
            self.sidebar_drag = Some((page_x, rendered_width));
        }
    }

    /// A lost pointer or a cancelled gesture must not persist the preview.
    pub fn cancel_sidebar_drag(&mut self) {
        self.sidebar_drag = None;
        self.sidebar_preview = None;
    }

    /// Move the sidebar drag to root-view x `page_x` (preview only).
    pub fn drag_sidebar_to(&mut self, page_x: f32) {
        if page_x.is_finite()
            && let Some((anchor, start)) = self.sidebar_drag
        {
            let width = (start + (page_x - anchor))
                .clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH.max(SIDEBAR_MIN_WIDTH));
            self.sidebar_preview = Some(width);
        }
    }

    /// End the sidebar drag, persisting the preview width.
    pub fn end_sidebar_drag(&mut self) {
        self.sidebar_drag = None;
        if let Some(width) = self.sidebar_preview.take() {
            self.mutate_config(|config| config.sidebar_width = width);
        }
    }
}

pub(super) fn network_category(adapter: NetworkAdapterType) -> &'static str {
    use NetworkAdapterType;
    match adapter {
        NetworkAdapterType::Ethernet => "settings.network_wired",
        NetworkAdapterType::WiFi => "settings.network_wireless",
        NetworkAdapterType::Vpn => "settings.network_vpn",
        NetworkAdapterType::Virtual => "settings.network_virtual",
        NetworkAdapterType::Unknown | NetworkAdapterType::Loopback | NetworkAdapterType::Other => {
            "settings.network_other"
        }
    }
}

pub(super) const DECIMAL_BYTES_PER_MEGABYTE: f64 = 1_000_000.0;

pub(super) fn f32_samples(samples: &[CorrelatedMetricSample<f32>]) -> Vec<f32> {
    samples
        .iter()
        .map(|sample| match (sample.measured_at_ms, sample.value) {
            (Some(_), Some(value)) if value.is_finite() => value,
            _ => f32::NAN,
        })
        .collect()
}

pub(super) fn u64_samples(samples: &[CorrelatedMetricSample<u64>], divisor: f64) -> Vec<f32> {
    samples
        .iter()
        .map(|sample| match (sample.measured_at_ms, sample.value) {
            (Some(_), Some(value)) => {
                let bounded =
                    (u64_as_f64(value) / divisor).clamp(f64::from(f32::MIN), f64::from(f32::MAX));
                bounded as f32
            }
            _ => f32::NAN,
        })
        .collect()
}

fn u64_as_f64(value: u64) -> f64 {
    value
        .to_be_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|bytes| f64::from(u16::from_be_bytes(*bytes)))
        .fold(0.0, |accumulator, word| accumulator.mul_add(65536.0, word))
}

pub(super) fn matching<T: Clone>(
    history: Option<DeviceMetricHistory<T>>,
    generation: u64,
) -> Option<Vec<CorrelatedMetricSample<T>>> {
    if generation == 0 {
        return None;
    }
    let history = history?;
    (history.generation() == generation).then(|| history.samples())
}

/// Samples for one device key (`disk:<id>` activity %, `network:<id>`
/// summed MB/s, `gpu:<id>` usage %) from the same correlated rings
/// GPUI's sidebar samples — generation-matched, gap-aware (NaN for
/// unmeasured points), never fabricated.
pub(super) fn device_samples(
    history: &CorrelatedSystemTelemetryHistory,
    key: &str,
    generation: u64,
) -> Vec<f32> {
    let Some((prefix, id)) = key.split_once(':') else {
        return Vec::new();
    };
    let device = DeviceId::new(id.to_owned());
    match prefix {
        "disk" => matching(history.storage_activity(&device), generation)
            .map_or_else(Vec::new, |samples| f32_samples(&samples)),
        "network" => matching(history.network_rate(&device), generation)
            .map_or_else(Vec::new, |samples| {
                u64_samples(&samples, DECIMAL_BYTES_PER_MEGABYTE)
            }),
        "gpu" => matching(history.gpu_usage(&device), generation)
            .map_or_else(Vec::new, |samples| f32_samples(&samples)),
        _ => Vec::new(),
    }
}

/// The selected device's samples, when the selection names a
/// disk/network/gpu device present in the current snapshot.
#[must_use]
pub(super) fn selected_device_series(
    shell: &ShellApp,
    selected: Option<&str>,
    snapshot: Option<&SystemSnapshot>,
) -> Option<Vec<f32>> {
    let key = selected?;
    let generation = device_generation(snapshot?, key)?;
    let history = &shell.history.store().system_history;
    Some(device_samples(history, key, generation))
}

/// Dynamic (battery/fan) sample families from the generation-scoped
/// dynamic-history rings — the same rings GPUI's sidebar sparklines and
/// battery/fan detail pages consume.
#[derive(Clone, Copy)]
pub(super) enum DynamicFamily {
    BatteryCapacity,
    BatteryPower,
    FanRpm,
    FanTemperature,
}

/// Generation-matched samples for one dynamic-history family (gap-aware
/// `NaN` points, never fabricated).
pub(super) fn dynamic_samples(
    shell: &ShellApp,
    family: DynamicFamily,
    id: &str,
    generation: u64,
) -> Vec<f32> {
    let device = DeviceId::new(id.to_owned());
    let history = &shell.history.store().dynamic_history;
    let matched = match family {
        DynamicFamily::BatteryCapacity => {
            matching(history.battery_capacity_pct(&device), generation)
        }
        DynamicFamily::BatteryPower => matching(history.battery_power_w(&device), generation),
        DynamicFamily::FanRpm => matching(history.fan_rpm(&device), generation),
        DynamicFamily::FanTemperature => matching(history.fan_temperature_c(&device), generation),
    };
    matched.map_or_else(Vec::new, |samples| f32_samples(&samples))
}

/// Direction-split throughput lanes for the selected disk
/// (`storage_read_rate`/`storage_write_rate`) or network adapter
/// (`network_rx_rate`/`network_tx_rate`), in decimal MB/s graph
/// coordinates — the lanes GPUI's dual-headline disk/network pages plot
/// over the shared max. Empty when no direction device is selected or
/// the generation-scoped ring is absent.
pub(super) fn device_direction_series(
    shell: &ShellApp,
    selected: Option<&str>,
    snapshot: Option<&SystemSnapshot>,
) -> (Vec<f32>, Vec<f32>) {
    let Some(key) = selected else {
        return (Vec::new(), Vec::new());
    };
    let Some(snapshot) = snapshot else {
        return (Vec::new(), Vec::new());
    };
    let Some(generation) = device_generation(snapshot, key) else {
        return (Vec::new(), Vec::new());
    };
    let Some((prefix, id)) = key.split_once(':') else {
        return (Vec::new(), Vec::new());
    };
    let device = DeviceId::new(id.to_owned());
    let history = &shell.history.store().system_history;
    let lane = |samples: Option<Vec<CorrelatedMetricSample<u64>>>| {
        samples.map_or_else(Vec::new, |samples| {
            u64_samples(&samples, DECIMAL_BYTES_PER_MEGABYTE)
        })
    };
    match prefix {
        "disk" => (
            lane(matching(history.storage_read_rate(&device), generation)),
            lane(matching(history.storage_write_rate(&device), generation)),
        ),
        "network" => (
            lane(matching(history.network_rx_rate(&device), generation)),
            lane(matching(history.network_tx_rate(&device), generation)),
        ),
        _ => (Vec::new(), Vec::new()),
    }
}

/// SMART temperature samples for one disk's generation-scoped ring
/// (the trend row's source, mirroring GPUI's disk-graph temperature lane).
pub(super) fn disk_temperature_samples(
    shell: &ShellApp,
    disk_id: &str,
    generation: u64,
) -> Vec<f32> {
    let device = DeviceId::new(disk_id.to_owned());
    matching(
        shell
            .history
            .store()
            .system_history
            .storage_temperature_c(&device),
        generation,
    )
    .map_or_else(Vec::new, |samples| f32_samples(&samples))
}

pub(super) fn device_generation(snapshot: &SystemSnapshot, key: &str) -> Option<u64> {
    let (prefix, id) = key.split_once(':')?;
    match prefix {
        "disk" => snapshot
            .disks
            .iter()
            .find(|disk| disk.device_id == id)
            .map(|disk| disk.device_generation.get()),
        "network" => snapshot
            .networks
            .iter()
            .find(|net| net.device_id.to_string() == id)
            .map(|net| net.device_generation.get()),
        "gpu" => snapshot
            .gpu
            .iter()
            .find(|gpu| gpu.device_id == id)
            .map(|gpu| gpu.device_generation.get()),
        _ => None,
    }
}

impl Session {
    /// Live composition failed; the root binds the failed model.
    #[must_use]
    pub fn failed(error: String) -> Self {
        Self::with_defaults(super::ShellApp::new(), None, false, Some(error))
    }

    /// Demo session over the shell's canonical fixture. No host I/O.
    #[must_use]
    pub fn demo() -> Self {
        let mut shell = fixture::demo_app();
        let _ = shell.apply_action(AppAction::SelectPage(AppPage::Applications));
        seed_event_history(&mut shell);
        Self::with_defaults(shell, None, true, None)
    }

    /// Apply the private capture runner's deterministic demo scene state.
    ///
    /// The TUI capture entry calls this only when its marker environment is
    /// present. Each branch installs a real shared-owner projection state
    /// (an empty process snapshot or the mounted Event Center) rather than a
    /// renderer-only substitute; ordinary demo launches never reach it.
    pub fn apply_capture_scene(&mut self, scene: &str) {
        match scene {
            "apps-empty" => {
                fixture::edit_processes(&mut self.shell, |processes| {
                    *processes = Some(Vec::new());
                });
                self.shell.clear_process_selection();
            }
            "event-center" | "health-review-events" => self.open_alert_events(),
            "workbench" => self.open_workbench(),
            _ => {}
        }
    }
}

impl super::ViewModel {
    #[must_use]
    pub fn failed(error: String) -> Self {
        super::projections::failed_view_model(error)
    }
}

/// Shared session handle owned by the NSH root (engine-thread affine).
pub type SharedSession = std::rc::Rc<std::cell::RefCell<Session>>;

/// Borrow the shared session mutably. Callers never hold two borrows at
/// once (act/drain complete before the next borrow starts).
#[must_use]
pub fn borrow_session(shared: &SharedSession) -> std::cell::RefMut<'_, Session> {
    shared.borrow_mut()
}

/// Lifecycle of the data behind a [`super::ViewModel`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionStatus {
    /// Live session, no snapshot folded yet.
    Waiting,
    /// Live snapshot data is present.
    Ready,
    /// Demo fixture data; no host collection ran.
    Demo,
    /// Live composition failed before the session started.
    Failed,
}
