//! Root of the `core` module: aggregates and re-exports all platform-neutral
//! domain submodules (identity, metrics, sensors, process,
//! process-telemetry, alerts, storage, startup, services, and supporting
//! state).

pub mod accelerator_attribution;
pub mod alert_routing;
pub mod alerts;
pub mod appearance;
pub mod batch_operations;
pub mod config;
pub use config::Config;
pub mod container_inventory;
pub mod cpu_codename;
pub mod cpu_features;
pub mod custom_dashboard;
pub mod dangerous_actions;
pub mod device_state;
pub mod diagnostic_source;
pub mod diagnostic_workbench;
pub mod diagnostics;
pub mod directory_usage;
pub mod energy_facts;
pub mod export;
pub mod failure;
pub mod file_occupation;
pub mod hardware;
pub mod history;
pub mod history_retention;
pub mod identity;
pub mod kernel_log;
pub mod leak_heuristic;
pub mod local_web_dashboard;
pub mod macos_process_facts;
pub mod mcp_service;
pub mod metrics;
pub mod npu;
pub mod on_demand_diagnostics;
pub mod percent;
pub mod port_browser;
pub mod power;
pub mod process;
pub mod process_automation;
pub mod process_batch_history;
pub mod process_telemetry;
pub mod remote_host;
pub mod resident_monitor;
pub mod resilience;
pub mod resource_budget;
pub mod sensors;
pub mod services;
pub mod session;
pub mod setup;
pub mod smart;
pub mod snapshot_diff;
pub mod snapshot_schedule;
pub mod source;
pub mod startup;
pub mod startup_extensions;
pub mod storage;
pub mod storage_depletion;
pub mod storage_health;
pub mod storage_pool;
pub mod structured_export;
pub mod system_entry;
pub mod system_health;
pub mod target;
pub mod text;
pub mod time;
pub mod trace_export;
pub mod tray;
pub mod units;

pub use alerts::{
    ALERT_EVENT_FILE_SCHEMA, ALERT_EVENT_FILE_VERSION, Alert, AlertEngine, AlertEvent,
    AlertEventExportError, AlertEventId, AlertEventKind, AlertInstanceId, AlertMetric, AlertRule,
    AlertRuleId, AlertSeverity, AlertTargetIdentity, InsufficientReason, MAX_ALERT_EVENTS,
    RollingStatSnapshot, SUGGESTION_CONFIDENCE_HIGH_MIN_SAMPLES, SUGGESTION_MIN_SAMPLES,
    SUGGESTION_SIGMA_K, SuggestedThreshold, SuggestionBasis, SuggestionConfidence,
    export_alert_events_json,
};
pub use appearance::{DesktopAppearance, DesktopFamily, PreferredColorScheme};
pub use cpu_codename::{CpuVendor, classify_cpu_codename};
pub use cpu_features::CpuInstructionFeature;
pub use device_state::{
    DEFAULT_DEVICE_ABSENCE_RETENTION_MS, DeviceLifecycle, DeviceLifecycleDelta,
    DeviceLifecycleRegistry, DevicePresence, DeviceRefreshOutcome, DeviceState, DeviceStatus,
    StableDeviceSelection,
};
pub use diagnostic_source::DiagnosticSourceIdentity;
pub use diagnostic_workbench::{
    ALL_SCHEMA_IDS, DiagnosticEvidenceState, DiagnosticSchema, PROCESS_LINEAGE_SCHEMA,
    REDACTION_MANIFEST_SCHEMA, SERVICE_GRAPH_SCHEMA, SMART_TREND_SCHEMA, SNAPSHOT_DIFF_SCHEMA,
    STARTUP_CHAIN_SCHEMA, THERMAL_CORRELATION_SCHEMA, TRACE_SCHEMA,
};
pub use diagnostics::{
    DiagnosticBundleError, DiagnosticBundleErrorKind, DiagnosticBundlePlan, DiagnosticPreview,
    DiagnosticSource, RedactionSummary,
};
pub use directory_usage::{
    DirectoryScanBounds, DirectoryScanControl, DirectoryScanId, DirectoryScanSpec,
    DirectoryScanStatus, DirectoryScanTotals, DirectoryUsageEntry, DirectoryUsageSnapshot,
    MAX_DIRECTORY_SCAN_DEPTH, MAX_DIRECTORY_SCAN_ENTRIES, MAX_DIRECTORY_SCAN_REPORTED,
    report_entries,
};
pub use failure::FailureKind;
pub use hardware::{
    ComputeTopology, CoreBreakdown, CpuIdentity, CpuType, DisplayInfo, DisplayRuntimeInfo,
    FirmwareInfo, HardwareInfo, HostIdentity, KernelInfo, classify_hypervisor_vendor,
};
pub use history::{
    ApplicationHistoryIdentity, HistoricalSample, HistoricalSeries, HistoryBookmark,
    HistoryBookmarkConfig, HistoryBookmarkError, HistoryMetric, HistoryRecordSink,
    HistorySeriesKey, HistoryWindow, MAX_HISTORY_BOOKMARK_LABEL_CHARS, MAX_HISTORY_BOOKMARKS,
    PeakSummary, count_clock_jumps, history_bookmark_in_span, history_bookmark_offset_ms,
    normalize_history_bookmarks, remove_history_bookmark, sanitize_history_bookmark,
    set_history_bookmark, sorted_history_bookmarks,
};
pub use identity::{DeviceGeneration, DeviceId, ProviderId};
pub use kernel_log::{KernelLogEntry, KernelLogPriority};
pub use metrics::{
    CounterDelta, CpuFrequencySource, CpuIdleState, CpuInterruptSnapshot, CpuMetrics,
    CpuPackageMetrics, CpuPerformancePolicy, CpuScalarObservations, CpuSoftirqSnapshot,
    CpuTelemetryObservation, CpuTemperatureSource, CpuThrottleCounterSample, CpuThrottleFailure,
    CpuThrottlePackageCounters, CpuThrottleSnapshot, CumulativeCounter, DiskDiscardReadout,
    DiskMetrics, DiskPartition, DiskPartitionScalarObservations, DiskScalarObservations,
    DmiIdentityFacts, FILESYSTEM_LOCK_WAIT_WARNING_MS, FileLockReadout,
    FilesystemLockLatencyFinding, GpuEngine, GpuEngineKind, GpuEngineMetric, GpuEngineMetricPoint,
    GpuEngineRowsFailure, GpuEngineRowsSnapshot, GpuGraphicsApi, GpuMetricField,
    GpuMetricProvenance, GpuMetrics, GpuScalarObservations, GpuTelemetryObservation,
    GpuThrottleReason, HostRuntimeFacts, HostRuntimeObservation, IpcOrphanReason, IpcReclaimAction,
    IpcReclaimCandidate, IpcReclaimResource, MAX_FILESYSTEM_LOCK_FINDINGS,
    MAX_NUMA_THRASHING_FINDINGS, MAX_ORPHAN_IPC_CANDIDATES, MAX_TRACKED_LOGICAL_CPUS,
    MemoryCompositionObservations, MemoryCompressionObservations, MemoryMetrics,
    MemoryModuleObservations, MemoryOptionalObservations, MemoryScalarObservations,
    MemoryTelemetryObservation, MessageQueueInventory, MetricSample, MsrPackageReadout,
    MsrReadoutFailure, MsrReadoutSnapshot, MsrThermalStatusReadout, NUMA_REMOTE_ACCESS_WARNING_PCT,
    NetworkAdapterType, NetworkMetrics, NetworkScalarObservations, NetworkTelemetryObservation,
    NetworkWirelessObservations, NumaThrashingFinding, ObservationWireError, OptionalObservation,
    OptionalObservationState, OrphanIpcReclamation, PosixSemaphoreConsumers, PressureWindow,
    ProviderRuntimeState, RaplPackageRow, RaplPowerFailure, RaplPowerSnapshot, ResourcePressure,
    SMART_TOOL_PROBE_COMMAND, SOFTIRQ_CONCENTRATION_THRESHOLD_PCT, ScalarAvailability,
    ScalarObservation, ScalarObservationGroup, ScalarObservationSlot, SemaphoreInventory,
    SmartAvailability, SmartToolGuidance, SmartToolRemediation, SmbiosMemoryFailure,
    SmbiosMemorySnapshot, SmbiosModuleRow, SoftirqSaturation, SoftirqVector,
    StorageTelemetryObservation, SystemLoadAverage, SystemObservationState, SystemPressureSnapshot,
    SystemSnapshot, SystemTelemetryDomains, SysvSemaphoreSet, VirtualMemoryCommitObservations,
    aggregate_package_throttle_counters, cpu_usage_pct_observation,
    diagnose_filesystem_lock_latency, diagnose_numa_thrashing, diagnose_softirq_saturation,
    orphan_ipc_reclamation,
};
pub use npu::{
    NpuDevice, NpuEngineKind, NpuEngineUsage, NpuInventoryFailure, NpuInventorySnapshot,
    NpuMemoryReport, NpuPowerObservation, NpuPowerReport,
};
pub use port_browser::{
    ConnectionTupleIssue, DEFAULT_PORT_QUERY_LIMIT, DEFAULT_SOCKET_INVENTORY_MAX_PROCESSES,
    DEFAULT_SOCKET_INVENTORY_MAX_SOCKETS, DEFAULT_SOCKET_INVENTORY_TIMEOUT_MS, DisconnectAudit,
    DisconnectAuditField, DisconnectConfirmation, DisconnectPlatform, DisconnectPlatformSupport,
    DisconnectValidationError, HostListenerInventory, ListenerTopology,
    MAX_DISCONNECT_AUDIT_TEXT_CHARS, MAX_PORT_QUERY_LIMIT, MAX_SOCKET_INVENTORY_PROCESSES,
    MAX_SOCKET_INVENTORY_SOCKETS, MAX_SOCKET_INVENTORY_TIMEOUT_MS, PortAddressQuery,
    PortBrowserSnapshot, PortConflict, PortConflictKind, PortConnectionRow, PortQuery,
    PortQueryAvailability, PortQueryResult, ProcessSocketInventory, SocketInventoryScanBounds,
    SocketOwner, SocketRowOrigin, SocketScanFailure, SocketScanSource, SocketServiceAttribution,
    TcpConnectionTuple, TcpDisconnectCommand, TcpDisconnectRequest, TcpDisconnectTarget,
    tcp_disconnect_platform_support, tcp_state_is_disconnectable,
};
pub use power::{
    BatteryInfo, BatteryScalarObservations, CorrelatedDisplayBacklight,
    DISPLAY_BACKLIGHT_ESTIMATE_FULL_POWER_W, DisplayBacklightAudit, DisplayBacklightReading,
    MAX_DISPLAY_BACKLIGHTS, MAX_SLEEP_INHIBITORS, MAX_USB_RUNTIME_PM_DEVICES, PowerSupplyKind,
    PowerSupplyLifecycleTracker, PowerSupplySnapshot, SleepInhibitAudit, SleepInhibitor,
    SleepInhibitorMode, UsbRuntimePmAudit, UsbRuntimePmControl, UsbRuntimePmDevice,
    UsbRuntimePmStatus, correlate_display_backlights, display_backlight_audit, sleep_inhibit_audit,
    usb_runtime_pm_audit,
};
pub use process::{
    ApplicationIconAsset, ApplicationIconFormat, FD_PRESSURE_THRESHOLD, FlatTreeNode,
    FrozenProcessCollateral, FrozenProcessCollateralMember, FrozenProcessIdentity,
    MAX_APPLICATION_ICON_BYTES, MEMORY_GROWTH_MIN_SAMPLES, PriorityTier, ProcessAncestorNode,
    ProcessAnomaly, ProcessAnomalyKind, ProcessApplicationIdentity, ProcessBatchAction,
    ProcessBatchIntent, ProcessBatchResult, ProcessBatchTargetResult, ProcessCategory,
    ProcessGroupScope, ProcessHistorySample, ProcessHistorySnapshot, ProcessHistoryStore,
    ProcessItem, ProcessLiveKey, ProcessMemoryBreakdown, ProcessMetadataAvailability,
    ProcessMetadataFailure, ProcessMetadataObservation, ProcessMetadataObservations, ProcessNode,
    ProcessOwner, ProcessOwnerIdentity, ProcessScalarObservations, ProcessSchedulingPolicy,
    ProcessSignal, ProcessSortKey, ProcessStatusKind, ZOMBIE_STORM_THRESHOLD,
    application_group_name, build_process_tree, compare_process_items, detect_process_anomalies,
    execute_process_batch_with, flatten_tree_visible, format_ancestor_lineage,
    fuzzy_filter_processes, fuzzy_match, normalize_app_name, process_ancestor_lineage,
    process_category, sort_nodes, sort_processes,
};
pub use process_telemetry::{
    AllocatorInference, AllocatorRuntime, ApplicationProtocol, ApplicationProtocolCount,
    CapabilityRiskLevel, CodeInjectionIndicator, CodeInjectionIndicatorKind,
    CompilerHardeningAudit, ConnectionAddressFamily, ConnectionAuditEvent,
    ConnectionAuditEventKind, ConnectionEndpoint, ConnectionProviderKey, ConnectionState,
    ConnectionTransport, ContainerCpuQuota, ContainerQuota, ContainerRollup, ContainerSummary,
    ContextSwitchTriggerCensus, CpuAffinityList, DEFAULT_DEEP_INSPECTION_MAX_HANDLES,
    DEFAULT_DEEP_INSPECTION_MAX_MEMORY_REGIONS, DEFAULT_DEEP_INSPECTION_MAX_MODULES,
    DEFAULT_DEEP_INSPECTION_MAX_THREADS, DEFAULT_DEEP_INSPECTION_MEMORY_MAP_BYTES,
    DEFAULT_DEEP_INSPECTION_TIMEOUT_MS, DeviceNodeClass, ENERGY_IMPACT_CPU_WEIGHT,
    ENERGY_IMPACT_FULL_SCALE_WAKEUPS_PER_SECOND, ENERGY_IMPACT_GPU_WEIGHT,
    ENERGY_IMPACT_WAKEUP_WEIGHT, ElfDynamicSection, ElfFileRange, ElfHardeningLayout, ElfLoadRange,
    EnvironmentExposure, EnvironmentVariableValue, EpollSubscription, FutexContentionGroup,
    FutexWaitParameters, GpuEngineClass, IsolationKind, KernelEventNotifier, KernelNotifierKind,
    LimitValue, LinuxCapability, LinuxNamespaceAudit, LinuxNamespaceKind, LoadedModule,
    MAX_CONNECTION_AUDIT_EVENTS, MAX_DEEP_INSPECTION_HANDLES, MAX_DEEP_INSPECTION_MEMORY_MAP_BYTES,
    MAX_DEEP_INSPECTION_MEMORY_REGIONS, MAX_DEEP_INSPECTION_MODULES, MAX_DEEP_INSPECTION_THREADS,
    MAX_DEEP_INSPECTION_TIMEOUT_MS, MAX_ENVIRONMENT_BYTES, MAX_ENVIRONMENT_ENTRIES,
    MAX_MALICIOUS_CONNECTION_FINDINGS, MAX_MEMORY_PROBE_BYTES_PER_REGION, MAX_MEMORY_PROBE_REGIONS,
    MAX_MEMORY_PROBE_SIGNATURES, MAX_MEMORY_PROBE_STRINGS, MAX_PIPE_GRAPH_EDGES,
    MAX_PIPE_PEER_LINKS, MAX_TRACKED_MUTEX_WORDS, MAX_UDS_PEER_LINKS, MIN_MEMORY_PROBE_STRING_LEN,
    MaliciousConnectionFinding, MaliciousConnectionKind, MemoryRegion, MemoryRollup,
    MemorySignatureKind, MemorySignatureMatch, MemoryStringMatch, MemoryStringProbe,
    ModuleSignatureState, MountNamespaceRoot, MountRootEntry, MutexContentionEntry,
    MutexContentionProjection, MutexContentionTracker, NamespaceAuditEntry, NamespaceAuditStatus,
    NetworkConnectionCounters, OpenFileEntry, OpenFileItem, OpenFileKind, PipeCommunicationGraph,
    PipeDescriptor, PipeEndpointRole, PipeGraphEdge, PipeGraphEndpoint, PipePeerLink,
    PrivilegeAnomaly, PrivilegeAnomalyKind, ProcessCapabilities, ProcessConnection,
    ProcessDeepInspection, ProcessDeepInspectionSections, ProcessEnergyImpact, ProcessEnvironment,
    ProcessEnvironmentEntry, ProcessEnvironmentInspection, ProcessEnvironmentVariable,
    ProcessGpuDevice, ProcessGpuEngineClass, ProcessGpuEngineKind, ProcessGpuEngineType,
    ProcessGpuEngineUsage, ProcessGpuEngines, ProcessGpuSnapshot, ProcessIdentity,
    ProcessInsightSnapshot, ProcessInspectionIssue, ProcessInspectionLimits,
    ProcessInspectionSection, ProcessInspectionSectionKind, ProcessIsolation, ProcessMemoryMaps,
    ProcessNetworkSnapshot, ProcessOpenFiles, ProcessResourceObservations, ProcessResourceSnapshot,
    ProcessTelemetrySnapshot, ProcessThreadInfo, ProcessThreads, ProcessWaitChain,
    ProcessWaitChainEntry, ProcessWakeupFrequency, RelroProtection, ResourceGroupCpuLimit,
    ResourceGroupLimitRequest, ResourceGroupMembership, ResourceLastObservation, ResourceLimit,
    ResourceLimitKind, ResourceObservation, SocketConnectionAuditHistory,
    SocketConnectionAuditTracker, ThreadChurn, ThreadCpuSlice, ThreadLocalStorageSizing,
    ThreadPoolRole, ThreadPoolSummary, ThreadState, ThreadWaitKind, TracingCapabilityGate,
    TracingCapabilityProbe, TracingLane, UdsPeerLink, UdsSocketDescriptor, UdsSocketObservation,
    VmaPermissionMutation, VmaPermissions, VmaSnapshotDiff, VmaSnapshotState, VmaSnapshotTracker,
    WritebackPressure, application_protocol_census, classify_device_node_target,
    classify_thread_pool_role, code_injection_indicators, context_switch_trigger_census,
    detect_memory_signatures, diff_vma_snapshots, energy_impact_score,
    evaluate_tracing_capability_gate, extract_printable_strings, futex_contention_groups,
    infer_application_protocol, infer_userspace_allocator, is_device_node_target,
    is_sensitive_environment_key, loaded_modules_from_memory_regions, malicious_connection_audit,
    parse_elf_dynamic_section, parse_elf_hardening_layout, parse_elf_has_stack_canary,
    parse_elf_pt_tls, parse_futex_syscall, parse_mountinfo_root, parse_namespace_inode,
    pipe_communication_graph, pipe_descriptor_inode, pipe_endpoint_role_from_flags,
    privilege_anomalies, process_energy_impact, process_wakeup_frequency,
    project_environment_inspection, resolve_compiler_hardening, resolve_pipe_peer_links,
    resolve_uds_peer_links, socket_descriptor_inode, thread_cpu_slices, wait_chain_entries,
    writeback_pressure,
};
pub use sensors::{
    SensorCenterSnapshot, SensorDescriptor, SensorLifecycleTracker, SensorMagnitude,
    SensorMeasurementObservation, SensorModelError, SensorQuantity, SensorReading, SensorScale,
    SensorUnit, ThermalControlSnapshot, ThermalCoolingActivity, ThermalCoolingDeviceStatus,
    ThermalCoolingKind, ThermalPolicy, ThermalTripKind, ThermalTripPoint, ThermalTripPointSet,
    ThermalZoneMode, ThermalZoneStatus, refresh_sensor_center_state,
};
pub use services::{
    DirectedServiceEdge, ServiceAction, ServiceCycle, ServiceDeps, ServiceDiagnostics,
    ServiceEdgeCategory, ServiceFailureCause, ServiceItem, ServiceLogAvailability,
    ServiceLogEntries, ServiceLogEntry, ServiceLogErrorKind, ServiceLogFailure, ServiceLogFeed,
    ServiceLogLevel, ServiceLogLevelFilter, ServiceLogLines, ServiceLogProviderState,
    ServiceLogQuery, ServiceLogSnapshot, ServiceLogState, ServiceLogStreamEnd,
    ServiceLogStreamSnapshot, ServiceLogStreamState, ServiceLogTimeFilter, ServiceRelationEdge,
    ServiceRelationGraph, ServiceRelationKind, ServiceStatus, detect_directed_cycles,
    detect_ordering_cycles, detect_requirement_cycles, is_ordering_acyclic, is_requirement_acyclic,
    service_exit_status_label,
};
pub use session::{SessionControlAction, SessionIdentity, SessionIncarnation, SessionItem};
pub use setup::{SetupScriptAction, SetupScriptEvent, SetupScriptInfo};
pub use smart::self_test::{
    SmartSelfTestCapabilities, SmartSelfTestFailure, SmartSelfTestKind, SmartSelfTestPhase,
    SmartSelfTestReport, SmartSelfTestSupport,
};
pub use smart::{AtaSmartAttribute, DiskSmart, SmartProviderFailureKind};
pub use snapshot_diff::{
    MAX_SNAPSHOT_DIFF_DEVICE_ROWS, MAX_SNAPSHOT_DIFF_PROCESS_ROWS, MAX_SNAPSHOT_DIFF_SERVICE_ROWS,
    SNAPSHOT_DIFF_SCHEMA_ID, SNAPSHOT_DIFF_SCHEMA_VERSION, SnapshotDiffDocument, SnapshotEndpoint,
    SnapshotGroupDelta, SnapshotMetricGroup, SnapshotObservationState, SnapshotProcessDelta,
    SnapshotProcessDeltaKind, SnapshotResourceDelta, SnapshotResourceMetric, SnapshotServiceDelta,
    SnapshotServiceDeltaKind, SystemSnapshotDiff, diff_system_snapshots,
    snapshot_diff_summary_text,
};
pub use source::{SourceOutcome, SourceStatus};
pub use startup::{
    BootSegmentDelta, BootTimeline, BootTimelineSegment, StartupBootEvidenceSnapshot,
    StartupControlPolicy, StartupCriticalChainNode, StartupEntry, StartupEntryId,
    StartupEntryLocator, StartupEvidenceFailure, StartupFailedUnit, StartupImpact,
    StartupImpactEvidence, StartupImpactUnknownReason, StartupPhase, StartupPhaseKind,
    StartupScope, StartupSource, StartupTimelineSnapshot, segment_deltas,
};
pub use storage::{
    StorageConnection, StorageDeviceKind, StorageDeviceTarget, StorageIdentityStability,
    StorageInterconnect, StorageProtocol,
};
pub use storage_depletion::{
    MAX_TRACKED_DEPLETION_MOUNTS, StorageAxisDepletion, StorageConsumptionSample,
    StorageDepletionObservation, StorageDepletionProjection, StorageDepletionTracker,
    project_storage_axis, storage_depletion_observations,
};
pub use storage_health::{
    DEFAULT_INODE_USAGE_CRITICAL_PERCENT, DEFAULT_INODE_USAGE_WARNING_PERCENT,
    DEFAULT_NVME_SPARE_CRITICAL_PERCENT, DEFAULT_NVME_SPARE_WARNING_PERCENT,
    DEFAULT_NVME_WEAR_CRITICAL_PERCENT, DEFAULT_NVME_WEAR_WARNING_PERCENT,
    DEFAULT_STORAGE_ALERT_HYSTERESIS_PERCENT, FilesystemBackingKind, FilesystemHealth,
    FilesystemHealthSnapshot, FilesystemHealthStatus, inode_usage_percent, is_nvme_spare_critical,
    is_nvme_spare_warning, is_nvme_wear_critical, is_nvme_wear_warning,
};
pub use storage_pool::{
    MAX_STORAGE_POOL_MEMBERS, StoragePoolKind, StoragePoolMember, StoragePoolMemberStatus,
    StoragePoolTopology,
};
pub use system_health::{
    HealthDeduction, HealthDeductionKind, HealthScoreInput, SmartSelfTestIntent,
    SmartSelfTestObservation, SystemHealthScore, SystemHealthSnapshot, SystemSaturationGrade,
};
pub use target::{ServiceId, SessionId, StorageDeviceKey};
pub use time::{
    LocalDateTime, LocalTimeOffset, LocalTimeRules, LocalTimeRulesCacheKey, LocalTimeRulesChange,
    LocalTimeRulesError, LocalTimeRulesObservation, MAX_LOCAL_TIME_RULE_BYTES, unix_micros,
    unix_millis,
};
pub use trace_export::{
    CPU_TRACE_TID, ChromeTraceDocument, ChromeTraceEvent, DISK_TRACE_TID, GPU_TRACE_TID,
    MAX_TRACE_CORES, MAX_TRACE_DISKS, MAX_TRACE_EVENTS, MAX_TRACE_GPUS, MAX_TRACE_NETWORKS,
    MAX_TRACE_PROCESSES, MAX_TRACE_SAMPLES, MEMORY_TRACE_TID, NETWORK_TRACE_TID,
    PROCESS_TRACE_PID_OFFSET, SYSTEM_TRACE_PID, TRACE_EXPORT_SCHEMA_ID,
    TRACE_EXPORT_SCHEMA_VERSION, TraceSampleRef, build_chrome_trace,
};
pub use tray::{
    MAX_TRAY_ICON_DIMENSION, MAX_TRAY_LABEL_CHARS, MAX_TRAY_MENU_DEPTH, MAX_TRAY_MENU_NODES,
    MAX_TRAY_TITLE_CHARS, MAX_TRAY_TOOLTIP_CHARS, TRAY_ACTION_PAUSE, TRAY_ACTION_QUIT,
    TRAY_ACTION_SHOW, TrayActionId, TrayEvent, TrayIconData, TrayIconError, TrayIntent,
    TrayMenuItem, TrayMenuItemKind, TrayMenuSpec, TrayMenuSpecError, TraySpec, TraySpecError,
    resolve_tray_action,
};
pub use units::{
    QuantityFamily, UnitPreferences, format_byte_rate, format_memory, format_quantity,
    format_quantity_f64, format_quantity_pair, format_quantity_with,
};
