//! Windows construction registry for platform-neutral capability providers.
//!
//! Provider interfaces live in `taskmanager-platform-provider`, the single
//! public authority shared with the Linux adapter. This module only groups
//! concrete Windows providers for composition; the groups never imply a
//! shared execution lane.
//!
//! Safety policy (2026-08-02): every implemented provider is built on a
//! published safe wrapper crate. Providers without a safe wrapper register
//! here with a typed unsupported outcome — honest capability publication,
//! never fabricated observations. Three optional facets remain
//! registered-pending (2026-08-14, G-05; open-files, desktop-notification,
//! first-run setup): their descriptors exist so catalog enumeration stays
//! honest, but submissions still complete with typed `Unsupported` outcomes.
//! The fourth facet — directory usage — was wired to the shared pure-safe
//! `DirectoryUsageScanner` on 2026-08-18 (the ADR-018 roadmap item after the
//! G-20 history ring). See `adr/018-windows-telemetry-safety.md`.

use taskforest_contract::{
    CapabilityId, CapabilityStatus, PlatformAxis, PlatformCapabilitySurface, PlatformSource,
};
use taskforest_core::ProviderId;
use taskmanager_application::{
    ContainerRollupRequest, CpuTelemetryRequest, CpuThrottleRequest, DesktopNotificationRequest,
    GpuEngineRowsRequest, GpuTelemetryRequest, HardwareInventoryRequest, HostTelemetryRequest,
    MemoryTelemetryRequest, MsrReadoutRequest, NetworkTelemetryRequest, NpuInventoryRequest,
    ProcessAffinityControlRequest, ProcessAffinityRequest, ProcessControlRequest,
    ProcessEnvironmentRequest, ProcessGpuRequest, ProcessIsolationRequest, ProcessListRequest,
    ProcessNetworkEscalationRequest, ProcessNetworkRequest, ProcessOpenFilesRequest,
    ProcessResourceControlRequest, ProcessResourcesRequest, ProcessThreadsRequest,
    RaplPowerRequest, SessionControlRequest, SessionInventoryRequest, SetupScriptRequest,
    SmbiosMemoryRequest, SocketInventoryRequest, StartupControlRequest, StartupEvidenceRequest,
    StartupInventoryRequest, StorageTelemetryRequest,
};
use taskmanager_platform_provider::{
    CpuThrottleProvider, GpuEngineRowsProvider, HardwareInventoryProvider, MsrReadoutProvider,
    NpuInventoryProvider, RaplPowerProvider, SmbiosMemoryProvider, SocketInventoryProvider,
};
use taskmanager_platform_runtime::ProviderRegistration;

use self::environment::{
    WinSessionControlProvider, WinSessionInventoryProvider, WinStartupControlProvider,
    WinStartupEvidenceProvider, WinStartupInventoryProvider,
};
use self::integration::{
    PendingSetupScriptProvider, WinCommandLaunchProvider, WinDesktopAppearanceProvider,
    WinDesktopNotificationProvider, WinResourceRevealProvider, WinUrlOpenProvider,
};
use self::power::WinPowerSupplyProvider;
use self::process::target_observation::{
    PendingProcessIsolationProvider, PendingProcessNetworkProvider, WinProcessAffinityProvider,
    WinProcessGpuProvider, WinProcessResourcesProvider,
};
use self::process::{
    PendingProcessNetworkEscalationProvider, WinProcessAffinityControlProvider,
    WinProcessControlProvider, WinProcessEnvironmentProvider, WinProcessListProvider,
    WinProcessOpenFilesProvider, WinProcessResourceControlProvider, WinProcessThreadsProvider,
};
use self::sensor::WinSensorProvider;
use self::service::{
    WinServiceControlProvider, WinServiceDependenciesProvider, WinServiceInventoryProvider,
    WinServiceLogSnapshotProvider, WinServiceLogStreamProvider,
};
use self::storage::{
    WinDirectoryUsageProvider, WinFilesystemHealthProvider, WinSmartSelfTestControlProvider,
    WinSmartSelfTestObservationProvider,
};
use self::system::{
    WinContainerRollupProvider, WinCpuTelemetryProvider, WinGpuTelemetryProvider,
    WinHardwareInventoryProvider, WinHostTelemetryProvider, WinMemoryTelemetryProvider,
    WinNetworkTelemetryProvider, WinSocketInventoryProvider, WinStorageTelemetryProvider,
};

mod entry_integration;
mod environment;
mod integration;
mod power;
mod process;
mod sensor;
mod service;
mod storage;
mod system;

pub use environment::WinEnvironmentProviders;
pub use integration::WinIntegrationProviders;
pub use power::WinPowerProviders;
pub use process::{
    WinProcessControlProviders, WinProcessObservationProviders, WinProcessProviders,
};
pub use sensor::WinSensorProviders;
pub use service::WinServiceProviders;
pub use storage::WinStorageProviders;
pub use system::{
    PendingCpuThrottleProvider, PendingMsrReadoutProvider, PendingRaplPowerProvider,
    PendingSmbiosMemoryProvider, WinGpuEngineRowsProvider, WinNpuInventoryProvider,
    WinSystemAuxiliaryProviders, WinSystemAuxiliaryProvidersParams, WinSystemObservationProviders,
    WinSystemProviders,
};

const HOST_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("windows.system.host");
const CPU_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("windows.system.cpu");
const MEMORY_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("windows.system.memory");
const STORAGE_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("windows.system.storage");
const NETWORK_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("windows.system.network");
const GPU_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("windows.system.gpu");
const GPU_ENGINE_ROWS_PROVIDER: ProviderId = ProviderId::borrowed("windows.system.gpu-engines");
const NPU_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("windows.accelerator.npu");
const SMBIOS_MEMORY_PROVIDER: ProviderId = ProviderId::borrowed("windows.telemetry.memory.smbios");
const RAPL_POWER_PROVIDER: ProviderId = ProviderId::borrowed("windows.telemetry.cpu.package-power");
const MSR_READOUT_PROVIDER: ProviderId = ProviderId::borrowed("windows.telemetry.cpu.msr");
const CPU_THROTTLE_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.telemetry.cpu.throttle-pending");
const SOCKET_INVENTORY_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.system.socket-inventory");
const HARDWARE_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("windows.hardware.inventory");
const CONTAINER_ROLLUP_PROVIDER: ProviderId = ProviderId::borrowed("windows.containers.wsl");
const PROCESS_LIST_PROVIDER: ProviderId = ProviderId::borrowed("windows.process.list");
const PROCESS_CONTROL_PROVIDER: ProviderId = ProviderId::borrowed("windows.process.control");
const PROCESS_NETWORK_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.process.insights.network");
const PROCESS_GPU_PROVIDER: ProviderId = ProviderId::borrowed("windows.process.insights.gpu");
const PROCESS_RESOURCES_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.process.insights.resources");
const PROCESS_ISOLATION_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.process.insights.isolation");
const PROCESS_THREADS_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.process.insights.threads");
const PROCESS_OPEN_FILES_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.process.insights.open_files");
const PROCESS_ENVIRONMENT_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.process.insights.environment");
const PROCESS_AFFINITY_PROVIDER: ProviderId = ProviderId::borrowed("windows.process.affinity");
const PROCESS_AFFINITY_CONTROL_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.process.affinity.control");
const PROCESS_RESOURCE_CONTROL_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.process.resource.control");
const PROCESS_NETWORK_ESCALATION_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.process.network.escalation");
const SERVICE_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("windows.service.inventory");
const SERVICE_DEPENDENCIES_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.service.dependencies");
const SERVICE_CONTROL_PROVIDER: ProviderId = ProviderId::borrowed("windows.service.control");
const SERVICE_LOG_SNAPSHOT_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.service.logs.snapshot");
const SERVICE_LOG_STREAM_PROVIDER: ProviderId = ProviderId::borrowed("windows.service.logs.stream");
const STARTUP_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("windows.startup.inventory");
const STARTUP_EVIDENCE_PROVIDER: ProviderId = ProviderId::borrowed("windows.startup.evidence");
const STARTUP_CONTROL_PROVIDER: ProviderId = ProviderId::borrowed("windows.startup.control");
const SESSION_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("windows.session.inventory");
const SESSION_CONTROL_PROVIDER: ProviderId = ProviderId::borrowed("windows.session.control");
const COMMAND_LAUNCH_PROVIDER: ProviderId = ProviderId::borrowed("windows.shell.command");
const RESOURCE_REVEAL_PROVIDER: ProviderId = ProviderId::borrowed("windows.shell.resource-reveal");
const URL_OPEN_PROVIDER: ProviderId = ProviderId::borrowed("windows.shell.url-open");
const DESKTOP_APPEARANCE_PROVIDER: ProviderId = ProviderId::borrowed("windows.desktop.appearance");
const DESKTOP_NOTIFICATION_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.alerts.desktop-notification");
const FIRST_RUN_SETUP_PROVIDER: ProviderId = ProviderId::borrowed("windows.first-run.setup-script");
const DIRECTORY_USAGE_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.storage.directory-usage");
const FILESYSTEM_HEALTH_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.storage.filesystem.registry");
const SMART_OBSERVATION_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.storage.smart.observation");
const SMART_CONTROL_PROVIDER: ProviderId = ProviderId::borrowed("windows.storage.smart.control");
const SENSOR_CAPABILITY_PROVIDER: ProviderId = ProviderId::borrowed("windows.sensor.registry");
const POWER_SUPPLY_CAPABILITY_PROVIDER: ProviderId =
    ProviderId::borrowed("windows.power-supply.registry");

/// Runtime registry consumed into isolated execution lanes.
///
/// A registry contains capability implementations, not a product SKU. Hardware
/// and optional system services remain runtime-discovered inside providers.
pub struct WindowsProviderRegistry {
    pub(crate) system: WinSystemProviders,
    pub(crate) processes: WinProcessProviders,
    pub(crate) services: WinServiceProviders,
    pub(crate) environment: WinEnvironmentProviders,
    pub(crate) integrations: WinIntegrationProviders,
    pub(crate) storage: WinStorageProviders,
    pub(crate) sensors: WinSensorProviders,
    pub(crate) power: WinPowerProviders,
}

/// Named composition input for [`WindowsProviderRegistry`].
///
/// Each field is one independently scheduled provider domain consumed once into
/// its own execution lane. This is the final OS-owned registry assembly, not
/// one runtime transaction; the names keep the eight application change axes
/// explicit without a positional argument list, and the input stays a set of
/// domain groups rather than one aggregate provider bag.
pub struct WindowsProviderRegistryParams {
    /// System telemetry and hardware inventory providers.
    pub system: WinSystemProviders,
    /// Process observation and control providers.
    pub processes: WinProcessProviders,
    /// Service inventory, dependency, control, and log providers.
    pub services: WinServiceProviders,
    /// Startup and session providers.
    pub environment: WinEnvironmentProviders,
    /// Shell and desktop integration providers.
    pub integrations: WinIntegrationProviders,
    /// Storage health and SMART providers.
    pub storage: WinStorageProviders,
    /// Sensor center providers.
    pub sensors: WinSensorProviders,
    /// Power supply providers.
    pub power: WinPowerProviders,
}

impl WindowsProviderRegistry {
    #[must_use]
    pub fn new(params: WindowsProviderRegistryParams) -> Self {
        Self {
            system: params.system,
            processes: params.processes,
            services: params.services,
            environment: params.environment,
            integrations: params.integrations,
            storage: params.storage,
            sensors: params.sensors,
            power: params.power,
        }
    }
}

/// Layer B of the three-axis parity ledger: the capability identities this
/// adapter registers a provider for, with the honest static source of each.
///
/// The list is declared AT the registration site and must stay in step with
/// [`windows_provider_registry`]: `Present` means the registered provider
/// really serves the capability, and `Absent(Unsupported)` marks a
/// registered-pending provider that can only answer a typed absence (the
/// Windows lib doc's typed-Unsupported set, enumerated in the contract test's
/// `PENDING_CAPABILITIES`). The matching proof is
/// `capability_surface_matches_the_live_catalog_and_the_pending_census`, which
/// compares this declaration with the live runtime catalog in both directions.
const REGISTERED_CAPABILITY_SOURCES: &[(CapabilityId, PlatformSource)] = &[
    // -- system telemetry, hardware inventory, accelerators ------------------
    (CapabilityId::TELEMETRY_HOST, PlatformSource::Present),
    (CapabilityId::TELEMETRY_CPU, PlatformSource::Present),
    (CapabilityId::TELEMETRY_MEMORY, PlatformSource::Present),
    (CapabilityId::TELEMETRY_STORAGE, PlatformSource::Present),
    (CapabilityId::TELEMETRY_NETWORK, PlatformSource::Present),
    (CapabilityId::TELEMETRY_GPU, PlatformSource::Present),
    (CapabilityId::TELEMETRY_GPU_ENGINES, PlatformSource::Present),
    (
        CapabilityId::NETWORK_SOCKET_INVENTORY,
        PlatformSource::Present,
    ),
    (CapabilityId::ACCELERATOR_NPU, PlatformSource::Present),
    (CapabilityId::HARDWARE_INVENTORY, PlatformSource::Present),
    (CapabilityId::CONTAINERS, PlatformSource::Present),
    (CapabilityId::SENSORS, PlatformSource::Present),
    (CapabilityId::POWER_SUPPLIES, PlatformSource::Present),
    // -- process observation and control -------------------------------------
    (CapabilityId::PROCESS_LIST, PlatformSource::Present),
    (CapabilityId::PROCESS_CONTROL, PlatformSource::Present),
    (
        CapabilityId::PROCESS_INSIGHTS_NETWORK,
        PlatformSource::Present,
    ),
    (CapabilityId::PROCESS_INSIGHTS_GPU, PlatformSource::Present),
    (
        CapabilityId::PROCESS_INSIGHTS_RESOURCES,
        PlatformSource::Present,
    ),
    (
        CapabilityId::PROCESS_INSIGHTS_ISOLATION,
        PlatformSource::Present,
    ),
    (
        CapabilityId::PROCESS_INSIGHTS_THREADS,
        PlatformSource::Present,
    ),
    (
        CapabilityId::PROCESS_INSIGHTS_OPEN_FILES,
        PlatformSource::Present,
    ),
    (
        CapabilityId::PROCESS_INSIGHTS_ENVIRONMENT,
        PlatformSource::Present,
    ),
    (CapabilityId::PROCESS_AFFINITY, PlatformSource::Present),
    (
        CapabilityId::PROCESS_AFFINITY_CONTROL,
        PlatformSource::Present,
    ),
    (
        CapabilityId::PROCESS_RESOURCE_CONTROL,
        PlatformSource::Present,
    ),
    // -- services, startup, sessions ----------------------------------------
    (CapabilityId::SERVICES, PlatformSource::Present),
    (CapabilityId::SERVICE_DEPENDENCIES, PlatformSource::Present),
    (CapabilityId::SERVICE_CONTROL, PlatformSource::Present),
    (CapabilityId::SERVICE_LOGS, PlatformSource::Present),
    (CapabilityId::SERVICE_LOG_STREAM, PlatformSource::Present),
    (CapabilityId::STARTUP, PlatformSource::Present),
    (CapabilityId::STARTUP_EVIDENCE, PlatformSource::Present),
    (CapabilityId::STARTUP_CONTROL, PlatformSource::Present),
    (CapabilityId::SESSIONS, PlatformSource::Present),
    (CapabilityId::SESSION_CONTROL, PlatformSource::Present),
    // -- shell integration ---------------------------------------------------
    (CapabilityId::COMMAND_LAUNCH, PlatformSource::Present),
    (CapabilityId::RESOURCE_REVEAL, PlatformSource::Present),
    (CapabilityId::URL_OPEN, PlatformSource::Present),
    (CapabilityId::DESKTOP_APPEARANCE, PlatformSource::Present),
    (CapabilityId::DESKTOP_NOTIFY, PlatformSource::Present),
    // -- storage ------------------------------------------------------------
    (CapabilityId::STORAGE_HEALTH, PlatformSource::Present),
    (CapabilityId::SMART, PlatformSource::Present),
    (CapabilityId::SMART_CONTROL, PlatformSource::Present),
    (CapabilityId::DIRECTORY_USAGE, PlatformSource::Present),
    // -- registered-pending lanes: typed absence only -----------------------
    (CapabilityId::PROCESS_NETWORK_ESCALATION, absent()),
    (CapabilityId::FIRST_RUN_SETUP, absent()),
    (CapabilityId::TELEMETRY_MEMORY_SMBIOS, absent()),
    (CapabilityId::TELEMETRY_CPU_PACKAGE_POWER, absent()),
    (CapabilityId::TELEMETRY_CPU_MSR, absent()),
    (CapabilityId::TELEMETRY_CPU_THROTTLE, absent()),
];

/// The typed honest absence for a registered-pending lane.
const fn absent() -> PlatformSource {
    PlatformSource::Absent(CapabilityStatus::Unsupported)
}

/// The Windows layer-B capability surface: the lanes above keep their declared
/// source, and every other product-expected identity answers
/// `Absent(Unsupported)` because this adapter registers no source for it.
#[must_use]
pub fn capability_surface() -> PlatformCapabilitySurface {
    PlatformCapabilitySurface::declaring(PlatformAxis::Windows, REGISTERED_CAPABILITY_SOURCES)
}

pub(super) fn windows_provider_registry() -> WindowsProviderRegistry {
    WindowsProviderRegistry::new(WindowsProviderRegistryParams {
        system: WinSystemProviders::new(
            WinSystemObservationProviders::new(
                ProviderRegistration::<HostTelemetryRequest, _>::new(
                    HOST_TELEMETRY_PROVIDER.clone(),
                    WinHostTelemetryProvider::new(),
                ),
                ProviderRegistration::<CpuTelemetryRequest, _>::new(
                    CPU_TELEMETRY_PROVIDER.clone(),
                    WinCpuTelemetryProvider::new(),
                ),
                ProviderRegistration::<MemoryTelemetryRequest, _>::new(
                    MEMORY_TELEMETRY_PROVIDER.clone(),
                    WinMemoryTelemetryProvider::new(),
                ),
                ProviderRegistration::<StorageTelemetryRequest, _>::new(
                    STORAGE_TELEMETRY_PROVIDER.clone(),
                    WinStorageTelemetryProvider::new(),
                ),
                ProviderRegistration::<NetworkTelemetryRequest, _>::new(
                    NETWORK_TELEMETRY_PROVIDER.clone(),
                    WinNetworkTelemetryProvider::new(),
                ),
                ProviderRegistration::<GpuTelemetryRequest, _>::new(
                    GPU_TELEMETRY_PROVIDER.clone(),
                    WinGpuTelemetryProvider::new(),
                ),
                ProviderRegistration::<ContainerRollupRequest, _>::new(
                    CONTAINER_ROLLUP_PROVIDER.clone(),
                    WinContainerRollupProvider::new(),
                ),
            ),
            WinSystemAuxiliaryProviders::new(WinSystemAuxiliaryProvidersParams {
                hardware_inventory: ProviderRegistration::<HardwareInventoryRequest, _>::new(
                    HARDWARE_INVENTORY_PROVIDER.clone(),
                    Box::new(WinHardwareInventoryProvider::new())
                        as Box<dyn HardwareInventoryProvider>,
                ),
                gpu_engine_rows: ProviderRegistration::<GpuEngineRowsRequest, _>::new(
                    GPU_ENGINE_ROWS_PROVIDER.clone(),
                    Box::new(WinGpuEngineRowsProvider::new()) as Box<dyn GpuEngineRowsProvider>,
                ),
                npu_inventory: ProviderRegistration::<NpuInventoryRequest, _>::new(
                    NPU_INVENTORY_PROVIDER.clone(),
                    Box::new(WinNpuInventoryProvider::new()) as Box<dyn NpuInventoryProvider>,
                ),
                smbios_memory: ProviderRegistration::<SmbiosMemoryRequest, _>::new(
                    SMBIOS_MEMORY_PROVIDER.clone(),
                    Box::new(PendingSmbiosMemoryProvider) as Box<dyn SmbiosMemoryProvider>,
                ),
                rapl_power: ProviderRegistration::<RaplPowerRequest, _>::new(
                    RAPL_POWER_PROVIDER.clone(),
                    Box::new(PendingRaplPowerProvider) as Box<dyn RaplPowerProvider>,
                ),
                msr_readout: ProviderRegistration::<MsrReadoutRequest, _>::new(
                    MSR_READOUT_PROVIDER.clone(),
                    Box::new(PendingMsrReadoutProvider) as Box<dyn MsrReadoutProvider>,
                ),
                cpu_throttle: ProviderRegistration::<CpuThrottleRequest, _>::new(
                    CPU_THROTTLE_PROVIDER.clone(),
                    Box::new(PendingCpuThrottleProvider) as Box<dyn CpuThrottleProvider>,
                ),
                socket_inventory: ProviderRegistration::<SocketInventoryRequest, _>::new(
                    SOCKET_INVENTORY_PROVIDER.clone(),
                    Box::new(WinSocketInventoryProvider) as Box<dyn SocketInventoryProvider>,
                ),
            }),
        ),
        processes: WinProcessProviders::new(
            WinProcessObservationProviders::new(
                ProviderRegistration::<ProcessListRequest, _>::new(
                    PROCESS_LIST_PROVIDER.clone(),
                    WinProcessListProvider::new(),
                ),
                ProviderRegistration::<ProcessNetworkRequest, _>::new(
                    PROCESS_NETWORK_PROVIDER.clone(),
                    PendingProcessNetworkProvider,
                ),
                ProviderRegistration::<ProcessGpuRequest, _>::new(
                    PROCESS_GPU_PROVIDER.clone(),
                    WinProcessGpuProvider::new(),
                ),
                ProviderRegistration::<ProcessResourcesRequest, _>::new(
                    PROCESS_RESOURCES_PROVIDER.clone(),
                    WinProcessResourcesProvider::new(),
                ),
                ProviderRegistration::<ProcessIsolationRequest, _>::new(
                    PROCESS_ISOLATION_PROVIDER.clone(),
                    PendingProcessIsolationProvider,
                ),
                ProviderRegistration::<ProcessThreadsRequest, _>::new(
                    PROCESS_THREADS_PROVIDER.clone(),
                    WinProcessThreadsProvider,
                ),
                ProviderRegistration::<ProcessAffinityRequest, _>::new(
                    PROCESS_AFFINITY_PROVIDER.clone(),
                    WinProcessAffinityProvider,
                ),
            )
            .with_open_files(ProviderRegistration::<ProcessOpenFilesRequest, _>::new(
                PROCESS_OPEN_FILES_PROVIDER.clone(),
                WinProcessOpenFilesProvider,
            ))
            .with_environment(
                ProviderRegistration::<ProcessEnvironmentRequest, _>::new(
                    PROCESS_ENVIRONMENT_PROVIDER.clone(),
                    WinProcessEnvironmentProvider,
                ),
            ),
            WinProcessControlProviders::new(
                ProviderRegistration::<ProcessAffinityControlRequest, _>::new(
                    PROCESS_AFFINITY_CONTROL_PROVIDER.clone(),
                    WinProcessAffinityControlProvider,
                ),
                ProviderRegistration::<ProcessResourceControlRequest, _>::new(
                    PROCESS_RESOURCE_CONTROL_PROVIDER.clone(),
                    WinProcessResourceControlProvider,
                ),
                ProviderRegistration::<ProcessNetworkEscalationRequest, _>::new(
                    PROCESS_NETWORK_ESCALATION_PROVIDER.clone(),
                    PendingProcessNetworkEscalationProvider,
                ),
                ProviderRegistration::<ProcessControlRequest, _>::new(
                    PROCESS_CONTROL_PROVIDER.clone(),
                    WinProcessControlProvider::new(),
                ),
            ),
        ),
        services: WinServiceProviders::new(
            ProviderRegistration::new(
                SERVICE_INVENTORY_PROVIDER.clone(),
                WinServiceInventoryProvider::new(),
            ),
            ProviderRegistration::new(
                SERVICE_DEPENDENCIES_PROVIDER.clone(),
                WinServiceDependenciesProvider::new(),
            ),
            ProviderRegistration::new(
                SERVICE_CONTROL_PROVIDER.clone(),
                WinServiceControlProvider::new(),
            ),
            ProviderRegistration::new(
                SERVICE_LOG_SNAPSHOT_PROVIDER.clone(),
                WinServiceLogSnapshotProvider::new(),
            ),
            ProviderRegistration::new(
                SERVICE_LOG_STREAM_PROVIDER.clone(),
                WinServiceLogStreamProvider,
            ),
        ),
        environment: WinEnvironmentProviders::new(
            ProviderRegistration::<StartupInventoryRequest, _>::new(
                STARTUP_INVENTORY_PROVIDER.clone(),
                WinStartupInventoryProvider::new(),
            ),
            ProviderRegistration::<StartupEvidenceRequest, _>::new(
                STARTUP_EVIDENCE_PROVIDER.clone(),
                WinStartupEvidenceProvider,
            ),
            ProviderRegistration::<StartupControlRequest, _>::new(
                STARTUP_CONTROL_PROVIDER.clone(),
                WinStartupControlProvider,
            ),
            ProviderRegistration::<SessionInventoryRequest, _>::new(
                SESSION_INVENTORY_PROVIDER.clone(),
                WinSessionInventoryProvider,
            ),
            ProviderRegistration::<SessionControlRequest, _>::new(
                SESSION_CONTROL_PROVIDER.clone(),
                WinSessionControlProvider,
            ),
        ),
        integrations: WinIntegrationProviders::new(
            ProviderRegistration::new(COMMAND_LAUNCH_PROVIDER.clone(), WinCommandLaunchProvider),
            ProviderRegistration::new(
                RESOURCE_REVEAL_PROVIDER.clone(),
                WinResourceRevealProvider::new(),
            ),
            ProviderRegistration::new(URL_OPEN_PROVIDER.clone(), WinUrlOpenProvider),
            ProviderRegistration::new(
                DESKTOP_APPEARANCE_PROVIDER.clone(),
                WinDesktopAppearanceProvider,
            ),
        )
        .with_desktop_notification(ProviderRegistration::<DesktopNotificationRequest, _>::new(
            DESKTOP_NOTIFICATION_PROVIDER.clone(),
            WinDesktopNotificationProvider,
        ))
        .with_setup_script(ProviderRegistration::<SetupScriptRequest, _>::new(
            FIRST_RUN_SETUP_PROVIDER.clone(),
            PendingSetupScriptProvider,
        )),
        storage: WinStorageProviders::new(
            ProviderRegistration::new(
                FILESYSTEM_HEALTH_PROVIDER.clone(),
                WinFilesystemHealthProvider::new(),
            ),
            ProviderRegistration::new(
                SMART_OBSERVATION_PROVIDER.clone(),
                WinSmartSelfTestObservationProvider::new(),
            ),
            ProviderRegistration::new(
                SMART_CONTROL_PROVIDER.clone(),
                WinSmartSelfTestControlProvider::new(),
            ),
        )
        .with_directory_usage(ProviderRegistration::new(
            DIRECTORY_USAGE_PROVIDER.clone(),
            WinDirectoryUsageProvider::new(),
        )),
        sensors: WinSensorProviders::new(ProviderRegistration::new(
            SENSOR_CAPABILITY_PROVIDER.clone(),
            WinSensorProvider::new(),
        )),
        power: WinPowerProviders::new(ProviderRegistration::new(
            POWER_SUPPLY_CAPABILITY_PROVIDER.clone(),
            WinPowerSupplyProvider,
        )),
    })
}
