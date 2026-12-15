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
            "handles.reverse-path-search",
            "accelerator.npu-inference",
            "pressure.unresponsive-apps",
            "ipc.dbus-service-topology",
            "ipc.dbus-introspection",
            "ipc.pipe-deadlock",
            "tracing.pmu-counters",
            "tracing.syscall-distribution",
            "tracing.slow-syscall-trap",
            "tracing.cpu-flame-graph",
            "history.time-travel-scrubber",
            "history.chart-image-export",
        ]
    );
}

/// The six census features are anchored on this shape's real delivered
/// surfaces, so each one must declare a delivery the committed anchor can
/// land on.
#[test]
fn the_census_features_declare_ported() {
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
            CapabilitySupport::Ported,
            "{}: the anchored census feature must declare Ported",
            feature.id()
        );
    }
}

/// The process-properties census replicated in Stage 1 (all-engine facet
/// rows plus the Overview page-fault/THP/OOM fields) backs these sixteen
/// features with dedicated NSH surfaces, so each declares Ported.
#[test]
fn the_properties_census_features_declare_ported() {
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
            CapabilitySupport::Ported,
            "{}: the properties-census feature must declare Ported",
            feature.id()
        );
    }
}

/// P5 M3.4 hard gate against the REAL layer-B declaration of the selected
/// native adapter, with the committed feature-level evidence anchors attached.
///
/// The NSH anchor batch (ADR-065) commits the six census features on this
/// shape's real delivered surfaces in `scripts/parity/feature_evidence.tsv`:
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
                    CapabilitySupport::Reference
                        | CapabilitySupport::Ported
                        | CapabilitySupport::Native { .. }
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
        6,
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
                CapabilitySupport::Reference
                    | CapabilitySupport::Ported
                    | CapabilitySupport::Native { .. }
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
/// declares Ported instead of the summary-only divergence.
#[test]
fn startup_impact_assessment_declares_ported() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::StartupImpactAssessment)
        .expect("startup impact assessment is registered");
    assert!(
        matches!(entry.support, CapabilitySupport::Ported),
        "impact renders on dedicated Startup rows: {:?}",
        entry.support
    );
}

/// Stage 13 audit lock: features NSH now renders through dedicated
/// surfaces (detail-page stat rows, sidebar enumeration, the service
/// log section, disk panels) declare Ported, not summary divergence.
#[test]
fn detail_and_service_surface_features_declare_ported() {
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
            matches!(entry.support, CapabilitySupport::Ported),
            "{feature:?} renders through a dedicated NSH surface: {:?}",
            entry.support
        );
    }
}

/// Stage 0.7.0 guard: the NSH declaration census must move deliberately.
///
/// The declaration already proves totality and pins the unsupported set, but
/// those checks could still let a Ported/Divergent row silently change sides.
/// Pinning the three support totals makes every coverage promotion or
/// regression update this test in the same commit as its evidence.
#[test]
fn feature_support_counts_are_pinned_to_stage_89() {
    let declaration = feature_coverage_declaration();
    let mut ported = 0usize;
    let mut divergent = 0usize;
    let mut unsupported = 0usize;
    for entry in &declaration.entries {
        match entry.support {
            CapabilitySupport::Ported => ported += 1,
            CapabilitySupport::Divergent { .. } => divergent += 1,
            CapabilitySupport::Unsupported { .. } => unsupported += 1,
            CapabilitySupport::Reference | CapabilitySupport::Native { .. } => {}
        }
    }
    assert_eq!(declaration.entries.len(), 225, "FeatureId::ALL census moved");
    assert_eq!(ported, 120, "NSH Ported census moved");
    assert_eq!(divergent, 93, "NSH Divergent/SUMMARY_ONLY census moved");
    assert_eq!(unsupported, 12, "NSH Unsupported census moved");
}
