//! Feature-coverage declaration gate for the NSH shape (ADR-065): totality,
//! the explicit decision set, and the honest absence/divergence lists.
//!
//! The test proves declaration behavior - every registered feature carries a
//! decision and the absence set is pinned so a coverage claim cannot change
//! silently - never source text.

use super::*;
use taskforest_contract::PlatformAxis;
use taskmanager_app_host::native_capability_surface;
use taskmanager_ui_contract::{
    CapabilitySupport, FeaturePlatformLedger, FeaturePlatformStatus, PLATFORM_GATE_BASELINE,
    PLATFORM_GATE_POLICY, PlatformGateRule, feature_coverage_drift, feature_coverage_findings,
    feature_coverage_report, feature_platform_gate_findings,
};

/// Contract gate: every feature has exactly one explicit decision and every
/// deliberate absence carries its driver. An empty findings list is the only
/// passing state.
#[test]
fn declaration_is_total_and_every_absence_is_registered() {
    let declaration = feature_coverage_declaration();
    assert_eq!(declaration.frontend, FrontendShape::Nsh);
    assert_eq!(declaration.entries.len(), FeatureId::ALL.len());
    let report = feature_coverage_report(&declaration);
    assert_eq!(report.len(), FeatureId::ALL.len());
    assert!(
        feature_coverage_drift(&report).is_empty(),
        "a silent feature omission is drift: {report:?}"
    );
    let findings = feature_coverage_findings(&declaration);
    assert!(findings.is_empty(), "{findings:?}");
}

/// The unsupported set is exactly the features this shape does not render; a
/// new absence cannot appear silently and an unsupported cell always carries
/// a non-empty reason.
#[test]
fn the_unsupported_feature_set_is_pinned() {
    let declaration = feature_coverage_declaration();
    let unsupported: Vec<&str> = declaration
        .entries
        .iter()
        .filter_map(|entry| match entry.support {
            CapabilitySupport::Unsupported { reason } if !reason.is_empty() => {
                Some(entry.feature.id())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        unsupported,
        [
            "process.two-phase-termination",
            "process.trim-working-set",
            "process.core-dump",
            "process.auto-restart-rule",
            "memory.macos-classification",
            "memory.code-integrity-audit",
            "handles.emergency-close-action",
            "handles.windows-token-audit",
            "threads.callstack-sampling",
            "threads.stack-layout-guard",
            "threads.suspend-resume",
            "network.dns-reverse-lookup",
            "network.geoip-asn-lookup",
            "network.traffic-shaping",
            "hardware.numa-memory-policy",
            "hardware.heterogeneous-interconnect",
            "accelerator.npu-inference",
            "power.profiles-integration",
            "power.session-energy-cost",
            "security.landlock-rules",
            "security.binary-signatures",
            "security.windows-integrity-levels",
            "security.macos-tcc-permissions",
            "pressure.unresponsive-apps",
            "ipc.dbus-service-topology",
            "ipc.dbus-introspection",
            "ipc.dbus-traffic-monitoring",
            "ipc.windows-named-pipes",
            "ipc.pipe-deadlock",
            "ipc.dbus-activation-latency",
            "ipc.top-ipc-producers",
            "tracing.pmu-counters",
            "tracing.syscall-distribution",
            "tracing.slow-syscall-trap",
            "tracing.file-activity-trace",
            "tracing.socket-lifecycle-stream",
            "tracing.cpu-flame-graph",
            "tracing.allocation-profiling",
            "tracing.page-fault-backtrace",
            "tracing.flight-recording-hook",
            "history.time-travel-scrubber",
            "history.ghost-processes-capture",
            "history.blackbox-preservation",
            "history.offline-session-recording",
            "history.benchmark-ab-diff",
            "history.enterprise-privacy-redaction",
            "process.automation-policy",
            "system.entry-integration",
            "surface.resident-monitor",
            "surface.custom-dashboard",
            "integration.local-mcp",
            "integration.local-web-dashboard",
        ]
    );
}

/// The six census features are anchored on this shape's real delivered
/// surfaces, so each one must declare a delivery the committed anchor can
/// land on.
#[test]
fn the_census_features_declare_reference() {
    let declaration = feature_coverage_declaration();
    for feature in [
        FeatureId::HandleEnumeration,
        FeatureId::ThreadTopologyEnumeration,
        FeatureId::ServiceLifecycleControl,
        FeatureId::SystemdDependencyDag,
        FeatureId::ProcessAncestorLineage,
        FeatureId::HandleFdLimitSaturation,
    ] {
        let entry = declaration
            .entries
            .iter()
            .find(|entry| entry.feature == feature)
            .expect("census feature is declared");
        assert_eq!(
            entry.support,
            CapabilitySupport::Reference,
            "{}: the anchored census feature must declare Reference",
            feature.id()
        );
    }
}

#[test]
fn service_drop_ins_are_backed_by_the_service_details_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ServiceUnitFileDropIns)
        .expect("service drop-in feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn user_service_aggregation_is_backed_by_the_services_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::UserServiceAggregation)
        .expect("user service aggregation feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn masquerading_warning_is_backed_by_the_process_properties_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ProcessMasqueradingDetection)
        .expect("command identity warning is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn scheduler_policy_is_backed_by_the_properties_overview_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ProcessSchedulerPolicy)
        .expect("scheduler policy feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn freeze_thaw_control_is_backed_by_the_process_action_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ProcessFreezeThawControl)
        .expect("freeze/thaw feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn windows_commit_kernel_pools_are_backed_by_the_memory_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::WindowsCommitKernelPools)
        .expect("Windows commit/kernel-pool feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn io_priority_is_backed_by_the_process_action_and_properties_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ProcessIoPriority)
        .expect("I/O priority feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

/// The process-properties census replicated in Stage 1 (all-engine facet
/// rows plus the Overview page-fault/THP/OOM fields) backs these sixteen
/// features with dedicated NSH surfaces, so each declares Reference.
#[test]
fn the_properties_census_features_declare_reference() {
    let declaration = feature_coverage_declaration();
    for feature in [
        FeatureId::MemoryPageFaults,
        FeatureId::MemoryTransparentHugePages,
        FeatureId::HandleTypeClassification,
        FeatureId::DeletedFileHandleWatch,
        FeatureId::ThreadRunqueueLatency,
        FeatureId::ThreadUninterruptibleSleepDiagnosis,
        FeatureId::ThreadWaitChannelClassification,
        FeatureId::SocketInventory,
        FeatureId::SocketStateTracking,
        FeatureId::SocketRttMetrics,
        FeatureId::ProcessOomScore,
        FeatureId::LinuxNamespaceAudit,
        FeatureId::PosixCapabilitiesAudit,
        FeatureId::SeccompFilterAudit,
        FeatureId::SecurityNoNewPrivs,
        FeatureId::SandboxEnvironmentDetection,
    ] {
        let entry = declaration
            .entries
            .iter()
            .find(|entry| entry.feature == feature)
            .expect("census feature is declared");
        assert_eq!(
            entry.support,
            CapabilitySupport::Reference,
            "{}: the properties-census feature must declare Reference",
            feature.id()
        );
    }
}

/// The device-node classification is backed by the open-files facet, which
/// renders the typed GPU / acceleration / virtualization classes.
#[test]
fn device_node_handles_are_backed_by_the_open_files_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::DeviceNodeHandleInspection)
        .expect("device-node handle feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn thread_pool_worker_heuristics_are_backed_by_the_threads_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ThreadPoolWorkerHeuristics)
        .expect("pool worker feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn memory_smaps_rollup_tiering_is_backed_by_the_memory_maps_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::MemorySmapsRollupTiering)
        .expect("smaps rollup tiering feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn kernel_event_notifiers_are_backed_by_the_open_files_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::KernelEventNotifiers)
        .expect("kernel event notifier feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn epoll_subscription_hotspots_are_backed_by_the_open_files_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::EpollSubscriptionHotspots)
        .expect("epoll subscription hotspots feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn mount_namespace_root_lookup_is_backed_by_the_isolation_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::MountNamespaceRootLookup)
        .expect("mount namespace root lookup feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn thread_scheduling_nice_affinity_is_backed_by_the_threads_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ThreadSchedulingNiceAffinity)
        .expect("thread scheduling nice affinity feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn memory_dirty_page_pressure_is_backed_by_the_memory_maps_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::MemoryDirtyPagePressure)
        .expect("memory dirty page pressure feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn context_switch_trigger_analysis_is_backed_by_the_threads_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ContextSwitchTriggerAnalysis)
        .expect("context switch trigger analysis feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn thread_futex_contention_is_backed_by_the_threads_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ThreadFutexContention)
        .expect("thread futex contention feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn thread_cpu_slice_heatmap_is_backed_by_the_threads_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ThreadCpuSliceHeatmap)
        .expect("thread cpu slice heatmap feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn thread_local_storage_audit_is_backed_by_the_threads_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ThreadLocalStorageAudit)
        .expect("thread local storage audit feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn thread_churn_warning_is_backed_by_the_threads_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ThreadChurnWarning)
        .expect("thread churn warning feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn compiler_hardening_audit_is_backed_by_the_isolation_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::CompilerHardeningAudit)
        .expect("compiler hardening audit feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn code_injection_detection_is_backed_by_the_memory_maps_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::CodeInjectionDetection)
        .expect("code injection detection feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn application_protocol_inference_is_backed_by_the_network_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ApplicationProtocolInference)
        .expect("application protocol inference feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn privilege_anomaly_detection_is_backed_by_the_isolation_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::PrivilegeAnomalyDetection)
        .expect("privilege anomaly detection feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn shared_memory_security_audit_is_backed_by_the_memory_detail() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::SharedMemorySecurityAudit)
        .expect("shared memory security audit feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn shared_memory_segment_cross_audit_is_backed_by_the_memory_detail() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::SharedMemorySegmentCrossAudit)
        .expect("shared memory segment cross audit feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn sleep_inhibit_locks_are_backed_by_the_cpu_detail_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::SleepInhibitLocks)
        .expect("sleep inhibit locks feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn usb_runtime_pm_is_backed_by_the_cpu_detail_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::UsbDeviceRuntimePm)
        .expect("USB runtime PM feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn display_backlight_power_is_backed_by_the_cpu_detail_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::DisplayBacklightPower)
        .expect("display backlight power feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn process_wakeup_frequency_is_backed_by_the_threads_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ProcessWakeupFrequency)
        .expect("process wakeup frequency feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn energy_impact_score_is_backed_by_the_threads_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::EnergyImpactScore)
        .expect("energy impact score feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn storage_space_depletion_countdown_is_backed_by_the_health_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::StorageSpaceDepletionCountdown)
        .expect("storage space depletion countdown feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn vma_snapshot_diff_is_backed_by_the_memory_maps_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::VmaSnapshotDiff)
        .expect("vma snapshot diff feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn mutex_contention_profiler_is_backed_by_the_threads_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::MutexContentionProfiler)
        .expect("mutex contention profiler feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn socket_connection_audit_feed_is_backed_by_the_network_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::SocketConnectionAuditFeed)
        .expect("socket connection audit feed feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn filesystem_lock_latency_is_backed_by_the_disk_detail_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::FilesystemLockLatency)
        .expect("filesystem lock latency feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn raid_pool_topology_is_backed_by_the_system_health_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::RaidPoolTopology)
        .expect("RAID pool topology feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn memory_readonly_string_probing_is_backed_by_the_memory_maps_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::MemoryReadOnlyStringProbing)
        .expect("read-only memory string probing feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn uds_peer_association_is_backed_by_the_open_files_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::UdsPeerAssociation)
        .expect("UDS peer association feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn pipe_graph_visualization_is_backed_by_the_open_files_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::PipeGraphVisualization)
        .expect("pipe graph visualization feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn numa_thrashing_alert_is_backed_by_the_cpu_detail_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::NumaThrashingAlert)
        .expect("NUMA thrashing alert feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn orphan_ipc_reclamation_is_backed_by_the_memory_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::OrphanIpcReclamation)
        .expect("orphan IPC reclamation feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn dynamic_tracing_capability_gate_is_backed_by_the_isolation_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::DynamicTracingCapabilityGate)
        .expect("dynamic tracing capability gate feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn malicious_connection_detection_is_backed_by_the_network_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::MaliciousConnectionDetection)
        .expect("malicious connection detection feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn pipe_peer_pid_lookup_is_backed_by_the_open_files_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::PipePeerPidLookup)
        .expect("pipe peer pid lookup feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn userspace_allocator_inference_is_backed_by_the_memory_maps_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::UserspaceAllocatorInference)
        .expect("userspace allocator inference feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn orphan_socket_leak_detection_is_backed_by_the_network_facet() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::OrphanSocketLeakDetection)
        .expect("orphan socket leak detection feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn storage_io_stall_diagnosis_is_backed_by_the_disk_detail() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::StorageIoStallDiagnosis)
        .expect("storage io stall diagnosis feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn softirq_saturation_analysis_is_backed_by_the_cpu_detail() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::SoftirqSaturationAnalysis)
        .expect("softirq saturation analysis feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn process_cgroup_resource_limiting_is_backed_by_the_resource_limits_editor() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ProcessCgroupResourceLimiting)
        .expect("process cgroup resource limiting feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

/// P5 M3.4 hard gate against the REAL layer-B declaration of the selected
/// native adapter, with the committed feature-level evidence anchors attached.
///
/// The NSH anchor batch commits the delivered desktop features on this
/// shape's real surfaces in `scripts/parity/feature_evidence.tsv`:
/// every anchored `(feature, frontend)` cell folds to `Ready` on the platform
/// axis whose static source surface is complete and carries the hand-declared
/// nextest anchor. G2 is not relaxed: a source-complete delivery cell without
/// a committed anchor is still refused, so the only open rule stays the
/// evidence closure over the un-anchored remainder. The committed anchored
/// census for this shape is pinned below; `Ready` itself stays host-derived.
#[test]
fn the_committed_feature_anchors_produce_the_first_ready_batch_for_this_shape() {
    let declaration = feature_coverage_declaration();
    let sources = native_capability_surface();
    let anchors = PLATFORM_GATE_POLICY.feature_evidence();
    assert!(
        anchors.findings().is_empty(),
        "the committed evidence table must be structurally clean: {:?}",
        anchors.findings()
    );

    let ledger = FeaturePlatformLedger::from_declarations_with_evidence(
        std::slice::from_ref(&declaration),
        &sources,
        PLATFORM_GATE_POLICY.evidence_closure(&sources),
    );
    assert_eq!(ledger.len(), FeatureId::ALL.len() * PlatformAxis::ALL.len());

    let findings = feature_platform_gate_findings(&ledger, &sources, &PLATFORM_GATE_POLICY);
    assert!(
        findings
            .iter()
            .all(|finding| finding.rule() == PlatformGateRule::G2),
        "the P4 evidence closure is the only rule that may be open: {findings:?}"
    );

    // The first real `Ready` batch: every committed anchor for this shape
    // materializes exactly once, on the axis whose source commitment is
    // complete, and the folded cell carries the committed test id. An anchor
    // may only land on a declared delivery.
    let mut materialized = 0usize;
    for row in anchors
        .rows_for(declaration.frontend)
        .filter(|row| row.is_anchored())
    {
        let delivered = declaration
            .entries
            .iter()
            .find(|entry| entry.feature == row.feature)
            .is_some_and(|entry| {
                matches!(
                    entry.support,
                    CapabilitySupport::Reference | CapabilitySupport::Native { .. }
                )
            });
        assert!(
            delivered,
            "{}: an anchored row must target a declared delivery",
            row.feature.id()
        );

        let ready: Vec<_> = PlatformAxis::ALL
            .iter()
            .filter_map(|platform| ledger.cell(row.feature, declaration.frontend, *platform))
            .filter(|cell| matches!(cell.status, FeaturePlatformStatus::Ready))
            .collect();
        if ready.is_empty() {
            assert!(
                ledger
                    .iter()
                    .filter(|cell| cell.feature == row.feature)
                    .all(|cell| !cell.has_evidence()),
                "{}: an anchor must not attach where the source commitment is incomplete",
                row.feature.id()
            );
            continue;
        }
        assert_eq!(
            ready.len(),
            1,
            "{}: exactly one platform axis owns the complete source surface",
            row.feature.id()
        );
        assert_eq!(
            ready[0].evidence,
            row.anchor,
            "{}: the Ready cell must carry the committed anchor",
            row.feature.id()
        );
        materialized += 1;
    }
    assert!(
        materialized > 0,
        "the first real Ready batch must be non-empty on the supported host"
    );
    // The committed anchored census for this shape is pinned: a batch change
    // must move this number in the same change. `Ready` itself stays
    // host-derived (an anchor materializes only on the axis whose source
    // commitment is complete), so the count above is never hardcoded.
    assert_eq!(
        anchors
            .rows_for(declaration.frontend)
            .filter(|row| row.is_anchored())
            .count(),
        12,
        "the committed anchored census for this shape moved"
    );
    let admitted = ledger
        .iter()
        .filter(|cell| matches!(cell.status, FeaturePlatformStatus::Ready) && cell.has_evidence())
        .count();
    assert_eq!(
        admitted, materialized,
        "Ready == the committed anchor batch"
    );

    // G2 is not relaxed: the refused remainder is exactly the source-complete
    // cells without a usable committed anchor.
    let refused = ledger
        .iter()
        .filter(|cell| matches!(cell.status, FeaturePlatformStatus::Ready) && !cell.has_evidence())
        .count();
    assert_eq!(
        findings.len(),
        refused,
        "G2 must refuse exactly the source-complete cells without a usable anchor"
    );

    // G6 ceilings and the grid are unchanged by the evidence batch.
    let missing = ledger
        .iter()
        .filter(|cell| matches!(cell.status, FeaturePlatformStatus::Missing(_)))
        .count();
    assert_eq!(
        missing,
        PLATFORM_GATE_BASELINE.missing_ceiling(FrontendShape::Nsh),
        "a shape that changes its gap set must move its baseline in the same change"
    );
    assert_eq!(
        ledger
            .iter()
            .filter(|cell| matches!(cell.status, FeaturePlatformStatus::Unregistered(_)))
            .count(),
        0,
        "every remaining vocabulary-gap feature is declared a frontend gap, so no cell \
         may claim delivery of a feature with no capability identity"
    );
}

/// Counterexample self-check: a delivered entry narrowed to an unexplained
/// divergence is reported red by G3, so the gate above is not a rubber stamp.
#[test]
fn the_three_axis_gate_rejects_an_untyped_declaration() {
    let mut sabotaged = feature_coverage_declaration();
    let victim = sabotaged
        .entries
        .iter_mut()
        .find(|entry| {
            matches!(
                entry.support,
                CapabilitySupport::Reference | CapabilitySupport::Native { .. }
            ) && !entry.feature.platform_binding().capabilities().is_empty()
        })
        .expect("a capability-backed delivered entry");
    victim.support = CapabilitySupport::Divergent { reason: "" };

    let sources = native_capability_surface();
    let ledger = FeaturePlatformLedger::from_declaration(&sabotaged, &sources);
    let findings = feature_platform_gate_findings(&ledger, &sources, &PLATFORM_GATE_POLICY);
    assert!(
        findings
            .iter()
            .any(|finding| finding.rule() == PlatformGateRule::G3),
        "{findings:?}"
    );
}

/// Stage 4a lock: the Startup rows render the owner impact assessment
/// (impact + measured/unmeasured evidence) on every row, so the feature
/// declares Reference instead of a summary-only absence.
#[test]
fn startup_impact_assessment_declares_reference() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::StartupImpactAssessment)
        .expect("startup impact assessment is registered");
    assert!(
        matches!(entry.support, CapabilitySupport::Reference),
        "impact renders on dedicated Startup rows: {:?}",
        entry.support
    );
}

#[test]
fn variable_speed_replay_is_backed_by_the_performance_replay_surface() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::VariableSpeedReplayEngine)
        .expect("variable-speed replay is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn process_custom_label_is_backed_by_live_rows_and_the_label_editor() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::ProcessCustomLabel)
        .expect("process custom label is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn event_timeline_bookmarks_are_backed_by_the_replay_bookmark_editor() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::EventTimelineBookmarks)
        .expect("event timeline bookmarks are declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn trace_data_standard_export_is_backed_by_the_history_trace_export_entry() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::TraceDataStandardExport)
        .expect("trace export feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn system_snapshot_diff_is_backed_by_the_history_snapshot_panel() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::SystemSnapshotDiff)
        .expect("system snapshot diff is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

#[test]
fn leaderboard_rank_evolution_is_backed_by_the_history_leaderboard_panel() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::LeaderboardRankEvolution)
        .expect("leaderboard rank evolution is declared");
    assert_eq!(entry.support, CapabilitySupport::Reference);
}

/// Stage 13 audit lock: features NSH now renders through dedicated
/// surfaces (detail-page stat rows, sidebar enumeration, the service
/// log section, disk panels) declare Reference, not summary-only absence.
#[test]
fn detail_and_service_surface_features_declare_reference() {
    use FeatureId::*;
    let declaration = feature_coverage_declaration();
    for feature in [
        ServiceLogStream,
        RaplPowerDraw,
        GpuMemoryReadout,
        GpuAdapterEnumeration,
        StorageFilesystemMountAudit,
        DiskIopsQueueLatency,
        BatteryPowerInventory,
        FanSpeedTelemetry,
        ThermalZoneSensors,
        CpuCoreFrequency,
        CpuCacheTopology,
        CpuHeterogeneousCoreClass,
        SwapThroughputRate,
        ServiceInventoryStatus,
        ServiceUnitFileState,
        SmbiosMemorySlots,
        NpuTelemetry,
        FirmwareSecureBoot,
        CpuInstructionFeatures,
        BatteryRemainingTimeEstimate,
        MemoryCompressionZswap,
        ThermalThrottleEvents,
        CpuCStateAnalysis,
        ServiceFailureDiagnosis,
        ServiceRestartChurn,
        ServiceTimerSchedule,
        ServiceSocketActivation,
        ProcessEfficiencyMode,
        PsiMultiWindowTelemetry,
        PressureLoadAverageNormalized,
        CpuInterruptAffinityBalance,
        PressureSaturationGrade,
        MemoryThrashingHealthScore,
        ServiceCgroupResourceLimits,
        StorageTopAccessedFiles,
        MultiFormatExport,
        DiskReadOnlyFailureAlert,
        PressureNativeAlertIntegration,
        DiskDeviceTopology,
        ProcessOwnerCredentials,
        MemoryChannelSymmetry,
        GpuThrottleReasons,
        NumaMemoryDistribution,
        TelemetryPercentileAggregation,
        ProcessGpuAttribution,
        MemoryLeakTrend,
        ThreadContextSwitchRates,
        SocketQueueBacklog,
        UseBottleneckAttribution,
        ListeningPortTopology,
        UdsPeerTopology,
        MemoryVmaMap,
        SharedMemorySegments,
        GpuEngineUtilization,
        GpuTemperatureReadout,
        GpuPowerDraw,
        GpuCoreClockFrequency,
        GpuCodecUtilization,
        GpuFirmwareApiRuntime,
        GpuProcessClients,
        ProcessEventTrace,
        GpuResetTdrLogs,
        GpuLinkTopology,
        PcieLinkSpeedDegradation,
        OomImminentWarning,
        DirtyWritebackFlow,
        GlobalFdPoolCapacity,
        PressureDStateRatio,
        VirtualMemoryFsCapacity,
        ServiceStateMachine,
        CpuEnergyPerformancePreference,
        CpuThermalBoostStatus,
        HardwareTopologyTree,
        NetworkRollingBandwidth,
        StorageTrimDiscardSupport,
        PosixSysvMessageQueues,
        MemoryCompactionStall,
        NamedSemaphoresInventory,
        FileLocksAudit,
        IpcBufferSaturation,
        MandatoryAccessControlLabels,
        ThreadZombieDetection,
        HandleLeakTrendAnalysis,
        OffCpuBlockingAnalysis,
        MemfdSealsAudit,
    ] {
        let entry = declaration
            .entries
            .iter()
            .find(|entry| entry.feature == feature)
            .expect("audited feature is registered");
        assert!(
            matches!(entry.support, CapabilitySupport::Reference),
            "{feature:?} renders through a dedicated NSH surface: {:?}",
            entry.support
        );
    }
}
