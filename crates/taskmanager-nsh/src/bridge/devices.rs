//! Performance sidebar state for the bridge: selected device,
//! sidebar width drag, and chart hover index. Selection and hover
//! are frontend-local presence state (GPUI keeps the same state
//! window-local); the width persists through the owner config.

use taskmanager_ui_contract::presentation::vocabulary::PERFORMANCE_SIDEBAR_MAX_WIDTH;

use taskforest_core::core::config::Config;
use taskforest_core::core::config::sidebar::{
    normalize_sidebar_preferences, ordered_indices, visible_with_override,
};
use taskforest_core::core::identity::DeviceId;
use taskforest_core::core::metrics::NetworkAdapterType;
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::observed_precise_percentage;
use taskmanager_telemetry_store::{
    CorrelatedMetricSample, CorrelatedSystemTelemetryHistory, DeviceMetricHistory,
};

use std::time::SystemTime;

use taskforest_core::core::time::unix_millis;
use taskmanager_app_host::{HistoryFrontendRuntime, NativeAppHost};
use taskmanager_application::diagnostics::DiagnosticBundleSession;
use taskmanager_application::first_run::FirstRunController;
use taskmanager_application::system_timeline::SystemHistoryWindow;
use taskmanager_application::{AppAction, AppPage, PlatformEffect, RefreshRequest};
use taskmanager_shell::fixture;
use taskmanager_shell::{ShellApp, queue_effect};

use super::Session;
use super::cells::SidebarDeviceView;
use super::projections::sparkline;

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

fn network_allows(config: &Config, adapter: NetworkAdapterType) -> bool {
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

fn network_category(adapter: NetworkAdapterType) -> &'static str {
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

/// Visible Performance sidebar devices in persisted order: category
/// switches are the fallback policy, a concrete-device override wins,
/// and captions mirror GPUI's sidebar caption projections through the
/// shared quantity/percentage owners.
pub(super) fn sidebar_devices(
    snapshot: Option<&SystemSnapshot>,
    config: &Config,
    units: UnitPreferences,
    shell: &ShellApp,
    cpu_samples: &[f32],
    mem_samples: &[f32],
    edit_mode: bool,
) -> Vec<SidebarDeviceView> {
    use taskforest_core::core::units::QuantityFamily;
    use taskmanager_shell::presentation::observed_percentage;

    let (order, overrides) =
        normalize_sidebar_preferences(&config.sidebar_order, &config.sidebar_device_overrides);
    let mut entries: Vec<(String, bool, String, String, String)> = Vec::new();
    let history = &shell.history.store().system_history;
    let cpu_detail =
        observed_precise_percentage(snapshot.and_then(|snap| snap.cpu.current_global_usage_pct()));
    entries.push((
        "cpu".to_owned(),
        config.show_cpu,
        t("common.cpu").to_owned(),
        cpu_detail,
        sparkline(cpu_samples),
    ));
    let mem_detail = snapshot.and_then(|snap| {
        match (
            snap.memory.current_used_bytes(),
            snap.memory.current_total_bytes(),
        ) {
            (Some(used), Some(total)) => Some(format!(
                "{} / {}",
                units.format_quantity(used, QuantityFamily::Memory, false),
                units.format_quantity(total, QuantityFamily::Memory, false)
            )),
            _ => None,
        }
    });
    entries.push((
        "memory".to_owned(),
        config.show_memory,
        t("common.memory").to_owned(),
        mem_detail.unwrap_or_else(|| "—".to_owned()),
        sparkline(mem_samples),
    ));
    if let Some(snap) = snapshot {
        for disk in &snap.disks {
            let title = if disk.model.is_empty() {
                let base = disk.name.trim_start_matches("/dev/").trim_end_matches('\\');
                format!("{} ({base})", t("sidebar.drive"))
            } else {
                disk.model.clone()
            };
            let rate = match (
                disk.current_read_bytes_per_sec(),
                disk.current_write_bytes_per_sec(),
            ) {
                (Some(read), Some(write)) => {
                    units.format_quantity(read.saturating_add(write), QuantityFamily::Drive, true)
                }
                _ => "—".to_owned(),
            };
            let detail = format!(
                "{}  ·  {rate}",
                observed_percentage(disk.current_active_time_pct())
            );
            let spark = sparkline(&device_samples(
                history,
                &format!("disk:{}", disk.device_id),
                disk.device_generation.get(),
            ));
            entries.push((
                format!("disk:{}", disk.device_id),
                config.show_disks,
                title,
                detail,
                spark,
            ));
        }
        for net in &snap.networks {
            let detail = format!(
                "{} {}  {} {}",
                t("sidebar.send_label"),
                net.current_tx_bytes_per_sec().map_or_else(
                    || "—".to_owned(),
                    |value| { units.format_quantity(value, QuantityFamily::Network, true) }
                ),
                t("sidebar.recv_label"),
                net.current_rx_bytes_per_sec().map_or_else(
                    || "—".to_owned(),
                    |value| { units.format_quantity(value, QuantityFamily::Network, true) }
                ),
            );
            let spark = sparkline(&device_samples(
                history,
                &format!("network:{}", net.device_id),
                net.device_generation.get(),
            ));
            entries.push((
                format!("network:{}", net.device_id),
                network_allows(config, net.adapter_type()),
                format!(
                    "{} ({})",
                    t(network_category(net.adapter_type())),
                    net.interface_name
                ),
                detail,
                spark,
            ));
        }
        for gpu in &snap.gpu {
            let spark = sparkline(&device_samples(
                history,
                &format!("gpu:{}", gpu.device_id),
                gpu.device_generation.get(),
            ));
            entries.push((
                format!("gpu:{}", gpu.device_id),
                config.show_gpus,
                gpu.marketing_name
                    .clone()
                    .unwrap_or_else(|| gpu.brand.clone()),
                format!(
                    "{} {} · {}",
                    t("common.gpu"),
                    observed_precise_percentage(gpu.current_utilization_pct()),
                    gpu.current_memory_used_bytes()
                        .map_or_else(|| "—".to_owned(), |used| format!("{} MB", used / 1_000_000)),
                ),
                spark,
            ));
        }
    }
    let mut visible: Vec<SidebarDeviceView> = entries
        .into_iter()
        .map(|(key, fallback, title, detail, spark)| SidebarDeviceView {
            visible: visible_with_override(&key, fallback, &overrides),
            key,
            title,
            detail,
            spark,
        })
        .filter(|row| edit_mode || row.visible)
        .collect();
    let keys: Vec<String> = visible.iter().map(|row| row.key.clone()).collect();
    let indices = ordered_indices(&keys, &order);
    let mut ordered = Vec::with_capacity(visible.len());
    let mut taken = vec![false; visible.len()];
    for index in indices {
        ordered.push(std::mem::replace(
            &mut visible[index],
            SidebarDeviceView {
                key: String::new(),
                title: String::new(),
                detail: String::new(),
                spark: String::new(),
                visible: false,
            },
        ));
        taken[index] = true;
    }
    let _ = taken;
    ordered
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
}

const DECIMAL_BYTES_PER_MEGABYTE: f64 = 1_000_000.0;

fn f32_samples(samples: &[CorrelatedMetricSample<f32>]) -> Vec<f32> {
    samples
        .iter()
        .map(|sample| match (sample.measured_at_ms, sample.value) {
            (Some(_), Some(value)) if value.is_finite() => value,
            _ => f32::NAN,
        })
        .collect()
}

fn u64_samples(samples: &[CorrelatedMetricSample<u64>], divisor: f64) -> Vec<f32> {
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

fn matching<T: Clone>(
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

fn device_generation(snapshot: &SystemSnapshot, key: &str) -> Option<u64> {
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
        network_is_device,
        disk_is_device,
        units,
    } = input;
    use taskforest_core::core::percent::precise_percent_text;
    use taskforest_core::core::units::QuantityFamily;

    let index = hover?;
    let at = |series: &[f32]| series.get(index).copied().filter(|v| v.is_finite());
    let percent = |series: &[f32]| at(series).map_or_else(|| "—".to_owned(), precise_percent_text);
    Some(HoverTexts {
        cpu: percent(cpu),
        memory: percent(memory),
        gpu: percent(gpu),
        network: at(network).map_or_else(
            || "—".to_owned(),
            |value| {
                if network_is_device {
                    format!("{value:.1} MB/s")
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
                    format!("{value:.1} MiB/s")
                }
            },
        ),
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
        let (gpu_history, net_history, last_perf_stamp) =
            super::projections::demo_perf_histories(&shell);
        let mut session = Self::with_defaults(shell, None, true, None);
        session.gpu_history = gpu_history;
        session.net_history = net_history;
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
