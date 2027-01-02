//! Provider-neutral read models for per-process telemetry.
//!
//! Platform providers may obtain these facts from procfs, eBPF, ETW, Endpoint
//! Security, vendor APIs, or another source. The shared model deliberately does
//! not encode how a value was collected.

mod capabilities;
mod connection;
mod connection_audit;
mod containers;
mod deep_inspection;
mod energy;
mod environment;
mod gpu;
mod gpu_engines;
mod isolation;
mod malicious_connection;
mod memory_maps;
mod memory_probe;
mod mutex_contention;
mod namespaces;
mod open_files;
mod pipe_graph;
mod pipe_peers;
mod quota;
mod resources;
mod snapshot;
mod threads;
mod tracing_gate;
mod uds_peers;
mod vma_diff;

pub use capabilities::{
    CapabilityRiskLevel, LinuxCapability, PrivilegeAnomaly, PrivilegeAnomalyKind,
    ProcessCapabilities, privilege_anomalies,
};
pub use connection::{
    ApplicationProtocol, ApplicationProtocolCount, ConnectionAddressFamily, ConnectionEndpoint,
    ConnectionProviderKey, ConnectionState, ConnectionTransport, NetworkConnectionCounters,
    ProcessConnection, ProcessNetworkSnapshot, application_protocol_census,
    infer_application_protocol,
};
pub use connection_audit::{
    ConnectionAuditEvent, ConnectionAuditEventKind, MAX_CONNECTION_AUDIT_EVENTS,
    SocketConnectionAuditHistory, SocketConnectionAuditTracker,
};
pub use containers::{ContainerRollup, ContainerSummary};
pub use deep_inspection::{
    DEFAULT_DEEP_INSPECTION_MAX_HANDLES, DEFAULT_DEEP_INSPECTION_MAX_MEMORY_REGIONS,
    DEFAULT_DEEP_INSPECTION_MAX_MODULES, DEFAULT_DEEP_INSPECTION_MAX_THREADS,
    DEFAULT_DEEP_INSPECTION_MEMORY_MAP_BYTES, DEFAULT_DEEP_INSPECTION_TIMEOUT_MS,
    EnvironmentExposure, EnvironmentVariableValue, LoadedModule, MAX_DEEP_INSPECTION_HANDLES,
    MAX_DEEP_INSPECTION_MEMORY_MAP_BYTES, MAX_DEEP_INSPECTION_MEMORY_REGIONS,
    MAX_DEEP_INSPECTION_MODULES, MAX_DEEP_INSPECTION_THREADS, MAX_DEEP_INSPECTION_TIMEOUT_MS,
    ModuleSignatureState, ProcessDeepInspection, ProcessDeepInspectionSections,
    ProcessEnvironmentInspection, ProcessEnvironmentVariable, ProcessInspectionIssue,
    ProcessInspectionLimits, ProcessInspectionSection, ProcessInspectionSectionKind,
    ProcessWaitChain, ProcessWaitChainEntry, is_sensitive_environment_key,
    loaded_modules_from_memory_regions, project_environment_inspection, wait_chain_entries,
};
pub use energy::{
    ENERGY_IMPACT_CPU_WEIGHT, ENERGY_IMPACT_FULL_SCALE_WAKEUPS_PER_SECOND,
    ENERGY_IMPACT_GPU_WEIGHT, ENERGY_IMPACT_WAKEUP_WEIGHT, ProcessEnergyImpact,
    energy_impact_score, process_energy_impact,
};
pub use environment::{
    MAX_ENVIRONMENT_BYTES, MAX_ENVIRONMENT_ENTRIES, ProcessEnvironment, ProcessEnvironmentEntry,
};
pub use gpu::{ProcessGpuDevice, ProcessGpuSnapshot};
pub use gpu_engines::{
    GpuEngineClass, ProcessGpuEngineClass, ProcessGpuEngineKind, ProcessGpuEngineType,
    ProcessGpuEngineUsage, ProcessGpuEngines,
};
pub use isolation::{
    CompilerHardeningAudit, ElfDynamicSection, ElfFileRange, ElfHardeningLayout, ElfLoadRange,
    IsolationKind, ProcessIsolation, RelroProtection, parse_elf_dynamic_section,
    parse_elf_hardening_layout, parse_elf_has_stack_canary, resolve_compiler_hardening,
};
pub use malicious_connection::{
    MAX_MALICIOUS_CONNECTION_FINDINGS, MaliciousConnectionFinding, MaliciousConnectionKind,
    malicious_connection_audit,
};
pub use memory_maps::{
    AllocatorInference, AllocatorRuntime, CodeInjectionIndicator, CodeInjectionIndicatorKind,
    MemoryRegion, MemoryRollup, ProcessMemoryMaps, WritebackPressure, code_injection_indicators,
    infer_userspace_allocator, writeback_pressure,
};
pub use memory_probe::{
    MAX_MEMORY_PROBE_BYTES_PER_REGION, MAX_MEMORY_PROBE_REGIONS, MAX_MEMORY_PROBE_SIGNATURES,
    MAX_MEMORY_PROBE_STRINGS, MIN_MEMORY_PROBE_STRING_LEN, MemorySignatureKind,
    MemorySignatureMatch, MemoryStringMatch, MemoryStringProbe, detect_memory_signatures,
    extract_printable_strings,
};
pub use mutex_contention::{
    MAX_TRACKED_MUTEX_WORDS, MutexContentionEntry, MutexContentionProjection,
    MutexContentionTracker,
};
pub use namespaces::{
    LinuxNamespaceAudit, LinuxNamespaceKind, MountNamespaceRoot, MountRootEntry,
    NamespaceAuditEntry, NamespaceAuditStatus, parse_mountinfo_root, parse_namespace_inode,
};
pub use open_files::{
    DeviceNodeClass, EpollSubscription, KernelEventNotifier, KernelNotifierKind, OpenFileEntry,
    OpenFileItem, OpenFileKind, ProcessOpenFiles, classify_device_node_target,
    is_device_node_target,
};
pub use pipe_graph::{
    MAX_PIPE_GRAPH_EDGES, PipeCommunicationGraph, PipeGraphEdge, PipeGraphEndpoint,
    pipe_communication_graph,
};
pub use pipe_peers::{
    MAX_PIPE_PEER_LINKS, PipeDescriptor, PipeEndpointRole, PipePeerLink, pipe_descriptor_inode,
    pipe_endpoint_role_from_flags, resolve_pipe_peer_links,
};
pub use quota::{ContainerCpuQuota, ContainerQuota};
pub use resources::{
    LimitValue, ProcessResourceObservations, ProcessResourceSnapshot, ResourceGroupCpuLimit,
    ResourceGroupLimitRequest, ResourceGroupMembership, ResourceLastObservation, ResourceLimit,
    ResourceLimitKind, ResourceObservation,
};
pub use snapshot::{ProcessIdentity, ProcessInsightSnapshot, ProcessTelemetrySnapshot};
pub use threads::{
    ContextSwitchTriggerCensus, CpuAffinityList, FutexContentionGroup, FutexWaitParameters,
    ProcessThreadInfo, ProcessThreads, ProcessWakeupFrequency, ThreadChurn, ThreadCpuSlice,
    ThreadLocalStorageSizing, ThreadPoolRole, ThreadPoolSummary, ThreadState, ThreadWaitKind,
    classify_thread_pool_role, context_switch_trigger_census, futex_contention_groups,
    parse_elf_pt_tls, parse_futex_syscall, process_wakeup_frequency, thread_cpu_slices,
};
pub use tracing_gate::{
    TracingCapabilityGate, TracingCapabilityProbe, TracingLane, evaluate_tracing_capability_gate,
};
pub use uds_peers::{
    MAX_UDS_PEER_LINKS, UdsPeerLink, UdsSocketDescriptor, UdsSocketObservation,
    resolve_uds_peer_links, socket_descriptor_inode,
};
pub use vma_diff::{
    VmaPermissionMutation, VmaPermissions, VmaSnapshotDiff, VmaSnapshotState, VmaSnapshotTracker,
    diff_vma_snapshots,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_process_telemetry_wakeup_tests.rs"]
mod wakeup_tests;

#[cfg(test)]
#[path = "../../tests/headless/process_telemetry.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/headless/core_core_process_telemetry_elf_threads_tests.rs"]
mod elf_threads_tests;
