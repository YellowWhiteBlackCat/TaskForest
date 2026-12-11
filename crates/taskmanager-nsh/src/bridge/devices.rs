//! Performance sidebar state for the bridge: selected device,
//! sidebar width drag, and chart hover index. Selection and hover
//! are frontend-local presence state (GPUI keeps the same state
//! window-local); the width persists through the owner config.

use taskmanager_ui_contract::presentation::vocabulary::PERFORMANCE_SIDEBAR_MAX_WIDTH;

use taskforest_core::core::config::Config;
use taskforest_core::core::identity::DeviceId;
use taskforest_core::core::metrics::NetworkAdapterType;
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::units::UnitPreferences;
use taskmanager_telemetry_store::{
    CorrelatedMetricSample, CorrelatedSystemTelemetryHistory, DeviceMetricHistory,
};

use std::time::SystemTime;

use taskforest_core::core::time::unix_millis;
use taskmanager_app_host::{HistoryFrontendRuntime, NativeAppHost};
use taskmanager_application::diagnostics::DiagnosticBundleSession;
use taskmanager_application::first_run::FirstRunController;
use taskmanager_application::snapshot_export::SnapshotExportSession;
use taskmanager_application::system_timeline::SystemHistoryWindow;
use taskmanager_application::{AppAction, AppPage, PlatformEffect, RefreshRequest};
use taskmanager_shell::fixture;
use taskmanager_shell::presentation::{fan_rpm, power_w, temperature_c};
use taskmanager_shell::{ShellApp, queue_effect};

use super::Session;
use super::captions::sidebar_devices;
use super::cells::SidebarDeviceView;

/// Sidebar width floor mirroring GPUI's load clamp.
pub(super) const SIDEBAR_MIN_WIDTH: f32 = 200.0;
/// Sidebar width ceiling (ui-contract presentation vocabulary).
pub(super) const SIDEBAR_MAX_WIDTH: f32 = PERFORMANCE_SIDEBAR_MAX_WIDTH;

impl Session {
    /// Toggle sidebar edit mode (transient frontend-local state).
    pub fn toggle_sidebar_edit(&mut self) {
        self.sidebar_edit = !self.sidebar_edit;
    }

    /// Flip one device's effective visibility through a concrete
    /// override (the edit-mode Show/Hide affordance).
    pub fn toggle_device_override(&mut self, key: &str) {
        let currently_visible = self
            .sidebar_devices_including_hidden()
            .iter()
            .find(|row| row.key == key)
            .is_some_and(|row| row.visible);
        let next = !currently_visible;
        self.mutate_config(|config| {
            config
                .sidebar_device_overrides
                .retain(|entry| entry.device != key);
            config.sidebar_device_overrides.push(
                taskforest_core::config::SidebarDeviceOverrideConfig {
                    device: key.to_owned(),
                    visible: next,
                },
            );
        });
    }

    /// Move one device up/down in the persisted sidebar order.
    pub fn move_device(&mut self, key: &str, up: bool) {
        let mut keys: Vec<String> = self
            .sidebar_devices_including_hidden()
            .into_iter()
            .map(|row| row.key)
            .collect();
        let Some(index) = keys.iter().position(|candidate| candidate == key) else {
            return;
        };
        let other = if up {
            index.checked_sub(1)
        } else {
            (index + 1 < keys.len()).then_some(index + 1)
        };
        let Some(other) = other else { return };
        keys.swap(index, other);
        self.mutate_config(|config| config.sidebar_order = keys);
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
        self.sidebar_drag = Some((page_x, self.sidebar_width()));
    }

    /// Move the sidebar drag to root-view x `page_x` (preview only).
    pub fn drag_sidebar_to(&mut self, page_x: f32) {
        if let Some((anchor, start)) = self.sidebar_drag {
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

    /// Set the shared chart hover sample index (`None` on leave).
    pub fn set_chart_hover(&mut self, hover: Option<usize>) {
        self.chart_hover = hover;
    }
}

pub(super) fn network_allows(config: &Config, adapter: NetworkAdapterType) -> bool {
    use NetworkAdapterType;
    config.show_network
        && match adapter {
            NetworkAdapterType::Ethernet => config.show_network_wired,
            NetworkAdapterType::WiFi => config.show_network_wireless,
            NetworkAdapterType::Vpn => config.show_network_vpn,
            NetworkAdapterType::Virtual => config.show_network_virtual,
            NetworkAdapterType::Unknown
            | NetworkAdapterType::Loopback
            | NetworkAdapterType::Other => config.show_network_other,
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

/// The one frontend-local bar surface open at a time, mirroring GPUI's
/// single window-surface slot (About / Settings / Alerts are not shell
/// interaction surfaces, so the bridge owns this presence state).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum LocalBar {
    #[default]
    None,
    About,
    Settings,
    Alerts,
    AboutApp,
    Help,
    ServiceDetails,
    RunTask,
    Affinity,
    Diagnostic,
    FirstRun,
    Containers,
    SystemHealth,
    SmartDetails,
    AlertRules,
    Events,
    SavedViews,
    Columns,
}

/// Per-chart hover readout texts (owner formatters; bridge-computed
/// so every chart surface paints the same numbers).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HoverTexts {
    pub cpu: String,
    pub memory: String,
    pub gpu: String,
    pub network: String,
    pub disk: String,
    /// Direction-lane readouts at the shared hover index (empty unless
    /// the matching disk/network device supplies its lanes).
    pub disk_read: String,
    pub disk_write: String,
    pub net_rx: String,
    pub net_tx: String,
    pub swap: String,
    pub battery: String,
    pub battery_power: String,
    pub fan_rpm: String,
    pub fan_temp: String,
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

/// Inputs for [`hover_texts`]: the effective (device-aware) series plus
/// the hover index and unit presentation.
pub(super) struct HoverTextsInput<'a> {
    pub hover: Option<usize>,
    pub cpu: &'a [f32],
    pub memory: &'a [f32],
    pub gpu: &'a [f32],
    pub network: &'a [f32],
    pub disk: &'a [f32],
    pub disk_read: &'a [f32],
    pub disk_write: &'a [f32],
    pub net_rx: &'a [f32],
    pub net_tx: &'a [f32],
    pub swap: &'a [f32],
    pub battery: &'a [f32],
    pub battery_power: &'a [f32],
    pub fan_rpm: &'a [f32],
    pub fan_temp: &'a [f32],
    pub network_is_device: bool,
    pub disk_is_device: bool,
    pub units: UnitPreferences,
}

/// Hover readout texts for the shared hover index over the effective
/// (device-aware) series. `None` when no hover is active.
#[must_use]
pub(super) fn hover_texts(input: HoverTextsInput<'_>) -> Option<HoverTexts> {
    let HoverTextsInput {
        hover,
        cpu,
        memory,
        gpu,
        network,
        disk,
        disk_read,
        disk_write,
        net_rx,
        net_tx,
        swap,
        battery,
        battery_power,
        fan_rpm: fan_rpm_series,
        fan_temp,
        network_is_device,
        disk_is_device,
        units,
    } = input;
    use taskforest_core::core::percent::precise_percent_text;
    use taskforest_core::core::units::QuantityFamily;

    let index = hover?;
    let at = |series: &[f32]| series.get(index).copied().filter(|v| v.is_finite());
    let percent = |series: &[f32]| at(series).map_or_else(|| "—".to_owned(), precise_percent_text);
    // Megabyte-valued graph samples ride the owner quantity ladder with
    // the family's preference pair (GPUI's drive/network badge gates) —
    // never a hardcoded unit suffix.
    let megabytes = |series: &[f32], family: QuantityFamily| {
        at(series).map_or_else(
            || "—".to_owned(),
            |value| {
                taskforest_core::core::units::format_quantity_f64(
                    f64::from(value) * DECIMAL_BYTES_PER_MEGABYTE,
                    family,
                    true,
                    &units,
                )
            },
        )
    };
    Some(HoverTexts {
        cpu: percent(cpu),
        memory: percent(memory),
        gpu: percent(gpu),
        network: at(network).map_or_else(
            || "—".to_owned(),
            |value| {
                if network_is_device {
                    taskforest_core::core::units::format_quantity_f64(
                        f64::from(value) * DECIMAL_BYTES_PER_MEGABYTE,
                        QuantityFamily::Network,
                        true,
                        &units,
                    )
                } else {
                    units.format_quantity(
                        value.round().max(0.0) as u64,
                        QuantityFamily::Network,
                        true,
                    )
                }
            },
        ),
        disk: at(disk).map_or_else(
            || "—".to_owned(),
            |value| {
                if disk_is_device {
                    precise_percent_text(value)
                } else {
                    taskforest_core::core::units::format_quantity_f64(
                        f64::from(value) * 1_048_576.0,
                        QuantityFamily::Drive,
                        true,
                        &units,
                    )
                }
            },
        ),
        disk_read: megabytes(disk_read, QuantityFamily::Drive),
        disk_write: megabytes(disk_write, QuantityFamily::Drive),
        net_rx: megabytes(net_rx, QuantityFamily::Network),
        net_tx: megabytes(net_tx, QuantityFamily::Network),
        swap: percent(swap),
        battery: percent(battery),
        battery_power: at(battery_power).map_or_else(|| "—".to_owned(), power_w),
        fan_rpm: at(fan_rpm_series).map_or_else(|| "—".to_owned(), fan_rpm),
        fan_temp: at(fan_temp).map_or_else(|| "—".to_owned(), temperature_c),
    })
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
        let (gpu_history, net_history, gpu_memory_histories, last_perf_stamp) =
            super::projections::demo_perf_histories(&shell);
        let mut session = Self::with_defaults(shell, None, true, None);
        session.gpu_history = gpu_history;
        session.net_history = net_history;
        session.gpu_memory_histories = gpu_memory_histories;
        session.last_perf_stamp = last_perf_stamp;
        session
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
