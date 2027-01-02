//! macOS construction registry for platform-neutral capability providers.
//!
//! Provider interfaces live in `taskmanager-platform-provider`, the single
//! public authority shared with the Linux adapter. This module only groups
//! concrete macOS providers for composition; the groups never imply a shared
//! execution lane.
//!
//! Safe-crate implementations cover system/process/startup/services/power/
//! sensors/storage/integration; providers without a safe source (GPU,
//! per-process network, isolation, affinity, service dependencies, session
//! control, boot evidence, the per-fd open-files insight, desktop
//! notifications, first-run setup) register here with typed unsupported
//! outcomes — honest capability publication, never fabricated observations
//! (ADR-019).

use taskforest_contract::{
    CapabilityId, CapabilityStatus, PlatformAxis, PlatformCapabilitySurface, PlatformSource,
};
use taskforest_core::ProviderId;
use taskmanager_application::{
    ContainerRollupRequest, CpuTelemetryRequest, CpuThrottleRequest, DesktopNotificationRequest,
    GpuEngineRowsRequest, GpuTelemetryRequest, HardwareInventoryRequest, HostTelemetryRequest,
    MemoryTelemetryRequest, MsrReadoutRequest, NetworkTelemetryRequest, NpuInventoryRequest,
    ProcessAffinityControlRequest, ProcessAffinityRequest, ProcessControlRequest,
    ProcessGpuRequest, ProcessIsolationRequest, ProcessListRequest,
    ProcessNetworkEscalationRequest, ProcessNetworkRequest, ProcessOpenFilesRequest,
    ProcessResourceControlRequest, ProcessResourcesRequest, ProcessThreadsRequest,
    RaplPowerRequest, SessionControlRequest, SessionInventoryRequest, SetupScriptRequest,
    SmbiosMemoryRequest, StartupControlRequest, StartupEvidenceRequest, StartupInventoryRequest,
    StorageTelemetryRequest,
};
use taskmanager_platform_provider::{
    CpuThrottleProvider, GpuEngineRowsProvider, HardwareInventoryProvider, MsrReadoutProvider,
    NpuInventoryProvider, RaplPowerProvider, SmbiosMemoryProvider,
};
use taskmanager_platform_runtime::ProviderRegistration;

use self::environment::{
    MacSessionInventoryProvider, MacStartupControlProvider, MacStartupEvidenceProvider,
    MacStartupInventoryProvider, PendingSessionControlProvider,
};
use self::gpu::MacGpuTelemetryProvider;
use self::integration::{
    MacCommandLaunchProvider, MacDesktopAppearanceProvider, MacResourceRevealProvider,
    MacUrlOpenProvider, PendingDesktopNotificationProvider, PendingSetupScriptProvider,
};
use self::power::MacPowerSupplyProvider;
use self::process::{
    MacProcessControlProvider, MacProcessListProvider, MacProcessResourcesProvider,
    PendingProcessAffinityControlProvider, PendingProcessAffinityProvider,
    PendingProcessGpuProvider, PendingProcessIsolationProvider,
    PendingProcessNetworkEscalationProvider, PendingProcessNetworkProvider,
    PendingProcessOpenFilesProvider, PendingProcessResourceControlProvider,
    PendingProcessThreadsProvider,
};
use self::sensor::MacSensorProvider;
use self::service::{
    MacServiceControlProvider, MacServiceInventoryProvider, MacServiceLogSnapshotProvider,
    PendingServiceDependenciesProvider, PendingServiceLogStreamProvider,
};
use self::storage::{
    MacFilesystemHealthProvider, MacSmartSelfTestControlProvider,
    MacSmartSelfTestObservationProvider, MacStorageTelemetryProvider,
};
use self::system::{
    MacContainerRollupProvider, MacCpuTelemetryProvider, MacHardwareInventoryProvider,
    MacHostTelemetryProvider, MacMemoryTelemetryProvider, MacNetworkTelemetryProvider,
};

mod directory_usage;
mod energy_facts;
mod environment;
mod gpu;
mod integration;
mod power;
mod process;
mod process_facts;
mod sensor;
mod service;
mod storage;
mod system;

pub use environment::MacEnvironmentProviders;
pub use integration::MacIntegrationProviders;
pub use power::MacPowerProviders;
pub use process::{
    MacProcessControlProviders, MacProcessObservationProviders, MacProcessProviders,
};
pub use sensor::MacSensorProviders;
pub use service::MacServiceProviders;
pub use storage::{MacDirectoryUsageProvider, MacStorageProviders};
pub use system::{
    MacSystemAuxiliaryProviders, MacSystemAuxiliaryProvidersParams, MacSystemObservationProviders,
    MacSystemProviders, PendingCpuThrottleProvider, PendingGpuEngineRowsProvider,
    PendingMsrReadoutProvider, PendingNpuInventoryProvider, PendingRaplPowerProvider,
    PendingSmbiosMemoryProvider,
};

const HOST_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("macos.system.host");
const CPU_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("macos.system.cpu");
const MEMORY_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("macos.system.memory");
const STORAGE_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("macos.system.storage");
const NETWORK_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("macos.system.network");
const GPU_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("macos.system.gpu");
const GPU_ENGINE_ROWS_PROVIDER: ProviderId = ProviderId::borrowed("macos.system.gpu-engines");
const NPU_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("macos.accelerator.npu");
const SMBIOS_MEMORY_PROVIDER: ProviderId = ProviderId::borrowed("macos.telemetry.memory.smbios");
const RAPL_POWER_PROVIDER: ProviderId = ProviderId::borrowed("macos.telemetry.cpu.package-power");
const MSR_READOUT_PROVIDER: ProviderId = ProviderId::borrowed("macos.telemetry.cpu.msr");
const CPU_THROTTLE_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.telemetry.cpu.throttle-pending");
const HARDWARE_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("macos.hardware.inventory");
const CONTAINER_ROLLUP_PROVIDER: ProviderId = ProviderId::borrowed("macos.containers.unavailable");
const PROCESS_LIST_PROVIDER: ProviderId = ProviderId::borrowed("macos.process.list");
const PROCESS_CONTROL_PROVIDER: ProviderId = ProviderId::borrowed("macos.process.control");
const PROCESS_NETWORK_PROVIDER: ProviderId = ProviderId::borrowed("macos.process.insights.network");
const PROCESS_GPU_PROVIDER: ProviderId = ProviderId::borrowed("macos.process.insights.gpu");
const PROCESS_RESOURCES_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.process.insights.resources");
const PROCESS_ISOLATION_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.process.insights.isolation");
const PROCESS_THREADS_PROVIDER: ProviderId = ProviderId::borrowed("macos.process.insights.threads");
const PROCESS_AFFINITY_PROVIDER: ProviderId = ProviderId::borrowed("macos.process.affinity");
const PROCESS_AFFINITY_CONTROL_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.process.affinity.control");
const PROCESS_RESOURCE_CONTROL_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.process.resource.control");
const PROCESS_OPEN_FILES_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.process.insights.open_files");
const PROCESS_NETWORK_ESCALATION_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.process.network.escalation");
const SERVICE_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("macos.service.inventory");
const SERVICE_DEPENDENCIES_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.service.dependencies");
const SERVICE_CONTROL_PROVIDER: ProviderId = ProviderId::borrowed("macos.service.control");
const SERVICE_LOG_SNAPSHOT_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.service.logs.snapshot");
const SERVICE_LOG_STREAM_PROVIDER: ProviderId = ProviderId::borrowed("macos.service.logs.stream");
const STARTUP_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("macos.startup.inventory");
const STARTUP_EVIDENCE_PROVIDER: ProviderId = ProviderId::borrowed("macos.startup.evidence");
const STARTUP_CONTROL_PROVIDER: ProviderId = ProviderId::borrowed("macos.startup.control");
const SESSION_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("macos.session.inventory");
const SESSION_CONTROL_PROVIDER: ProviderId = ProviderId::borrowed("macos.session.control");
const COMMAND_LAUNCH_PROVIDER: ProviderId = ProviderId::borrowed("macos.shell.command");
const RESOURCE_REVEAL_PROVIDER: ProviderId = ProviderId::borrowed("macos.shell.resource-reveal");
const URL_OPEN_PROVIDER: ProviderId = ProviderId::borrowed("macos.shell.url-open");
const DESKTOP_APPEARANCE_PROVIDER: ProviderId = ProviderId::borrowed("macos.desktop.appearance");
const DESKTOP_NOTIFICATION_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.alerts.desktop-notification");
const FIRST_RUN_SETUP_PROVIDER: ProviderId = ProviderId::borrowed("macos.first-run.setup-script");
const FILESYSTEM_HEALTH_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.storage.filesystem.registry");
const SMART_OBSERVATION_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.storage.smart.observation");
const SMART_CONTROL_PROVIDER: ProviderId = ProviderId::borrowed("macos.storage.smart.control");
const DIRECTORY_USAGE_PROVIDER: ProviderId = ProviderId::borrowed("macos.storage.directory-usage");
const SENSOR_CAPABILITY_PROVIDER: ProviderId = ProviderId::borrowed("macos.sensor.registry");
const POWER_SUPPLY_CAPABILITY_PROVIDER: ProviderId =
    ProviderId::borrowed("macos.power-supply.registry");

/// Runtime registry consumed into isolated execution lanes.
///
/// A registry contains capability implementations, not a product SKU. Hardware
/// and optional system services remain runtime-discovered inside providers.
pub struct MacOsProviderRegistry {
    pub(crate) system: MacSystemProviders,
    pub(crate) processes: MacProcessProviders,
    pub(crate) services: MacServiceProviders,
    pub(crate) environment: MacEnvironmentProviders,
    pub(crate) integrations: MacIntegrationProviders,
    pub(crate) storage: MacStorageProviders,
    pub(crate) sensors: MacSensorProviders,
    pub(crate) power: MacPowerProviders,
}

/// Named composition input for [`MacOsProviderRegistry`].
///
/// Each field is one independently scheduled provider domain consumed once into
/// its own execution lane. The names keep the eight application change axes
/// explicit without a positional argument list, and the input stays a set of
/// domain groups rather than one aggregate provider bag.
pub struct MacOsProviderRegistryParams {
    /// System telemetry and hardware inventory providers.
    pub system: MacSystemProviders,
    /// Process observation and control providers.
    pub processes: MacProcessProviders,
    /// Service inventory, dependency, control, and log providers.
    pub services: MacServiceProviders,
    /// Startup and session providers.
    pub environment: MacEnvironmentProviders,
    /// Shell and desktop integration providers.
    pub integrations: MacIntegrationProviders,
    /// Storage health and SMART providers.
    pub storage: MacStorageProviders,
    /// Sensor center providers.
    pub sensors: MacSensorProviders,
    /// Power supply providers.
    pub power: MacPowerProviders,
}

impl MacOsProviderRegistry {
    #[must_use]
    pub fn new(params: MacOsProviderRegistryParams) -> Self {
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
/// [`macos_provider_registry`]: `Present` means the registered provider really
/// serves the capability, and `Absent(Unsupported)` marks a registered-pending
/// provider that can only answer a typed absence (the macOS lib doc's
/// typed-Unsupported set). The matching proof is
/// `capability_surface_matches_the_live_catalog_and_the_pending_census`, which
/// compares this declaration with the live runtime catalog in both directions
/// and asserts the registered-pending lanes are exactly the ones the contract
/// test lists.
const REGISTERED_CAPABILITY_SOURCES: &[(CapabilityId, PlatformSource)] = &[
    // -- system telemetry and hardware inventory (real sources) --------------
    (CapabilityId::TELEMETRY_HOST, PlatformSource::Present),
    (CapabilityId::TELEMETRY_CPU, PlatformSource::Present),
    (CapabilityId::TELEMETRY_MEMORY, PlatformSource::Present),
    (CapabilityId::TELEMETRY_STORAGE, PlatformSource::Present),
    (CapabilityId::TELEMETRY_NETWORK, PlatformSource::Present),
    (CapabilityId::TELEMETRY_GPU, PlatformSource::Present),
    (CapabilityId::HARDWARE_INVENTORY, PlatformSource::Present),
    // -- process list -------------------------------------------------------
    (CapabilityId::PROCESS_LIST, PlatformSource::Present),
    // -- services, startup and sessions ------------------------------------
    (CapabilityId::SERVICES, PlatformSource::Present),
    (CapabilityId::SERVICE_CONTROL, PlatformSource::Present),
    (CapabilityId::SERVICE_LOGS, PlatformSource::Present),
    (CapabilityId::STARTUP, PlatformSource::Present),
    (CapabilityId::STARTUP_EVIDENCE, PlatformSource::Present),
    (CapabilityId::STARTUP_CONTROL, PlatformSource::Present),
    (CapabilityId::SESSIONS, PlatformSource::Present),
    // -- shell integration -------------------------------------------------
    (CapabilityId::COMMAND_LAUNCH, PlatformSource::Present),
    (CapabilityId::URL_OPEN, PlatformSource::Present),
    (CapabilityId::DESKTOP_APPEARANCE, PlatformSource::Present),
    // -- storage, sensors, power -------------------------------------------
    (CapabilityId::STORAGE_HEALTH, PlatformSource::Present),
    (CapabilityId::SMART, PlatformSource::Present),
    (CapabilityId::SMART_CONTROL, PlatformSource::Present),
    (CapabilityId::DIRECTORY_USAGE, PlatformSource::Present),
    (CapabilityId::SENSORS, PlatformSource::Present),
    (CapabilityId::POWER_SUPPLIES, PlatformSource::Present),
    // -- registered-pending lanes: typed absence only -----------------------
    (CapabilityId::CONTAINERS, absent()),
    (CapabilityId::PROCESS_NETWORK_ESCALATION, absent()),
    (CapabilityId::PROCESS_CONTROL, absent()),
    (CapabilityId::PROCESS_INSIGHTS_NETWORK, absent()),
    (CapabilityId::PROCESS_INSIGHTS_GPU, absent()),
    (CapabilityId::PROCESS_INSIGHTS_RESOURCES, absent()),
    (CapabilityId::PROCESS_INSIGHTS_ISOLATION, absent()),
    (CapabilityId::PROCESS_INSIGHTS_THREADS, absent()),
    (CapabilityId::PROCESS_INSIGHTS_OPEN_FILES, absent()),
    (CapabilityId::PROCESS_AFFINITY, absent()),
    (CapabilityId::PROCESS_AFFINITY_CONTROL, absent()),
    (CapabilityId::PROCESS_RESOURCE_CONTROL, absent()),
    (CapabilityId::SERVICE_DEPENDENCIES, absent()),
    (CapabilityId::SERVICE_LOG_STREAM, absent()),
    (CapabilityId::SESSION_CONTROL, absent()),
    (CapabilityId::RESOURCE_REVEAL, absent()),
    (CapabilityId::DESKTOP_NOTIFY, absent()),
    (CapabilityId::FIRST_RUN_SETUP, absent()),
    (CapabilityId::TELEMETRY_GPU_ENGINES, absent()),
    (CapabilityId::ACCELERATOR_NPU, absent()),
    (CapabilityId::TELEMETRY_MEMORY_SMBIOS, absent()),
    (CapabilityId::TELEMETRY_CPU_PACKAGE_POWER, absent()),
    (CapabilityId::TELEMETRY_CPU_MSR, absent()),
    (CapabilityId::TELEMETRY_CPU_THROTTLE, absent()),
];

/// The typed honest absence for a registered-pending lane.
const fn absent() -> PlatformSource {
    PlatformSource::Absent(CapabilityStatus::Unsupported)
}

/// The macOS layer-B capability surface: the lanes above keep their declared
/// source, and every other product-expected identity answers
/// `Absent(Unsupported)` because this adapter registers no source for it.
#[must_use]
pub fn capability_surface() -> PlatformCapabilitySurface {
    PlatformCapabilitySurface::declaring(PlatformAxis::Macos, REGISTERED_CAPABILITY_SOURCES)
}

pub(super) fn macos_provider_registry() -> MacOsProviderRegistry {
    MacOsProviderRegistry::new(MacOsProviderRegistryParams {
        system: MacSystemProviders::new(
            MacSystemObservationProviders::new(
                ProviderRegistration::<HostTelemetryRequest, _>::new(
                    HOST_TELEMETRY_PROVIDER.clone(),
                    MacHostTelemetryProvider::new(),
                ),
                ProviderRegistration::<CpuTelemetryRequest, _>::new(
                    CPU_TELEMETRY_PROVIDER.clone(),
                    MacCpuTelemetryProvider::new(),
                ),
                ProviderRegistration::<MemoryTelemetryRequest, _>::new(
                    MEMORY_TELEMETRY_PROVIDER.clone(),
                    MacMemoryTelemetryProvider::new(),
                ),
                ProviderRegistration::<StorageTelemetryRequest, _>::new(
                    STORAGE_TELEMETRY_PROVIDER.clone(),
                    MacStorageTelemetryProvider::new(),
                ),
                ProviderRegistration::<NetworkTelemetryRequest, _>::new(
                    NETWORK_TELEMETRY_PROVIDER.clone(),
                    MacNetworkTelemetryProvider::new(),
                ),
                ProviderRegistration::<GpuTelemetryRequest, _>::new(
                    GPU_TELEMETRY_PROVIDER.clone(),
                    MacGpuTelemetryProvider::new(),
                ),
                ProviderRegistration::<ContainerRollupRequest, _>::new(
                    CONTAINER_ROLLUP_PROVIDER.clone(),
                    MacContainerRollupProvider,
                ),
            ),
            MacSystemAuxiliaryProviders::new(MacSystemAuxiliaryProvidersParams {
                hardware_inventory: ProviderRegistration::<HardwareInventoryRequest, _>::new(
                    HARDWARE_INVENTORY_PROVIDER.clone(),
                    Box::new(MacHardwareInventoryProvider::new())
                        as Box<dyn HardwareInventoryProvider>,
                ),
                gpu_engine_rows: ProviderRegistration::<GpuEngineRowsRequest, _>::new(
                    GPU_ENGINE_ROWS_PROVIDER.clone(),
                    Box::new(PendingGpuEngineRowsProvider) as Box<dyn GpuEngineRowsProvider>,
                ),
                npu_inventory: ProviderRegistration::<NpuInventoryRequest, _>::new(
                    NPU_INVENTORY_PROVIDER.clone(),
                    Box::new(PendingNpuInventoryProvider) as Box<dyn NpuInventoryProvider>,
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
            }),
        ),
        processes: MacProcessProviders::new(
            MacProcessObservationProviders::new(
                ProviderRegistration::<ProcessListRequest, _>::new(
                    PROCESS_LIST_PROVIDER.clone(),
                    MacProcessListProvider::new(),
                ),
                ProviderRegistration::<ProcessNetworkRequest, _>::new(
                    PROCESS_NETWORK_PROVIDER.clone(),
                    PendingProcessNetworkProvider,
                ),
                ProviderRegistration::<ProcessGpuRequest, _>::new(
                    PROCESS_GPU_PROVIDER.clone(),
                    PendingProcessGpuProvider,
                ),
                ProviderRegistration::<ProcessResourcesRequest, _>::new(
                    PROCESS_RESOURCES_PROVIDER.clone(),
                    MacProcessResourcesProvider::new(),
                ),
                ProviderRegistration::<ProcessIsolationRequest, _>::new(
                    PROCESS_ISOLATION_PROVIDER.clone(),
                    PendingProcessIsolationProvider,
                ),
                ProviderRegistration::<ProcessThreadsRequest, _>::new(
                    PROCESS_THREADS_PROVIDER.clone(),
                    PendingProcessThreadsProvider,
                ),
                ProviderRegistration::<ProcessAffinityRequest, _>::new(
                    PROCESS_AFFINITY_PROVIDER.clone(),
                    PendingProcessAffinityProvider,
                ),
            )
            .with_open_files(ProviderRegistration::<ProcessOpenFilesRequest, _>::new(
                PROCESS_OPEN_FILES_PROVIDER.clone(),
                PendingProcessOpenFilesProvider,
            )),
            MacProcessControlProviders::new(
                ProviderRegistration::<ProcessAffinityControlRequest, _>::new(
                    PROCESS_AFFINITY_CONTROL_PROVIDER.clone(),
                    PendingProcessAffinityControlProvider,
                ),
                ProviderRegistration::<ProcessControlRequest, _>::new(
                    PROCESS_CONTROL_PROVIDER.clone(),
                    MacProcessControlProvider::new(),
                ),
                ProviderRegistration::<ProcessResourceControlRequest, _>::new(
                    PROCESS_RESOURCE_CONTROL_PROVIDER.clone(),
                    PendingProcessResourceControlProvider,
                ),
                ProviderRegistration::<ProcessNetworkEscalationRequest, _>::new(
                    PROCESS_NETWORK_ESCALATION_PROVIDER.clone(),
                    PendingProcessNetworkEscalationProvider,
                ),
            ),
        ),
        services: MacServiceProviders::new(
            ProviderRegistration::new(
                SERVICE_INVENTORY_PROVIDER.clone(),
                MacServiceInventoryProvider,
            ),
            ProviderRegistration::new(
                SERVICE_DEPENDENCIES_PROVIDER.clone(),
                PendingServiceDependenciesProvider,
            ),
            ProviderRegistration::new(SERVICE_CONTROL_PROVIDER.clone(), MacServiceControlProvider),
            ProviderRegistration::new(
                SERVICE_LOG_SNAPSHOT_PROVIDER.clone(),
                MacServiceLogSnapshotProvider,
            ),
            ProviderRegistration::new(
                SERVICE_LOG_STREAM_PROVIDER.clone(),
                PendingServiceLogStreamProvider,
            ),
        ),
        environment: MacEnvironmentProviders::new(
            ProviderRegistration::<StartupInventoryRequest, _>::new(
                STARTUP_INVENTORY_PROVIDER.clone(),
                MacStartupInventoryProvider,
            ),
            ProviderRegistration::<StartupEvidenceRequest, _>::new(
                STARTUP_EVIDENCE_PROVIDER.clone(),
                MacStartupEvidenceProvider,
            ),
            ProviderRegistration::<StartupControlRequest, _>::new(
                STARTUP_CONTROL_PROVIDER.clone(),
                MacStartupControlProvider,
            ),
            ProviderRegistration::<SessionInventoryRequest, _>::new(
                SESSION_INVENTORY_PROVIDER.clone(),
                MacSessionInventoryProvider,
            ),
            ProviderRegistration::<SessionControlRequest, _>::new(
                SESSION_CONTROL_PROVIDER.clone(),
                PendingSessionControlProvider,
            ),
        ),
        integrations: MacIntegrationProviders::new(
            ProviderRegistration::new(COMMAND_LAUNCH_PROVIDER.clone(), MacCommandLaunchProvider),
            ProviderRegistration::new(RESOURCE_REVEAL_PROVIDER.clone(), MacResourceRevealProvider),
            ProviderRegistration::new(URL_OPEN_PROVIDER.clone(), MacUrlOpenProvider),
            ProviderRegistration::new(
                DESKTOP_APPEARANCE_PROVIDER.clone(),
                MacDesktopAppearanceProvider,
            ),
        )
        .with_desktop_notification(ProviderRegistration::<DesktopNotificationRequest, _>::new(
            DESKTOP_NOTIFICATION_PROVIDER.clone(),
            PendingDesktopNotificationProvider,
        ))
        .with_setup_script(ProviderRegistration::<SetupScriptRequest, _>::new(
            FIRST_RUN_SETUP_PROVIDER.clone(),
            PendingSetupScriptProvider,
        )),
        storage: MacStorageProviders::new(
            ProviderRegistration::new(
                FILESYSTEM_HEALTH_PROVIDER.clone(),
                MacFilesystemHealthProvider::new(),
            ),
            ProviderRegistration::new(
                SMART_OBSERVATION_PROVIDER.clone(),
                MacSmartSelfTestObservationProvider,
            ),
            ProviderRegistration::new(
                SMART_CONTROL_PROVIDER.clone(),
                MacSmartSelfTestControlProvider,
            ),
            ProviderRegistration::new(
                DIRECTORY_USAGE_PROVIDER.clone(),
                MacDirectoryUsageProvider::new(),
            ),
        ),
        sensors: MacSensorProviders::new(ProviderRegistration::new(
            SENSOR_CAPABILITY_PROVIDER.clone(),
            MacSensorProvider,
        )),
        power: MacPowerProviders::new(ProviderRegistration::new(
            POWER_SUPPLY_CAPABILITY_PROVIDER.clone(),
            MacPowerSupplyProvider,
        )),
    })
}
