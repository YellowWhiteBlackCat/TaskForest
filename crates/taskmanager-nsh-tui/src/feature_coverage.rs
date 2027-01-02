//! The NSH terminal's feature-coverage declaration (ADR-066).
//!
//! `taskmanager-nsh-tui` (`taskforest-nt`) shares `taskmanager-nsh-surface`
//! and `taskmanager-nsh-surface::snapshot` with the desktop NSH surface.
//! A feature is declared [`CapabilitySupport::Ported`] only when the shared
//! surface renders the facet with matching terminal semantics; features whose
//! facts only appear in summary text or lack a delivered NSH surface stay
//! explicitly [`CapabilitySupport::Unsupported`].

use taskmanager_ui_contract::{
    CapabilitySupport, FeatureCoverageDeclaration, FeatureCoverageEntry, FeatureId, FrontendShape,
};

/// Driver for facets that reach NSH only through a summary text projection.
const SUMMARY_ONLY: &str = "the shared NSH surface projects this fact as summary text only; a \
                            dedicated terminal surface is not yet delivered";

/// Declare NSH terminal's complete feature-coverage decision set.
#[must_use]
pub fn feature_coverage_declaration() -> FeatureCoverageDeclaration {
    FeatureCoverageDeclaration {
        frontend: FrontendShape::Tui,
        entries: FeatureId::ALL
            .iter()
            .map(|feature| FeatureCoverageEntry {
                feature: *feature,
                support: support(*feature),
            })
            .collect(),
    }
}

/// One explicit support decision per feature. Exhaustive with no wildcard
/// arm so a new `FeatureId` fails to compile until declared here.
const fn support(feature: FeatureId) -> CapabilitySupport {
    use CapabilitySupport::{Ported, Unsupported};
    match feature {
        // -- surfaces shared through taskmanager-nsh-surface ----------------
        // The committed `scripts/parity/feature_evidence.tsv` anchors this
        // shape's scheduler-policy and masquerading-detection deliveries on
        // the real process-properties rows the terminal renders
        // (`proc.sched_policy` in Overview, the command-identity mismatch
        // line in Command). An anchored row must target a declared delivery,
        // so both stay `Ported` here.
        FeatureId::ProcessSchedulerPolicy
        | FeatureId::ProcessMasqueradingDetection
        | FeatureId::ProcessPriorityMapping
        | FeatureId::ProcessAffinityMask
        | FeatureId::ProcessTreeKill
        | FeatureId::ProcessCompoundFilter
        | FeatureId::MemoryBreakdownRssPss
        | FeatureId::MemoryProcessSwapCharge
        | FeatureId::HandleEnumeration
        | FeatureId::ThreadTopologyEnumeration
        | FeatureId::ProcessNetworkThroughput
        | FeatureId::ProcessLogicalPhysicalIo
        | FeatureId::DiskSmartHealth
        | FeatureId::SystemdDependencyDag
        | FeatureId::ServiceLifecycleControl
        | FeatureId::StartupItemControl
        | FeatureId::StartupImpactAssessment
        | FeatureId::MultiResolutionRingBuffer
        | FeatureId::HistoryLttbDownsampling
        | FeatureId::ProcessAncestorLineage
        | FeatureId::HandleFdLimitSaturation
        | FeatureId::MemoryPageFaults
        | FeatureId::MemoryTransparentHugePages
        | FeatureId::HandleTypeClassification
        | FeatureId::DeletedFileHandleWatch
        | FeatureId::ThreadRunqueueLatency
        | FeatureId::ThreadUninterruptibleSleepDiagnosis
        | FeatureId::ThreadWaitChannelClassification
        | FeatureId::SocketInventory
        | FeatureId::SocketStateTracking
        | FeatureId::SocketRttMetrics
        | FeatureId::ProcessOomScore
        | FeatureId::LinuxNamespaceAudit
        | FeatureId::PosixCapabilitiesAudit
        | FeatureId::SeccompFilterAudit
        | FeatureId::SecurityNoNewPrivs
        | FeatureId::ServiceLogStream
        | FeatureId::RaplPowerDraw
        | FeatureId::GpuMemoryReadout
        | FeatureId::GpuAdapterEnumeration
        | FeatureId::StorageFilesystemMountAudit
        | FeatureId::DiskIopsQueueLatency
        | FeatureId::BatteryPowerInventory
        | FeatureId::FanSpeedTelemetry
        | FeatureId::ThermalZoneSensors
        | FeatureId::CpuCoreFrequency
        | FeatureId::CpuCacheTopology
        | FeatureId::CpuHeterogeneousCoreClass
        | FeatureId::SwapThroughputRate
        | FeatureId::ServiceInventoryStatus
        | FeatureId::ServiceUnitFileState
        | FeatureId::SmbiosMemorySlots
        | FeatureId::NpuTelemetry
        | FeatureId::FirmwareSecureBoot
        | FeatureId::CpuInstructionFeatures
        | FeatureId::BatteryRemainingTimeEstimate
        | FeatureId::MemoryCompressionZswap
        | FeatureId::ThermalThrottleEvents
        | FeatureId::CpuCStateAnalysis
        | FeatureId::ServiceFailureDiagnosis
        | FeatureId::ServiceRestartChurn
        | FeatureId::ServiceTimerSchedule
        | FeatureId::ServiceSocketActivation
        | FeatureId::ProcessEfficiencyMode
        | FeatureId::PsiMultiWindowTelemetry
        | FeatureId::PressureLoadAverageNormalized
        | FeatureId::CpuInterruptAffinityBalance
        | FeatureId::PressureSaturationGrade
        | FeatureId::MemoryThrashingHealthScore
        | FeatureId::ServiceCgroupResourceLimits
        | FeatureId::StorageTopAccessedFiles
        | FeatureId::MultiFormatExport
        | FeatureId::DiskReadOnlyFailureAlert
        | FeatureId::PressureNativeAlertIntegration
        | FeatureId::DiskDeviceTopology
        | FeatureId::ProcessOwnerCredentials
        | FeatureId::MemoryChannelSymmetry
        | FeatureId::GpuThrottleReasons
        | FeatureId::NumaMemoryDistribution
        | FeatureId::TelemetryPercentileAggregation
        | FeatureId::ProcessGpuAttribution
        | FeatureId::MemoryLeakTrend
        | FeatureId::ThreadContextSwitchRates
        | FeatureId::SocketQueueBacklog
        | FeatureId::UseBottleneckAttribution
        | FeatureId::ListeningPortTopology
        | FeatureId::UdsPeerTopology
        | FeatureId::MemoryVmaMap
        | FeatureId::SharedMemorySegments
        | FeatureId::GpuEngineUtilization
        | FeatureId::GpuTemperatureReadout
        | FeatureId::GpuPowerDraw
        | FeatureId::GpuCoreClockFrequency
        | FeatureId::GpuCodecUtilization
        | FeatureId::GpuFirmwareApiRuntime
        | FeatureId::GpuProcessClients
        | FeatureId::ProcessEventTrace
        | FeatureId::GpuResetTdrLogs
        | FeatureId::GpuLinkTopology
        | FeatureId::PcieLinkSpeedDegradation
        | FeatureId::OomImminentWarning
        | FeatureId::DirtyWritebackFlow
        | FeatureId::GlobalFdPoolCapacity
        | FeatureId::PressureDStateRatio
        | FeatureId::VirtualMemoryFsCapacity
        | FeatureId::ServiceStateMachine
        | FeatureId::CpuEnergyPerformancePreference
        | FeatureId::CpuThermalBoostStatus
        | FeatureId::HardwareTopologyTree
        | FeatureId::NetworkRollingBandwidth
        | FeatureId::StorageTrimDiscardSupport
        | FeatureId::PosixSysvMessageQueues
        | FeatureId::MemoryCompactionStall
        | FeatureId::NamedSemaphoresInventory
        | FeatureId::FileLocksAudit
        | FeatureId::HandleReversePathSearch
        | FeatureId::NetworkSocketReset
        | FeatureId::IpcBufferSaturation
        | FeatureId::MandatoryAccessControlLabels
        | FeatureId::ThreadZombieDetection
        | FeatureId::HandleLeakTrendAnalysis
        | FeatureId::OffCpuBlockingAnalysis
        | FeatureId::MemfdSealsAudit
        | FeatureId::SandboxEnvironmentDetection
        | FeatureId::TraceDataStandardExport => Ported,
        // -- facts rendered only as summary text projections --------------
        FeatureId::ProcessTwoPhaseTermination
        | FeatureId::ProcessFreezeThawControl
        | FeatureId::PowerProfilesDaemon
        | FeatureId::CompilerHardeningAudit
        | FeatureId::NetworkTrafficShaping
        | FeatureId::ProcessIoPriority
        | FeatureId::UserServiceAggregation
        | FeatureId::ProcessCgroupResourceLimiting
        | FeatureId::EnergyImpactScore
        | FeatureId::ServiceUnitFileDropIns
        | FeatureId::PipeGraphVisualization
        | FeatureId::ProcessTrimWorkingSet
        | FeatureId::ProcessCoreDump
        | FeatureId::ProcessAutoRestartRule
        | FeatureId::ProcessCustomLabel
        | FeatureId::StorageSpaceDepletionCountdown
        | FeatureId::StorageIoStallDiagnosis
        | FeatureId::RaidPoolTopology
        | FeatureId::ProcessWakeupFrequency
        | FeatureId::SleepInhibitLocks
        | FeatureId::DisplayBacklightPower
        | FeatureId::UsbDeviceRuntimePm
        | FeatureId::SessionEnergyCostCalculation
        | FeatureId::LandlockSandboxAudit
        | FeatureId::BinarySignatureVerification
        | FeatureId::SoftirqSaturationAnalysis
        | FeatureId::FilesystemLockLatency
        | FeatureId::DnsReverseLookup
        | FeatureId::GeoIpAsnLookup
        | FeatureId::SocketConnectionAuditFeed
        | FeatureId::MaliciousConnectionDetection
        | FeatureId::WindowsIntegrityLevels
        | FeatureId::MacosTccPermissions
        | FeatureId::PrivilegeAnomalyDetection
        | FeatureId::CodeInjectionDetection
        | FeatureId::ApplicationProtocolInference
        | FeatureId::OrphanSocketLeakDetection
        | FeatureId::ProcessNumaMemoryPolicy
        | FeatureId::NumaThrashingAlert
        | FeatureId::HeterogeneousInterconnectArchitecture
        | FeatureId::DbusTrafficMonitoring
        | FeatureId::WindowsNamedPipes
        | FeatureId::KernelEventNotifiers
        | FeatureId::SharedMemorySecurityAudit
        | FeatureId::DbusActivationLatency
        | FeatureId::OrphanIpcReclamation
        | FeatureId::TopIpcThroughputProducers
        | FeatureId::PipePeerPidLookup
        | FeatureId::UdsPeerAssociation
        | FeatureId::DeviceNodeHandleInspection
        | FeatureId::EmergencyCloseHandleAction
        | FeatureId::WindowsAccessTokenAudit
        | FeatureId::MountNamespaceRootLookup
        | FeatureId::EpollSubscriptionHotspots
        | FeatureId::ThreadCallstackSampling
        | FeatureId::ThreadFutexContention
        | FeatureId::ThreadStackLayoutGuard
        | FeatureId::ThreadSchedulingNiceAffinity
        | FeatureId::ThreadPoolWorkerHeuristics
        | FeatureId::ThreadSuspendResumeControl
        | FeatureId::MemorySmapsRollupTiering
        | FeatureId::SharedMemorySegmentCrossAudit
        | FeatureId::MemoryDirtyPagePressure
        | FeatureId::UserspaceAllocatorInference
        | FeatureId::WindowsCommitKernelPools
        | FeatureId::ThreadLocalStorageAudit
        | FeatureId::ThreadChurnWarning
        | FeatureId::ThreadCpuSliceHeatmap
        | FeatureId::MacosMemoryClassification
        | FeatureId::MemoryReadOnlyStringProbing
        | FeatureId::VmaSnapshotDiff
        | FeatureId::CodeSectionIntegrityAudit
        | FeatureId::ProcessFileActivityTrace
        | FeatureId::SocketLifecycleAuditStream
        | FeatureId::DynamicAllocationProfiling
        | FeatureId::MutexContentionProfiler
        | FeatureId::PageFaultCallchainBacktrace
        | FeatureId::ContextSwitchTriggerAnalysis
        | FeatureId::FlightRecordingModeHook
        | FeatureId::DynamicTracingCapabilityGate
        | FeatureId::GhostProcessesCapture
        | FeatureId::SystemSnapshotDiff
        | FeatureId::BlackboxCrashPreservation
        | FeatureId::OfflineSessionRecording
        | FeatureId::EventTimelineBookmarks
        | FeatureId::LeaderboardRankEvolution
        | FeatureId::BenchmarkAbComparison
        | FeatureId::VariableSpeedReplayEngine
        | FeatureId::EnterprisePrivacyRedaction => Unsupported {
            reason: SUMMARY_ONLY,
        },
        // -- typed absences ------------------------------------------------
        FeatureId::NpuInferenceTelemetry => Unsupported {
            reason: "no NSH terminal surface renders per-inference attribution",
        },
        FeatureId::UnresponsiveAppDetection
        | FeatureId::DbusServiceTopology
        | FeatureId::DbusIntrospection
        | FeatureId::PipeDeadlockDiagnosis
        | FeatureId::PmuCounterAbstraction
        | FeatureId::SyscallDistributionProfiling
        | FeatureId::SlowSyscallTrap
        | FeatureId::CpuFlameGraph
        | FeatureId::TimeTravelScrubber
        | FeatureId::HistoryChartImageExport => Unsupported {
            reason: "no NSH terminal surface renders this shared projection yet",
        },
        FeatureId::ProcessAutomationPolicy
        | FeatureId::SystemEntryIntegration
        | FeatureId::ResidentMonitorSurface
        | FeatureId::CustomDashboardPages
        | FeatureId::LocalReadOnlyMcpServer
        | FeatureId::LocalReadOnlyWebDashboard => Unsupported {
            reason: "0.9.0 competitive-parity surface not yet delivered",
        },
    }
}

#[cfg(test)]
#[path = "../tests/headless/feature_coverage_tests.rs"]
mod tests;
