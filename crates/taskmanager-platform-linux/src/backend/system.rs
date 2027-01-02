//! Linux system telemetry providers bound to shared system observation and auxiliary executors.
//!
//! Owns `SystemProviders`, split into `SystemObservationProviders`
//! (host, cpu, memory, storage, network, gpu, containers) and `SystemAuxiliaryProviders` (hardware
//! inventory).

use taskmanager_application::{
    ContainerRollupRequest, CpuTelemetryRequest, CpuThrottleRequest, GpuEngineRowsRequest,
    GpuTelemetryRequest, HardwareInventoryRequest, HostTelemetryRequest, MemoryTelemetryRequest,
    MsrReadoutRequest, NetworkTelemetryRequest, NpuInventoryRequest, RaplPowerRequest,
    SmbiosMemoryRequest, SocketControlRequest, SocketInventoryRequest, StorageTelemetryRequest,
};
use taskmanager_platform_provider::{
    ContainerRollupProvider, CpuTelemetryProvider, CpuThrottleProvider, GpuEngineRowsProvider,
    GpuTelemetryProvider, HardwareInventoryProvider, HostTelemetryProvider,
    MemoryTelemetryProvider, MsrReadoutProvider, NetworkTelemetryProvider, NpuInventoryProvider,
    RaplPowerProvider, SmbiosMemoryProvider, SocketControlProvider, SocketInventoryProvider,
    StorageTelemetryProvider,
};
use taskmanager_platform_runtime::{
    ProviderRegistration, SystemAuxiliaryExecutors, SystemExecutors, SystemObservationExecutors,
    SystemProviderBindings, SystemProviderBindingsInput,
};

type HostRegistration = ProviderRegistration<HostTelemetryRequest, Box<dyn HostTelemetryProvider>>;
type CpuRegistration = ProviderRegistration<CpuTelemetryRequest, Box<dyn CpuTelemetryProvider>>;
type MemoryRegistration =
    ProviderRegistration<MemoryTelemetryRequest, Box<dyn MemoryTelemetryProvider>>;
type StorageRegistration =
    ProviderRegistration<StorageTelemetryRequest, Box<dyn StorageTelemetryProvider>>;
type NetworkRegistration =
    ProviderRegistration<NetworkTelemetryRequest, Box<dyn NetworkTelemetryProvider>>;
type GpuRegistration = ProviderRegistration<GpuTelemetryRequest, Box<dyn GpuTelemetryProvider>>;
type HardwareInventoryRegistration =
    ProviderRegistration<HardwareInventoryRequest, Box<dyn HardwareInventoryProvider>>;
type ContainerRegistration =
    ProviderRegistration<ContainerRollupRequest, Box<dyn ContainerRollupProvider>>;
type GpuEngineRowsRegistration =
    ProviderRegistration<GpuEngineRowsRequest, Box<dyn GpuEngineRowsProvider>>;
type NpuInventoryRegistration =
    ProviderRegistration<NpuInventoryRequest, Box<dyn NpuInventoryProvider>>;
type SmbiosMemoryRegistration =
    ProviderRegistration<SmbiosMemoryRequest, Box<dyn SmbiosMemoryProvider>>;
type RaplPowerRegistration = ProviderRegistration<RaplPowerRequest, Box<dyn RaplPowerProvider>>;
type MsrReadoutRegistration = ProviderRegistration<MsrReadoutRequest, Box<dyn MsrReadoutProvider>>;
type CpuThrottleRegistration =
    ProviderRegistration<CpuThrottleRequest, Box<dyn CpuThrottleProvider>>;
type SocketInventoryRegistration =
    ProviderRegistration<SocketInventoryRequest, Box<dyn SocketInventoryProvider>>;
type SocketControlRegistration =
    ProviderRegistration<SocketControlRequest, Box<dyn SocketControlProvider>>;

/// Seven independently scheduled Linux observation providers.
pub struct SystemObservationProviders {
    host: HostRegistration,
    cpu: CpuRegistration,
    memory: MemoryRegistration,
    storage: StorageRegistration,
    network: NetworkRegistration,
    gpu: GpuRegistration,
    containers: ContainerRegistration,
}

impl SystemObservationProviders {
    #[must_use]
    pub fn new<H, C, M, S, N, G, D>(
        host: ProviderRegistration<HostTelemetryRequest, H>,
        cpu: ProviderRegistration<CpuTelemetryRequest, C>,
        memory: ProviderRegistration<MemoryTelemetryRequest, M>,
        storage: ProviderRegistration<StorageTelemetryRequest, S>,
        network: ProviderRegistration<NetworkTelemetryRequest, N>,
        gpu: ProviderRegistration<GpuTelemetryRequest, G>,
        containers: ProviderRegistration<ContainerRollupRequest, D>,
    ) -> Self
    where
        H: HostTelemetryProvider,
        C: CpuTelemetryProvider,
        M: MemoryTelemetryProvider,
        S: StorageTelemetryProvider,
        N: NetworkTelemetryProvider,
        G: GpuTelemetryProvider,
        D: ContainerRollupProvider,
    {
        Self {
            host: host
                .map_provider(|provider| Box::new(provider) as Box<dyn HostTelemetryProvider>),
            cpu: cpu.map_provider(|provider| Box::new(provider) as Box<dyn CpuTelemetryProvider>),
            memory: memory
                .map_provider(|provider| Box::new(provider) as Box<dyn MemoryTelemetryProvider>),
            storage: storage
                .map_provider(|provider| Box::new(provider) as Box<dyn StorageTelemetryProvider>),
            network: network
                .map_provider(|provider| Box::new(provider) as Box<dyn NetworkTelemetryProvider>),
            gpu: gpu.map_provider(|provider| Box::new(provider) as Box<dyn GpuTelemetryProvider>),
            containers: containers
                .map_provider(|provider| Box::new(provider) as Box<dyn ContainerRollupProvider>),
        }
    }

    fn into_runtime(self) -> SystemObservationExecutors {
        let Self {
            host,
            cpu,
            memory,
            storage,
            network,
            gpu,
            containers,
        } = self;
        let mut host = host.into_provider();
        let mut cpu = cpu.into_provider();
        let mut memory = memory.into_provider();
        let mut storage = storage.into_provider();
        let mut network = network.into_provider();
        let mut gpu = gpu.into_provider();
        let mut containers = containers.into_provider();
        SystemObservationExecutors::new(
            move |observed_at_ms| host.refresh(observed_at_ms),
            move |observed_at_ms| cpu.refresh(observed_at_ms),
            move |observed_at_ms| memory.refresh(observed_at_ms),
            move |observed_at_ms| storage.refresh(observed_at_ms),
            move |observed_at_ms| network.refresh(observed_at_ms),
            move |observed_at_ms| gpu.refresh(observed_at_ms),
            move |now_ms| containers.refresh(now_ms),
        )
    }
}

/// Hardware operations outside domain observation ownership.
pub struct SystemAuxiliaryProviders {
    hardware_inventory: HardwareInventoryRegistration,
    gpu_engine_rows: GpuEngineRowsRegistration,
    npu_inventory: NpuInventoryRegistration,
    smbios_memory: SmbiosMemoryRegistration,
    rapl_power: RaplPowerRegistration,
    msr_readout: MsrReadoutRegistration,
    cpu_throttle: CpuThrottleRegistration,
    socket_inventory: SocketInventoryRegistration,
    socket_control: SocketControlRegistration,
}

/// Named composition input for [`SystemAuxiliaryProviders`].
///
/// Each field is one hardware capability outside domain observation ownership,
/// already erased to the platform-neutral provider trait object the group
/// stores. Naming each axis keeps the auxiliary vocabulary explicit at the
/// composition seam without a positional argument list.
pub struct SystemAuxiliaryProvidersParams {
    /// Hardware inventory provider.
    pub hardware_inventory: HardwareInventoryRegistration,
    /// Per-engine GPU utilization provider.
    pub gpu_engine_rows: GpuEngineRowsRegistration,
    /// NPU accelerator inventory provider.
    pub npu_inventory: NpuInventoryRegistration,
    /// SMBIOS memory inventory provider.
    pub smbios_memory: SmbiosMemoryRegistration,
    /// CPU package power provider.
    pub rapl_power: RaplPowerRegistration,
    /// CPU MSR readout provider.
    pub msr_readout: MsrReadoutRegistration,
    /// CPU thermal-throttle counter provider.
    pub cpu_throttle: CpuThrottleRegistration,
    /// Bounded system-wide socket-inventory provider.
    pub socket_inventory: SocketInventoryRegistration,
    /// Controlled TCP disconnect provider.
    pub socket_control: SocketControlRegistration,
}

impl SystemAuxiliaryProviders {
    #[must_use]
    pub fn new(params: SystemAuxiliaryProvidersParams) -> Self {
        Self {
            hardware_inventory: params.hardware_inventory,
            gpu_engine_rows: params.gpu_engine_rows,
            npu_inventory: params.npu_inventory,
            smbios_memory: params.smbios_memory,
            rapl_power: params.rapl_power,
            msr_readout: params.msr_readout,
            cpu_throttle: params.cpu_throttle,
            socket_inventory: params.socket_inventory,
            socket_control: params.socket_control,
        }
    }

    fn into_runtime(self) -> SystemAuxiliaryExecutors {
        let Self {
            hardware_inventory,
            gpu_engine_rows,
            npu_inventory,
            smbios_memory,
            rapl_power,
            msr_readout,
            cpu_throttle,
            socket_inventory,
            socket_control,
        } = self;
        let mut hardware_inventory = hardware_inventory.into_provider();
        let mut gpu_engine_rows = gpu_engine_rows.into_provider();
        let mut npu_inventory = npu_inventory.into_provider();
        let mut smbios_memory = smbios_memory.into_provider();
        let mut rapl_power = rapl_power.into_provider();
        let mut msr_readout = msr_readout.into_provider();
        let mut cpu_throttle = cpu_throttle.into_provider();
        let mut socket_inventory = socket_inventory.into_provider();
        let mut socket_control = socket_control.into_provider();
        SystemAuxiliaryExecutors::new(move || hardware_inventory.refresh())
            .with_gpu_engine_rows(move |request| {
                gpu_engine_rows.read_engine_rows(&request.device_id)
            })
            .with_npu_inventory(move |observed_at_ms| npu_inventory.read_inventory(observed_at_ms))
            .with_smbios_memory(move || smbios_memory.read_memory_smbios())
            .with_rapl_power(move || rapl_power.read_package_power())
            .with_msr_readout(move || msr_readout.read_msr_readouts())
            .with_cpu_throttle(move || cpu_throttle.read_cpu_throttle())
            .with_socket_inventory(move |bounds, observed_at_ms| {
                socket_inventory.scan(bounds, observed_at_ms)
            })
            .with_socket_control(move |command| socket_control.disconnect_tcp(command))
    }
}

/// Linux system provider composition grouped by scheduling responsibility.
pub struct SystemProviders {
    observations: SystemObservationProviders,
    auxiliary: SystemAuxiliaryProviders,
}

impl SystemProviders {
    #[must_use]
    pub const fn new(
        observations: SystemObservationProviders,
        auxiliary: SystemAuxiliaryProviders,
    ) -> Self {
        Self {
            observations,
            auxiliary,
        }
    }

    pub(crate) fn runtime_bindings(&self) -> SystemProviderBindings {
        SystemProviderBindings::new(SystemProviderBindingsInput {
            host: self.observations.host.binding(),
            cpu: self.observations.cpu.binding(),
            memory: self.observations.memory.binding(),
            storage: self.observations.storage.binding(),
            network: self.observations.network.binding(),
            gpu: self.observations.gpu.binding(),
            hardware_inventory: self.auxiliary.hardware_inventory.binding(),
            containers: self.observations.containers.binding(),
        })
        .with_gpu_engine_rows(&self.auxiliary.gpu_engine_rows)
        .with_npu_inventory(&self.auxiliary.npu_inventory)
        .with_smbios_memory(&self.auxiliary.smbios_memory)
        .with_rapl_power(&self.auxiliary.rapl_power)
        .with_msr_readout(&self.auxiliary.msr_readout)
        .with_cpu_throttle(&self.auxiliary.cpu_throttle)
        .with_socket_inventory(&self.auxiliary.socket_inventory)
        .with_socket_control(&self.auxiliary.socket_control)
    }

    pub(crate) fn into_runtime(self) -> SystemExecutors {
        SystemExecutors::new(
            self.observations.into_runtime(),
            self.auxiliary.into_runtime(),
        )
    }
}
