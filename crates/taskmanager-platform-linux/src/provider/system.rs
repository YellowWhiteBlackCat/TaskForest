//! Linux system-domain observation, control, and hardware providers.

use std::time::Instant;

use taskforest_contract::{CompositeSourceSnapshot, ProviderFailure};
use taskforest_core::{
    ContainerRollup, CpuTelemetryObservation, CpuThrottleSnapshot, GpuTelemetryObservation,
    HardwareInfo, HostRuntimeObservation, MemoryTelemetryObservation, NetworkTelemetryObservation,
    ProviderId, StorageTelemetryObservation,
};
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
use taskmanager_platform_runtime::ProviderRegistration;

use crate::backend::{
    SystemAuxiliaryProviders, SystemAuxiliaryProvidersParams, SystemObservationProviders,
    SystemProviders,
};
use crate::engine::collector::domains::{
    LinuxCpuTelemetryCollector, LinuxGpuTelemetryCollector, LinuxHostTelemetryCollector,
    LinuxMemoryTelemetryCollector, LinuxNetworkTelemetryCollector, LinuxStorageTelemetryCollector,
};
use crate::engine::storage_target::StorageTargetResolver;
use crate::provider::gpu_engine_rows::NativeGpuEngineRowsProvider;
use crate::provider::msr_readout::NativeMsrReadoutProvider;
use crate::provider::npu_inventory::NativeNpuInventoryProvider;
use crate::provider::rapl_power::NativeRaplPowerProvider;
use crate::provider::smbios_memory::NativeSmbiosMemoryProvider;
use crate::provider::socket_control::NativeSocketControlProvider;
use crate::provider::socket_inventory::NativeSocketInventoryProvider;

const HOST_TELEMETRY_PROVIDER: ProviderId = ProviderId::borrowed("linux.telemetry.host.procfs");
const CPU_TELEMETRY_PROVIDER: ProviderId =
    ProviderId::borrowed("linux.telemetry.cpu.sysinfo-sysfs");
const MEMORY_TELEMETRY_PROVIDER: ProviderId =
    ProviderId::borrowed("linux.telemetry.memory.sysinfo-procfs");
const STORAGE_TELEMETRY_PROVIDER: ProviderId =
    ProviderId::borrowed("linux.telemetry.storage.sysfs-smart");
const NETWORK_TELEMETRY_PROVIDER: ProviderId =
    ProviderId::borrowed("linux.telemetry.network.sysinfo-procfs");
const GPU_TELEMETRY_PROVIDER: ProviderId =
    ProviderId::borrowed("linux.telemetry.gpu.runtime-registry");
const HARDWARE_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("linux.hardware.inventory");
const CONTAINER_ROLLUP_PROVIDER: ProviderId = ProviderId::borrowed("linux.containers.cgroup-v2");
const GPU_ENGINE_ROWS_PROVIDER: ProviderId =
    ProviderId::borrowed("linux.telemetry.gpu-engines.pmu");
const NPU_INVENTORY_PROVIDER: ProviderId = ProviderId::borrowed("linux.accelerator.npu.sysfs");
const SMBIOS_MEMORY_PROVIDER: ProviderId =
    ProviderId::borrowed("linux.telemetry.memory.smbios-helper");
const RAPL_POWER_PROVIDER: ProviderId =
    ProviderId::borrowed("linux.telemetry.cpu.package-power.rapl-helper");
const MSR_READOUT_PROVIDER: ProviderId = ProviderId::borrowed("linux.telemetry.cpu.msr-helper");
const CPU_THROTTLE_PROVIDER: ProviderId =
    ProviderId::borrowed("linux.telemetry.cpu.throttle-sysfs");
const SOCKET_INVENTORY_PROVIDER: ProviderId =
    ProviderId::borrowed("linux.network.socket-inventory.procfs");
const SOCKET_CONTROL_PROVIDER: ProviderId =
    ProviderId::borrowed("linux.network.socket-control.sock-diag");

pub(super) struct NativeHostTelemetryProvider {
    pub(super) collector: LinuxHostTelemetryCollector,
}

impl HostTelemetryProvider for NativeHostTelemetryProvider {
    fn refresh(&mut self, observed_at_ms: u64) -> Result<HostRuntimeObservation, ProviderFailure> {
        Ok(self.collector.observe(observed_at_ms))
    }
}

pub(super) struct NativeCpuTelemetryProvider {
    pub(super) collector: LinuxCpuTelemetryCollector,
}

impl CpuTelemetryProvider for NativeCpuTelemetryProvider {
    fn refresh(&mut self, observed_at_ms: u64) -> Result<CpuTelemetryObservation, ProviderFailure> {
        Ok(self.collector.observe(Instant::now(), observed_at_ms))
    }
}

pub(super) struct NativeMemoryTelemetryProvider {
    pub(super) collector: LinuxMemoryTelemetryCollector,
}

impl MemoryTelemetryProvider for NativeMemoryTelemetryProvider {
    fn refresh(
        &mut self,
        observed_at_ms: u64,
    ) -> Result<MemoryTelemetryObservation, ProviderFailure> {
        Ok(self.collector.observe(Instant::now(), observed_at_ms))
    }
}

pub(super) struct NativeStorageTelemetryProvider {
    pub(super) collector: LinuxStorageTelemetryCollector,
}

impl StorageTelemetryProvider for NativeStorageTelemetryProvider {
    fn refresh(
        &mut self,
        observed_at_ms: u64,
    ) -> Result<StorageTelemetryObservation, ProviderFailure> {
        Ok(self.collector.observe(Instant::now(), observed_at_ms))
    }
}

pub(super) struct NativeNetworkTelemetryProvider {
    pub(super) collector: LinuxNetworkTelemetryCollector,
}

impl NetworkTelemetryProvider for NativeNetworkTelemetryProvider {
    fn refresh(
        &mut self,
        observed_at_ms: u64,
    ) -> Result<NetworkTelemetryObservation, ProviderFailure> {
        Ok(self.collector.observe(Instant::now(), observed_at_ms))
    }
}

pub(super) struct NativeGpuTelemetryProvider {
    pub(super) collector: LinuxGpuTelemetryCollector,
}

impl GpuTelemetryProvider for NativeGpuTelemetryProvider {
    fn refresh(&mut self, observed_at_ms: u64) -> Result<GpuTelemetryObservation, ProviderFailure> {
        Ok(self.collector.observe(Instant::now(), observed_at_ms))
    }
}

#[derive(Default)]
pub(super) struct NativeHardwareInventoryProvider {
    collector: crate::engine::hardware::HardwareInventoryCollector,
}

impl HardwareInventoryProvider for NativeHardwareInventoryProvider {
    fn refresh(&mut self) -> Result<CompositeSourceSnapshot<HardwareInfo>, ProviderFailure> {
        Ok(self.collector.refresh())
    }
}

/// The `telemetry.cpu.throttle` lane provider. One call reads the cumulative
/// `thermal_throttle/{core,package}_throttle_count` counters through
/// [`crate::engine::collector::collect_package_counters_at`] — the same read
/// and aggregation that fills the periodic CPU projection's per-package
/// counters. No counter is invented: a package that exposes none keeps `None`
/// on its row.
pub(super) struct NativeCpuThrottleProvider;

impl CpuThrottleProvider for NativeCpuThrottleProvider {
    fn read_cpu_throttle(&mut self) -> Result<CpuThrottleSnapshot, ProviderFailure> {
        Ok(crate::engine::collector::collect_package_counters_at(
            std::path::Path::new("/sys/devices/system/cpu"),
        ))
    }
}

pub(super) struct NativeContainerRollupProvider {
    pub(super) collector: crate::engine::process::telemetry::containers::ContainerRollupCollector,
}

impl ContainerRollupProvider for NativeContainerRollupProvider {
    fn refresh(&mut self, now_ms: u64) -> Result<ContainerRollup, ProviderFailure> {
        Ok(self.collector.collect(now_ms))
    }
}

pub(super) fn native_system_providers() -> (SystemProviders, StorageTargetResolver) {
    let storage_collector = LinuxStorageTelemetryCollector::new();
    let storage_target_resolver = storage_collector.target_resolver();
    let observations = SystemObservationProviders::new(
        ProviderRegistration::<HostTelemetryRequest, _>::new(
            HOST_TELEMETRY_PROVIDER.clone(),
            NativeHostTelemetryProvider {
                collector: LinuxHostTelemetryCollector::new(),
            },
        ),
        ProviderRegistration::<CpuTelemetryRequest, _>::new(
            CPU_TELEMETRY_PROVIDER.clone(),
            NativeCpuTelemetryProvider {
                collector: LinuxCpuTelemetryCollector::new(),
            },
        ),
        ProviderRegistration::<MemoryTelemetryRequest, _>::new(
            MEMORY_TELEMETRY_PROVIDER.clone(),
            NativeMemoryTelemetryProvider {
                collector: LinuxMemoryTelemetryCollector::new(),
            },
        ),
        ProviderRegistration::<StorageTelemetryRequest, _>::new(
            STORAGE_TELEMETRY_PROVIDER.clone(),
            NativeStorageTelemetryProvider {
                collector: storage_collector,
            },
        ),
        ProviderRegistration::<NetworkTelemetryRequest, _>::new(
            NETWORK_TELEMETRY_PROVIDER.clone(),
            NativeNetworkTelemetryProvider {
                collector: LinuxNetworkTelemetryCollector::new(),
            },
        ),
        ProviderRegistration::<GpuTelemetryRequest, _>::new(
            GPU_TELEMETRY_PROVIDER.clone(),
            NativeGpuTelemetryProvider {
                collector: LinuxGpuTelemetryCollector::new(),
            },
        ),
        ProviderRegistration::<ContainerRollupRequest, _>::new(
            CONTAINER_ROLLUP_PROVIDER.clone(),
            NativeContainerRollupProvider {
                collector:
                    crate::engine::process::telemetry::containers::ContainerRollupCollector::default(
                    ),
            },
        ),
    );
    let auxiliary = SystemAuxiliaryProviders::new(SystemAuxiliaryProvidersParams {
        hardware_inventory: ProviderRegistration::<HardwareInventoryRequest, _>::new(
            HARDWARE_INVENTORY_PROVIDER.clone(),
            Box::new(NativeHardwareInventoryProvider::default())
                as Box<dyn HardwareInventoryProvider>,
        ),
        gpu_engine_rows: {
            let provider = NativeGpuEngineRowsProvider::new();
            let initial_status = provider.initial_status();
            ProviderRegistration::<GpuEngineRowsRequest, _>::new(
                GPU_ENGINE_ROWS_PROVIDER.clone(),
                Box::new(provider) as Box<dyn GpuEngineRowsProvider>,
            )
            .with_initial_status(initial_status)
        },
        npu_inventory: ProviderRegistration::<NpuInventoryRequest, _>::new(
            NPU_INVENTORY_PROVIDER.clone(),
            Box::new(NativeNpuInventoryProvider::new()) as Box<dyn NpuInventoryProvider>,
        ),
        smbios_memory: {
            let provider = NativeSmbiosMemoryProvider::new();
            let initial_status = provider.initial_status();
            ProviderRegistration::<SmbiosMemoryRequest, _>::new(
                SMBIOS_MEMORY_PROVIDER.clone(),
                Box::new(provider) as Box<dyn SmbiosMemoryProvider>,
            )
            .with_initial_status(initial_status)
        },
        rapl_power: {
            let provider = NativeRaplPowerProvider::new();
            let initial_status = provider.initial_status();
            ProviderRegistration::<RaplPowerRequest, _>::new(
                RAPL_POWER_PROVIDER.clone(),
                Box::new(provider) as Box<dyn RaplPowerProvider>,
            )
            .with_initial_status(initial_status)
        },
        msr_readout: {
            let provider = NativeMsrReadoutProvider::new();
            let initial_status = provider.initial_status();
            ProviderRegistration::<MsrReadoutRequest, _>::new(
                MSR_READOUT_PROVIDER.clone(),
                Box::new(provider) as Box<dyn MsrReadoutProvider>,
            )
            .with_initial_status(initial_status)
        },
        cpu_throttle: ProviderRegistration::<CpuThrottleRequest, _>::new(
            CPU_THROTTLE_PROVIDER.clone(),
            Box::new(NativeCpuThrottleProvider) as Box<dyn CpuThrottleProvider>,
        ),
        socket_inventory: ProviderRegistration::<SocketInventoryRequest, _>::new(
            SOCKET_INVENTORY_PROVIDER.clone(),
            Box::new(NativeSocketInventoryProvider) as Box<dyn SocketInventoryProvider>,
        ),
        socket_control: ProviderRegistration::<SocketControlRequest, _>::new(
            SOCKET_CONTROL_PROVIDER.clone(),
            Box::new(NativeSocketControlProvider) as Box<dyn SocketControlProvider>,
        ),
    });
    (
        SystemProviders::new(observations, auxiliary),
        storage_target_resolver,
    )
}
