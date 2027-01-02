//! Toolkit-neutral native application composition.
//!
//! Each graphical product and the terminal product own their event loops and
//! renderer state, but all receive the same native composition seam from this
//! crate. This keeps the platform axis (`cfg(target_os)` inside
//! `taskmanager-platform-native`) orthogonal to the product axis: GPUI, Iced,
//! Ratatui and Bevy are independent crates and binaries, not UI features.

#![forbid(unsafe_code)]

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use taskforest_contract::{
    InProcessCaptureFn, InstanceEvent, InstanceFailure, InstanceRole, PlatformCapabilitySurface,
    TrayController, TrayFailure,
};
use taskforest_core::core::time::LocalTimeRulesObservation;
use taskforest_ipc::protocol::{DaemonMessage, SubscriptionMask};
use taskmanager_application::{
    ConfigClient, ConfigCoordinator, ConfigRuntimeStartError, PlatformClient,
};
use taskmanager_platform_native::{
    NativePlatformRuntime, history_lock_holder_is_gone, host_platform_axis, native_config_path,
    native_history_dir, native_local_time_rules, native_locale_name,
};
use taskmanager_platform_runtime::CompositionError;

mod diagnostic_bundle_runtime;
mod document_publish;
mod frame_timing_sink;
mod history_frontend;
mod history_frontend_runtime;
mod history_persistence_runtime;
mod history_replay_runtime;
mod mode;
mod presentation;
mod process_termination;
mod snapshot_diff_export_runtime;
mod snapshot_export_runtime;
#[cfg(test)]
#[path = "../tests/common/test_support.rs"]
mod test_support;
mod trace_export_runtime;
mod window_capture_runtime;
mod worker_fault;
use diagnostic_bundle_runtime::DiagnosticBundleCoordinator;
pub use diagnostic_bundle_runtime::{
    DiagnosticBundleClient, DiagnosticBundleRuntimeStartError, save_chart_svg,
};
pub use frame_timing_sink::FrameTimingSink;
pub use frame_timing_sink::observe_opt_in_frame;
pub use frame_timing_sink::{
    DEFAULT_GRAPHICAL_BUDGET_MS, DEFAULT_MAX_SAMPLES, SINK_ENV, sink_requested,
};
pub use history_frontend::{
    HistoryFrontendConnectCompletion, HistoryFrontendConnectRequestId,
    HistoryFrontendConnectSubmitError, HistoryFrontendConnector,
    HistoryFrontendConnectorStartError, HistoryFrontendSession, HistoryFrontendStartError,
    HistoryFrontendStartErrorKind,
};
pub use history_frontend_runtime::{HistoryFrontendConnectOutcome, HistoryFrontendRuntime};
use history_persistence_runtime::HistoryPersistenceCoordinator;
pub use history_persistence_runtime::{
    HistoryPersistenceFailure, HistoryPersistenceFailureKind, HistoryPersistenceOperation,
    HistoryPersistenceRuntimeMonitor, HistoryPersistenceRuntimeStatus,
    HistoryPersistenceShutdownOutcome, HistoryPersistenceStartError,
    HistoryPersistenceStartErrorKind, HistoryPersistenceWorkerState, HistoryPersistenceWriter,
};
use history_replay_runtime::HistoryReplayCoordinator;
pub use history_replay_runtime::{HistoryReplayClient, HistoryReplayRuntimeStartError};
pub use mode::{
    AppHostMode, DaemonSubscriptionWorker, ENV_FORCE_STANDALONE, probe_endpoint, probe_host_mode,
};
pub use presentation::{
    LayerShellAnchor, LayerShellFallbackPolicy, LayerShellKeyboardInteractivity, LayerShellLayer,
    LayerShellMargins, LayerShellOutput, LayerShellSize, LayerShellSpec, LayerShellSpecError,
    WindowPresentation,
};
pub use process_termination::{ProcessTermination, ProcessTerminationInstallError};
use snapshot_diff_export_runtime::SnapshotDiffExportCoordinator;
pub use snapshot_diff_export_runtime::{
    SnapshotDiffExportClient, SnapshotDiffExportRuntimeStartError,
};
use snapshot_export_runtime::SnapshotExportCoordinator;
pub use snapshot_export_runtime::{SnapshotExportClient, SnapshotExportRuntimeStartError};
use taskforest_core::core::tray::TrayEvent;
use taskforest_core::core::tray::TraySpec;
use taskmanager_platform_native::capability_surface;
use trace_export_runtime::TraceExportCoordinator;
pub use trace_export_runtime::{TraceExportClient, TraceExportRuntimeStartError};
use window_capture_runtime::WindowCaptureCoordinator;
pub use window_capture_runtime::{WindowCaptureClient, WindowCaptureRuntimeStartError};

/// Register an in-process window frame capture hook from the active UI renderer.
pub fn register_in_process_capture(f: InProcessCaptureFn) {
    use taskmanager_platform_native::register_in_process_capture;
    register_in_process_capture(f);
}

pub fn spawn_tray(
    spec: TraySpec,
    events: std::sync::mpsc::Sender<TrayEvent>,
) -> Result<Box<dyn TrayController>, TrayFailure> {
    use taskmanager_platform_native::tray::spawn_tray;
    spawn_tray(spec, events)
}

/// The selected native adapter's static capability registration surface (layer
/// B of the three-axis parity ledger).
///
/// Frontends consume the declaration through this composition edge exactly like
/// every other native seam. It is static declaration data - never an
/// operating-system read: runtime availability stays in the capability catalog
/// snapshot, which platform conformance checks separately.
#[must_use]
pub fn native_capability_surface() -> PlatformCapabilitySurface {
    capability_surface()
}

pub fn acquire_single_instance(
    instance_name: &str,
    events: std::sync::mpsc::Sender<InstanceEvent>,
) -> Result<InstanceRole, InstanceFailure> {
    use taskmanager_platform_native::instance::acquire_single_instance;
    acquire_single_instance(instance_name, events)
}

/// Invalidation policy for the host-owned local-time rules cache.
///
/// Runtime time-zone watching is intentionally not implied by a frontend
/// refresh. A new host process is the only event that re-reads native rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalTimeCacheInvalidation {
    HostRestartOnly,
}

struct StartupLocalTimeCache {
    observation: LocalTimeRulesObservation,
}

impl StartupLocalTimeCache {
    fn capture(observation: LocalTimeRulesObservation) -> Self {
        Self { observation }
    }

    fn observation(&self) -> LocalTimeRulesObservation {
        self.observation.clone()
    }

    const fn invalidation(&self) -> LocalTimeCacheInvalidation {
        LocalTimeCacheInvalidation::HostRestartOnly
    }
}

/// The shared native composition context passed to a selected UI launcher.
///
/// It contains only stable paths and exposes the platform factory as a method;
/// no toolkit types or renderer state cross this boundary.  The context is
/// cheap to clone so every window can receive an independent configuration
/// publication cursor backed by the same process-wide coordinator.
#[derive(Clone)]
pub struct NativeAppHost {
    config_path: PathBuf,
    history_root: PathBuf,
    local_time_cache: Arc<StartupLocalTimeCache>,
    config_runtime: Arc<OnceLock<Result<ConfigCoordinator, ConfigRuntimeStartError>>>,
    history_replay_runtime:
        Arc<OnceLock<Result<HistoryReplayCoordinator, HistoryReplayRuntimeStartError>>>,
    history_persistence_runtime:
        Arc<OnceLock<Result<HistoryPersistenceWriterGeneration, HistoryPersistenceStartError>>>,
    snapshot_export_runtime:
        Arc<OnceLock<Result<SnapshotExportCoordinator, SnapshotExportRuntimeStartError>>>,
    trace_export_runtime:
        Arc<OnceLock<Result<TraceExportCoordinator, TraceExportRuntimeStartError>>>,
    snapshot_diff_export_runtime:
        Arc<OnceLock<Result<SnapshotDiffExportCoordinator, SnapshotDiffExportRuntimeStartError>>>,
    window_capture_runtime:
        Arc<OnceLock<Result<WindowCaptureCoordinator, WindowCaptureRuntimeStartError>>>,
    diagnostic_bundle_runtime:
        Arc<OnceLock<Result<DiagnosticBundleCoordinator, DiagnosticBundleRuntimeStartError>>>,
    host_mode: Arc<OnceLock<AppHostMode>>,
}

/// The host's single persistence-writer generation: one bounded start attempt,
/// handed to exactly one claimant.
///
/// [`HistoryPersistenceWriter`] is a move-only, shutdown-consuming capability,
/// so the cached generation holds the started writer behind a one-shot slot.
/// A caller that arrives after the slot was claimed re-enters the bounded
/// start path, which the history store's single-writer lock resolves as the
/// typed `Locked` failure while that generation is alive.
struct HistoryPersistenceWriterGeneration {
    writer: Mutex<Option<HistoryPersistenceWriter>>,
}

impl HistoryPersistenceWriterGeneration {
    fn claim(&self, root: &Path) -> Result<HistoryPersistenceWriter, HistoryPersistenceStartError> {
        let mut writer = self
            .writer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(writer) = writer.take() {
            return Ok(writer);
        }
        HistoryPersistenceCoordinator::start_path_bounded(root, history_lock_holder_is_gone)
            .map(HistoryPersistenceCoordinator::into_persistence_writer)
    }
}

impl fmt::Debug for NativeAppHost {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NativeAppHost")
            .field("config_path", &self.config_path)
            .field("history_root", &self.history_root)
            .field(
                "local_time_rules",
                &self.local_time_cache.observation.cache_key(),
            )
            .field(
                "local_time_cache_invalidation",
                &self.local_time_cache.invalidation(),
            )
            .field(
                "config_runtime_started",
                &self.config_runtime.get().is_some(),
            )
            .field(
                "history_replay_runtime_started",
                &self.history_replay_runtime.get().is_some(),
            )
            .field(
                "history_persistence_runtime_started",
                &self.history_persistence_runtime.get().is_some(),
            )
            .field(
                "snapshot_export_runtime_started",
                &self.snapshot_export_runtime.get().is_some(),
            )
            .field(
                "trace_export_runtime_started",
                &self.trace_export_runtime.get().is_some(),
            )
            .field(
                "snapshot_diff_export_runtime_started",
                &self.snapshot_diff_export_runtime.get().is_some(),
            )
            .field(
                "diagnostic_bundle_runtime_started",
                &self.diagnostic_bundle_runtime.get().is_some(),
            )
            .finish()
    }
}

impl PartialEq for NativeAppHost {
    fn eq(&self, other: &Self) -> bool {
        self.config_path == other.config_path && self.history_root == other.history_root
    }
}

impl Eq for NativeAppHost {}

impl NativeAppHost {
    /// Construct the production host using the selected native adapter's
    /// platform-specific user-data locations.
    #[must_use]
    pub fn production() -> Self {
        Self::from_paths(
            native_config_path(),
            native_history_dir(),
            native_local_time_rules(),
        )
    }

    /// Compose an isolated host over caller-owned user-data locations and a
    /// cached time observation. Construction performs no storage work; all
    /// configuration and history access remains behind the lazy workers.
    #[must_use]
    pub fn from_paths(
        config_path: PathBuf,
        history_root: PathBuf,
        local_time: LocalTimeRulesObservation,
    ) -> Self {
        Self {
            config_path,
            history_root,
            local_time_cache: Arc::new(StartupLocalTimeCache::capture(local_time)),
            config_runtime: Arc::new(OnceLock::new()),
            history_replay_runtime: Arc::new(OnceLock::new()),
            history_persistence_runtime: Arc::new(OnceLock::new()),
            snapshot_export_runtime: Arc::new(OnceLock::new()),
            trace_export_runtime: Arc::new(OnceLock::new()),
            snapshot_diff_export_runtime: Arc::new(OnceLock::new()),
            window_capture_runtime: Arc::new(OnceLock::new()),
            diagnostic_bundle_runtime: Arc::new(OnceLock::new()),
            host_mode: Arc::new(OnceLock::new()),
        }
    }

    /// Return the discovered dual-mode execution topology (ADR-055).
    #[must_use]
    pub fn host_mode(&self) -> &AppHostMode {
        self.host_mode.get_or_init(probe_host_mode)
    }

    /// Whether this host instance is connected to an active background daemon.
    #[must_use]
    pub fn is_daemon_connected(&self) -> bool {
        self.host_mode().is_daemon()
    }

    /// Subscribe to live daemon metrics if currently connected to taskforest-daemon under ADR-055.
    ///
    /// Returns `None` if running in Standalone mode or if connection fails.
    pub fn subscribe_daemon_stream(
        &self,
        facets: SubscriptionMask,
        interval_ms: u32,
    ) -> Option<(
        DaemonSubscriptionWorker,
        crossbeam_channel::Receiver<DaemonMessage>,
    )> {
        match self.host_mode() {
            AppHostMode::Daemon { endpoint, .. } => {
                DaemonSubscriptionWorker::start(endpoint, facets, interval_ms)
            }
            AppHostMode::Standalone => None,
        }
    }

    /// Return the user configuration path selected by the native adapter.
    #[must_use]
    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    /// Create one window/client cursor backed by this host's shared lazy
    /// configuration coordinator. Filesystem work remains on the coordinator
    /// worker; callers only receive immutable publications and a bounded
    /// command seam.
    pub fn config_client(&self) -> Result<ConfigClient, ConfigRuntimeStartError> {
        self.config_runtime
            .get_or_init(|| ConfigCoordinator::start_path(&self.config_path))
            .as_ref()
            .map(ConfigCoordinator::client)
            .map_err(Clone::clone)
    }

    /// Create one bounded completion cursor backed by this process's single
    /// history-query worker. The client never exposes a filesystem path or a
    /// `HistoryQuery` to a frontend.
    fn enabled_history_replay_client(
        &self,
    ) -> Result<HistoryReplayClient, HistoryReplayRuntimeStartError> {
        self.history_replay_runtime
            .get_or_init(|| HistoryReplayCoordinator::start_path(&self.history_root))
            .as_ref()
            .map(HistoryReplayCoordinator::client)
            .map_err(Clone::clone)
    }

    /// Claim the persistent-history writer for this frontend process. Unlike
    /// the frontend session's replay client, this exposes only the write
    /// capability.
    ///
    /// The bounded start attempt is cached once per host exactly like the
    /// other lazy runtimes: a failed first attempt is reported unchanged to
    /// every later call on the same host, and one host hands its started
    /// generation to a single claimant instead of double-spawning a writer
    /// worker or lock attempt per repeated call. A cloned host shares the
    /// same generation and therefore cannot create a second writer.
    pub fn history_persistence_writer(
        &self,
    ) -> Result<HistoryPersistenceWriter, HistoryPersistenceStartError> {
        match self
            .history_persistence_runtime
            .get_or_init(|| {
                HistoryPersistenceCoordinator::start_path_bounded(
                    &self.history_root,
                    history_lock_holder_is_gone,
                )
                .map(|coordinator| HistoryPersistenceWriterGeneration {
                    writer: Mutex::new(Some(coordinator.into_persistence_writer())),
                })
            })
            .as_ref()
        {
            Ok(generation) => generation.claim(&self.history_root),
            Err(error) => Err(error.clone()),
        }
    }

    /// Create one named non-blocking client backed by the process-wide
    /// snapshot export worker. Serialization, current-directory discovery and
    /// transactional file publication remain behind this composition edge.
    pub fn snapshot_export_client(
        &self,
    ) -> Result<SnapshotExportClient, SnapshotExportRuntimeStartError> {
        self.snapshot_export_runtime
            .get_or_init(SnapshotExportCoordinator::start)
            .as_ref()
            .map(SnapshotExportCoordinator::client)
            .map_err(Clone::clone)
    }

    /// Create one named non-blocking client backed by the process-wide Chrome
    /// Trace export worker. Trace encoding and atomic file publication remain
    /// behind this composition edge so UI threads never touch the filesystem.
    pub fn trace_export_client(&self) -> Result<TraceExportClient, TraceExportRuntimeStartError> {
        self.trace_export_runtime
            .get_or_init(TraceExportCoordinator::start)
            .as_ref()
            .map(TraceExportCoordinator::client)
            .map_err(Clone::clone)
    }

    /// Create one named non-blocking client backed by the process-wide
    /// snapshot-differential export worker. JSON encoding and atomic file
    /// publication remain behind this composition edge.
    pub fn snapshot_diff_export_client(
        &self,
    ) -> Result<SnapshotDiffExportClient, SnapshotDiffExportRuntimeStartError> {
        self.snapshot_diff_export_runtime
            .get_or_init(SnapshotDiffExportCoordinator::start)
            .as_ref()
            .map(SnapshotDiffExportCoordinator::client)
            .map_err(Clone::clone)
    }

    /// Create a named client backed by the process-wide current-window PNG
    /// capture worker. Native capture stays in the selected OS adapter; this
    /// host owns bounded request delivery and atomic filesystem publication.
    pub fn window_capture_client(
        &self,
    ) -> Result<WindowCaptureClient, WindowCaptureRuntimeStartError> {
        self.window_capture_runtime
            .get_or_init(WindowCaptureCoordinator::start)
            .as_ref()
            .map(WindowCaptureCoordinator::client)
            .map_err(Clone::clone)
    }

    /// Create a named client backed by the process-wide diagnostic publication
    /// worker. Multiple windows/features receive independent completion lanes,
    /// while thread and filesystem ownership remain unique in the host.
    pub fn diagnostic_bundle_client(
        &self,
    ) -> Result<DiagnosticBundleClient, DiagnosticBundleRuntimeStartError> {
        self.diagnostic_bundle_runtime
            .get_or_init(DiagnosticBundleCoordinator::start)
            .as_ref()
            .map(DiagnosticBundleCoordinator::client)
            .map_err(Clone::clone)
    }

    /// Return the native locale hint used only when no saved language
    /// preference exists. The UI never reads an OS registry or API directly.
    #[must_use]
    pub fn native_locale_name(&self) -> Option<String> {
        native_locale_name()
    }

    /// Return the immutable native local-time rule observation. Discovery and
    /// validation stay in the selected OS adapter; no filesystem path or
    /// host-reading callback crosses into a frontend.
    #[must_use]
    pub fn local_time_rules(&self) -> LocalTimeRulesObservation {
        self.local_time_cache.observation()
    }

    /// Return the cache invalidation contract shared by every cloned host and
    /// window. A frontend refresh never triggers native time-zone discovery.
    #[must_use]
    pub fn local_time_cache_invalidation(&self) -> LocalTimeCacheInvalidation {
        self.local_time_cache.invalidation()
    }

    /// Spawn the selected OS adapter and wrap it in the application port
    /// consumed by a frontend or the neutral CLI.
    pub fn spawn_client(&self) -> Result<PlatformClient, CompositionError> {
        NativePlatformRuntime::spawn()
            .map(|handle| PlatformClient::new(handle).with_host_platform(host_platform_axis()))
    }
}
