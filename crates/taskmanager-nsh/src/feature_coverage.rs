//! The NSH shape's feature-coverage declaration (ADR-065 Tier-1 successor).
//!
//! NSH is a PORTING shape over the GPUI host: it renders the shared shell
//! projections through its own surface layer. A feature is declared
//! [`CapabilitySupport::Ported`] only when this crate really renders the
//! shared projection facet that backs it with matching semantics (dedicated
//! control, table column, chart series, or properties facet rows); a feature
//! whose fact reaches NSH only through a summary text projection is declared
//! [`CapabilitySupport::Divergent`] with that driver; a feature with no NSH
//! surface is declared [`CapabilitySupport::Unsupported`]. Every registered
//! feature is declared here - a gap stays visible, never silently absent.
//! This is the honest coverage gap, not a target list: claiming `Ported`
//! without a surface would be exactly the silent overclaim the registry
//! exists to prevent.
//!
//! ## Honesty boundary
//!
//! The declaration proves DECLARATION discipline - no silent omission, every
//! deliberate absence or simplification carries a reason. It does not prove
//! behavioral equivalence; a `Ported` cell claims the intent to match, never
//! the match itself (behavior evidence stays with this shape's tests and the
//! committed feature-evidence anchors).

use taskmanager_ui_contract::{
    CapabilitySupport, FeatureCoverageDeclaration, FeatureCoverageEntry, FeatureId, FrontendShape,
};

/// Driver for facets NSH renders only as a summary text projection.
const SUMMARY_ONLY: &str = "NSH renders this fact through its shared properties/text \
                            projections; the dedicated GPUI surface is not yet replicated";

/// Driver for per-adapter/per-engine GPU facts NSH does not render.
const GPU_DETAIL_ABSENT: &str = "no NSH surface renders this per-adapter/per-engine GPU \
                                 fact; NSH carries the aggregate GPU headline only";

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
    use CapabilitySupport::{Divergent, Ported, Unsupported};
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
        | FeatureId::SandboxEnvironmentDetection => Ported,
        // -- facts rendered only as summary text projections --------------
        FeatureId::HardwareTopologyTree
        | FeatureId::ProcessSchedulerPolicy
        | FeatureId::ProcessTwoPhaseTermination
        | FeatureId::ProcessMasqueradingDetection
        | FeatureId::PressureDStateRatio
        | FeatureId::ProcessFreezeThawControl
        | FeatureId::ServiceStateMachine
        | FeatureId::NetworkRollingBandwidth
        | FeatureId::DirtyWritebackFlow
        | FeatureId::VirtualMemoryFsCapacity
        | FeatureId::StorageTrimDiscardSupport
        | FeatureId::PowerProfilesDaemon
        | FeatureId::CompilerHardeningAudit
        | FeatureId::GlobalFdPoolCapacity
        | FeatureId::FileLocksAudit
        | FeatureId::NetworkSocketReset
        | FeatureId::NetworkTrafficShaping
        | FeatureId::ProcessIoPriority
        | FeatureId::MandatoryAccessControlLabels
        | FeatureId::UserServiceAggregation
        | FeatureId::OffCpuBlockingAnalysis
        | FeatureId::ProcessCgroupResourceLimiting
        | FeatureId::EnergyImpactScore
        | FeatureId::CpuEnergyPerformancePreference
        | FeatureId::ServiceUnitFileDropIns
        | FeatureId::NamedSemaphoresInventory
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
        | FeatureId::MemoryCompactionStall
        | FeatureId::OomImminentWarning
        | FeatureId::IpcBufferSaturation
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
        | FeatureId::PcieLinkSpeedDegradation
        | FeatureId::CpuThermalBoostStatus
        | FeatureId::HeterogeneousInterconnectArchitecture
        | FeatureId::DbusTrafficMonitoring
        | FeatureId::PosixSysvMessageQueues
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
        | FeatureId::HandleLeakTrendAnalysis
        | FeatureId::WindowsAccessTokenAudit
        | FeatureId::MemfdSealsAudit
        | FeatureId::MountNamespaceRootLookup
        | FeatureId::EpollSubscriptionHotspots
        | FeatureId::ThreadCallstackSampling
        | FeatureId::ThreadFutexContention
        | FeatureId::ThreadStackLayoutGuard
        | FeatureId::ThreadSchedulingNiceAffinity
        | FeatureId::ThreadPoolWorkerHeuristics
        | FeatureId::ThreadSuspendResumeControl
        | FeatureId::ThreadZombieDetection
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
        | FeatureId::TraceDataStandardExport
        | FeatureId::DynamicTracingCapabilityGate
        | FeatureId::GhostProcessesCapture
        | FeatureId::SystemSnapshotDiff
        | FeatureId::BlackboxCrashPreservation
        | FeatureId::OfflineSessionRecording
        | FeatureId::EventTimelineBookmarks
        | FeatureId::LeaderboardRankEvolution
        | FeatureId::BenchmarkAbComparison
        | FeatureId::VariableSpeedReplayEngine
        | FeatureId::EnterprisePrivacyRedaction => Divergent {
            reason: SUMMARY_ONLY,
        },
        // -- typed absences ------------------------------------------------
        FeatureId::GpuResetTdrLogs | FeatureId::GpuProcessClients | FeatureId::GpuLinkTopology => {
            Unsupported {
                reason: GPU_DETAIL_ABSENT,
            }
        }
        FeatureId::NpuInferenceTelemetry => Unsupported {
            reason: "no NSH surface renders per-inference attribution",
        },
        FeatureId::HandleReversePathSearch
        | FeatureId::UnresponsiveAppDetection
        | FeatureId::DbusServiceTopology
        | FeatureId::DbusIntrospection
        | FeatureId::PipeDeadlockDiagnosis
        | FeatureId::PmuCounterAbstraction
        | FeatureId::SyscallDistributionProfiling
        | FeatureId::SlowSyscallTrap
        | FeatureId::ProcessEventTrace
        | FeatureId::CpuFlameGraph
        | FeatureId::TimeTravelScrubber
        | FeatureId::HistoryChartImageExport => Unsupported {
            reason: "reference surface not yet delivered; no NSH surface \
                     renders this shared projection yet",
        },
    }
}

#[cfg(test)]
#[path = "../tests/headless/feature_coverage_tests.rs"]
mod tests;
