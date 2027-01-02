//! The NSH shape's feature-coverage declaration (ADR-065 Tier-1 successor).
//!
//! NSH is the product reference shape (ADR-066): it renders the shared shell
//! projections through its own surface layer over the GPUI host. A feature is
//! declared [`CapabilitySupport::Reference`] only when this crate really
//! renders the shared projection facet that backs it with matching semantics
//! (dedicated control, table column, chart series, or properties facet rows).
//! A feature whose fact reaches NSH only through summary text, or has no NSH
//! surface at all, is declared [`CapabilitySupport::Unsupported`] with its
//! driver. Every registered feature is declared here - a gap stays visible,
//! never silently absent. This is the honest coverage gap, not a target list:
//! claiming `Reference` without a surface would be exactly the silent
//! overclaim the registry exists to prevent.
//!
//! ## Honesty boundary
//!
//! The declaration proves DECLARATION discipline - no silent omission, every
//! deliberate absence or simplification carries a reason. It does not prove
//! behavioral equivalence; a `Reference` cell claims the intent to match, never
//! the match itself (behavior evidence stays with this shape's tests and the
//! committed feature-evidence anchors).

use taskmanager_ui_contract::{
    CapabilitySupport, FeatureCoverageDeclaration, FeatureCoverageEntry, FeatureId, FrontendShape,
};

/// Driver for facets that reach NSH only through a summary text projection.
const SUMMARY_ONLY: &str = "NSH renders this fact through its shared properties/text \
                            projections only; the dedicated reference surface is not yet \
                            delivered";

/// Declare NSH's complete feature-coverage decision set.
#[must_use]
pub fn feature_coverage_declaration() -> FeatureCoverageDeclaration {
    FeatureCoverageDeclaration {
        frontend: FrontendShape::Nsh,
        entries: FeatureId::ALL
            .iter()
            .map(|feature| FeatureCoverageEntry {
                feature: *feature,
                support: support(*feature),
            })
            .collect(),
    }
}

/// One explicit support decision per feature. The match is exhaustive with no
/// wildcard arm, so a newly registered `FeatureId` fails to compile until this
/// shape states its position.
const fn support(feature: FeatureId) -> CapabilitySupport {
    use CapabilitySupport::{Reference, Unsupported};
    match feature {
        // -- surfaces this shape really renders with matching semantics --
        FeatureId::ProcessPriorityMapping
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
        | FeatureId::HandleReversePathSearch
        | FeatureId::MemoryPageFaults
        | FeatureId::MemoryTransparentHugePages
        | FeatureId::HandleTypeClassification
        | FeatureId::DeletedFileHandleWatch
        | FeatureId::DeviceNodeHandleInspection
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
        | FeatureId::MemoryReadOnlyStringProbing
        | FeatureId::MemorySmapsRollupTiering
        | FeatureId::MemoryDirtyPagePressure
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
        | FeatureId::IpcBufferSaturation
        | FeatureId::MandatoryAccessControlLabels
        | FeatureId::ThreadZombieDetection
        | FeatureId::ThreadPoolWorkerHeuristics
        | FeatureId::ThreadSchedulingNiceAffinity
        | FeatureId::ThreadFutexContention
        | FeatureId::ContextSwitchTriggerAnalysis
        | FeatureId::ThreadCpuSliceHeatmap
        | FeatureId::ThreadLocalStorageAudit
        | FeatureId::ThreadChurnWarning
        | FeatureId::CompilerHardeningAudit
        | FeatureId::CodeInjectionDetection
        | FeatureId::ApplicationProtocolInference
        | FeatureId::OrphanSocketLeakDetection
        | FeatureId::StorageIoStallDiagnosis
        | FeatureId::SoftirqSaturationAnalysis
        | FeatureId::PrivilegeAnomalyDetection
        | FeatureId::SharedMemorySecurityAudit
        | FeatureId::SharedMemorySegmentCrossAudit
        | FeatureId::UserspaceAllocatorInference
        | FeatureId::HandleLeakTrendAnalysis
        | FeatureId::OffCpuBlockingAnalysis
        | FeatureId::MemfdSealsAudit
        | FeatureId::KernelEventNotifiers
        | FeatureId::EpollSubscriptionHotspots
        | FeatureId::MountNamespaceRootLookup
        | FeatureId::SandboxEnvironmentDetection
        | FeatureId::HistoryChartImageExport
        | FeatureId::ProcessFreezeThawControl
        | FeatureId::NetworkSocketReset
        | FeatureId::ProcessSchedulerPolicy
        | FeatureId::ServiceUnitFileDropIns
        | FeatureId::ProcessMasqueradingDetection
        | FeatureId::UserServiceAggregation
        | FeatureId::ProcessIoPriority
        | FeatureId::ProcessCgroupResourceLimiting
        | FeatureId::SleepInhibitLocks
        | FeatureId::UsbDeviceRuntimePm
        | FeatureId::DisplayBacklightPower
        | FeatureId::ProcessWakeupFrequency
        | FeatureId::EnergyImpactScore
        | FeatureId::StorageSpaceDepletionCountdown
        | FeatureId::VmaSnapshotDiff
        | FeatureId::MutexContentionProfiler
        | FeatureId::SocketConnectionAuditFeed
        | FeatureId::PipePeerPidLookup
        | FeatureId::MaliciousConnectionDetection
        | FeatureId::DynamicTracingCapabilityGate
        | FeatureId::OrphanIpcReclamation
        | FeatureId::NumaThrashingAlert
        | FeatureId::PipeGraphVisualization
        | FeatureId::FilesystemLockLatency
        | FeatureId::UdsPeerAssociation
        | FeatureId::RaidPoolTopology
        | FeatureId::WindowsCommitKernelPools
        | FeatureId::VariableSpeedReplayEngine
        | FeatureId::ProcessCustomLabel
        | FeatureId::EventTimelineBookmarks
        | FeatureId::SystemSnapshotDiff
        | FeatureId::LeaderboardRankEvolution
        | FeatureId::TraceDataStandardExport => Reference,
        // -- facts rendered only as summary text projections --------------
        FeatureId::ProcessTwoPhaseTermination
        | FeatureId::PowerProfilesDaemon
        | FeatureId::NetworkTrafficShaping
        | FeatureId::ProcessTrimWorkingSet
        | FeatureId::ProcessCoreDump
        | FeatureId::ProcessAutoRestartRule
        | FeatureId::SessionEnergyCostCalculation
        | FeatureId::LandlockSandboxAudit
        | FeatureId::BinarySignatureVerification
        | FeatureId::DnsReverseLookup
        | FeatureId::GeoIpAsnLookup
        | FeatureId::WindowsIntegrityLevels
        | FeatureId::MacosTccPermissions
        | FeatureId::ProcessNumaMemoryPolicy
        | FeatureId::HeterogeneousInterconnectArchitecture
        | FeatureId::DbusTrafficMonitoring
        | FeatureId::WindowsNamedPipes
        | FeatureId::DbusActivationLatency
        | FeatureId::TopIpcThroughputProducers
        | FeatureId::EmergencyCloseHandleAction
        | FeatureId::WindowsAccessTokenAudit
        | FeatureId::ThreadCallstackSampling
        | FeatureId::ThreadStackLayoutGuard
        | FeatureId::ThreadSuspendResumeControl
        | FeatureId::MacosMemoryClassification
        | FeatureId::CodeSectionIntegrityAudit
        | FeatureId::ProcessFileActivityTrace
        | FeatureId::SocketLifecycleAuditStream
        | FeatureId::DynamicAllocationProfiling
        | FeatureId::PageFaultCallchainBacktrace
        | FeatureId::FlightRecordingModeHook
        | FeatureId::GhostProcessesCapture
        | FeatureId::BlackboxCrashPreservation
        | FeatureId::OfflineSessionRecording
        | FeatureId::BenchmarkAbComparison
        | FeatureId::EnterprisePrivacyRedaction => Unsupported {
            reason: SUMMARY_ONLY,
        },
        // -- typed absences ------------------------------------------------
        FeatureId::NpuInferenceTelemetry => Unsupported {
            reason: "no NSH surface renders per-inference attribution",
        },
        FeatureId::UnresponsiveAppDetection
        | FeatureId::DbusServiceTopology
        | FeatureId::DbusIntrospection
        | FeatureId::PipeDeadlockDiagnosis
        | FeatureId::PmuCounterAbstraction
        | FeatureId::SyscallDistributionProfiling
        | FeatureId::SlowSyscallTrap
        | FeatureId::CpuFlameGraph
        | FeatureId::TimeTravelScrubber => Unsupported {
            reason: "reference surface not yet delivered; no NSH surface \
                     renders this shared projection yet",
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
