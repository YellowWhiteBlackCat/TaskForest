//! Platform-neutral snapshot models grouped by telemetry capability domain.

mod availability;
mod counter;
mod cpu;
mod cpu_throttle;
mod disk;
mod filesystem_lock_latency;
mod gpu;
mod gpu_engine_rows;
mod load;
mod memory;
mod msr_readout;
mod network;
mod numa_thrashing;
mod orphan_ipc;
mod psi;
mod rapl_power;
mod sample;
mod smbios_memory;
mod system;

pub use availability::{
    ObservationWireError, OptionalObservation, OptionalObservationState, ScalarAvailability,
    ScalarObservation, ScalarObservationGroup, ScalarObservationSlot,
};
pub use counter::{CounterDelta, CumulativeCounter};
pub use cpu::{
    CpuFrequencySource, CpuIdleState, CpuInterruptSnapshot, CpuMetrics, CpuPackageMetrics,
    CpuPerformancePolicy, CpuScalarObservations, CpuSoftirqSnapshot, CpuTemperatureSource,
    MAX_TRACKED_LOGICAL_CPUS, SOFTIRQ_CONCENTRATION_THRESHOLD_PCT, SoftirqSaturation,
    SoftirqVector, cpu_usage_pct_observation, diagnose_softirq_saturation,
};
pub use cpu_throttle::{
    CpuThrottleCounterSample, CpuThrottleFailure, CpuThrottlePackageCounters, CpuThrottleSnapshot,
    aggregate_package_throttle_counters,
};
pub use disk::{
    DiskDiscardReadout, DiskMetrics, DiskPartition, DiskPartitionScalarObservations,
    DiskScalarObservations, SMART_TOOL_PROBE_COMMAND, STORAGE_IO_FULL_PRESSURE_PCT,
    STORAGE_IO_QUEUE_BACKLOG_DEPTH, STORAGE_IO_RESPONSE_LATENCY_MS, STORAGE_IO_SATURATION_PCT,
    STORAGE_IO_SERVICE_LATENCY_MS, SmartAvailability, SmartToolGuidance, SmartToolRemediation,
    StorageIoStallFinding, StorageIoStallKind, diagnose_storage_io_stalls,
};
pub use filesystem_lock_latency::{
    FILESYSTEM_LOCK_WAIT_WARNING_MS, FilesystemLockLatencyFinding, MAX_FILESYSTEM_LOCK_FINDINGS,
    diagnose_filesystem_lock_latency,
};
pub use gpu::{
    GpuClientProcess, GpuEngine, GpuEngineKind, GpuEngineMetric, GpuEngineMetricPoint,
    GpuGraphicsApi, GpuLinkReadout, GpuMetricField, GpuMetricProvenance, GpuMetrics,
    GpuResetReadout, GpuScalarObservations, GpuThrottleReason,
};
pub use gpu_engine_rows::{GpuEngineRowsFailure, GpuEngineRowsSnapshot};
pub use load::SystemLoadAverage;
pub use memory::{
    FdPoolReadout, FileLockReadout, MAX_SHARED_MEMORY_CROSS_AUDIT_SEGMENTS,
    MemoryCompositionObservations, MemoryCompressionObservations, MemoryMetrics,
    MemoryModuleObservations, MemoryOptionalObservations, MemoryScalarObservations,
    MessageQueueInventory, PosixSemaphoreConsumers, PosixShmSegment, SemaphoreInventory,
    SharedMemoryCrossAudit, SharedMemoryCrossReference, SharedMemoryExposure,
    SharedMemoryMappingKind, SharedMemoryMappingReference, SharedMemorySegmentId, SysvMessageQueue,
    SysvSemaphoreSet, SysvShmSegment, VirtualMemoryCommitObservations,
    classify_shared_memory_mapping, shared_memory_cross_audit, shared_memory_security_audit,
};
pub use msr_readout::{
    MsrPackageReadout, MsrReadoutFailure, MsrReadoutSnapshot, MsrThermalStatusReadout,
};
pub use network::{
    ListeningSocket, NetworkAdapterType, NetworkMetrics, NetworkScalarObservations,
    NetworkWirelessObservations, OrphanListeningSocket, OrphanSocketLeakAudit,
    orphan_socket_leak_audit,
};
pub use numa_thrashing::{
    MAX_NUMA_THRASHING_FINDINGS, NUMA_REMOTE_ACCESS_WARNING_PCT, NumaThrashingFinding,
    diagnose_numa_thrashing,
};
pub use orphan_ipc::{
    IpcOrphanReason, IpcReclaimAction, IpcReclaimCandidate, IpcReclaimResource,
    MAX_ORPHAN_IPC_CANDIDATES, OrphanIpcReclamation, orphan_ipc_reclamation,
};
pub use psi::{PressureWindow, ResourcePressure, SystemPressureSnapshot};
pub use rapl_power::{RaplPackageRow, RaplPowerFailure, RaplPowerSnapshot};
pub use sample::MetricSample;
pub use smbios_memory::{
    DmiIdentityFacts, SmbiosMemoryFailure, SmbiosMemorySnapshot, SmbiosModuleRow,
};
pub use system::{
    CpuTelemetryObservation, GpuTelemetryObservation, HostRuntimeFacts, HostRuntimeObservation,
    MemoryTelemetryObservation, NetworkTelemetryObservation, ProviderRuntimeState,
    StorageTelemetryObservation, SystemObservationState, SystemSnapshot, SystemTelemetryDomains,
};

// Keep the established `core::metrics::*` storage paths wire/source compatible
// while physical ownership lives in the dedicated storage capability module.
pub use crate::core::storage::{
    StorageConnection, StorageDeviceKind, StorageIdentityStability, StorageInterconnect,
    StorageProtocol,
};

#[cfg(test)]
#[path = "../../tests/headless/metrics.rs"]
mod tests;
