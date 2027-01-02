//! Competitive-parity workbench registry (UIFRAME-161).
//!
//! Binds every 0.9.0 [`ParityCapability`] to the product `FeatureId`s it
//! advances, a stable scene token, optional shared process-column tokens,
//! severity and evidence kind. The application owns the capability vocabulary,
//! i18n labels and planned platform posture; NSH and TUI bind these rows
//! instead of creating local capability, column or scene tables.

use taskmanager_application::diagnostic_workbench::DiagnosticSeverity;
use taskmanager_application::parity_workbench::{ParityCapability, ParityEvidenceKind};

use crate::columns::find_any;
use crate::feature_coverage::FeatureId;

/// One parity capability registered with its feature, scene, column and
/// evidence route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParityCapabilitySpec {
    pub capability: ParityCapability,
    /// Stable scene token shared by NSH and TUI. The primary feature's
    /// machine id is the canonical route.
    pub scene_token: &'static str,
    /// The primary `FeatureId` that owns this capability's parity route.
    pub primary_feature: FeatureId,
    /// Every blueprint feature this capability advances, primary first.
    pub features: &'static [FeatureId],
    /// Shared column tokens this capability contributes or consumes.
    pub columns: &'static [&'static str],
    pub severity: DiagnosticSeverity,
    pub evidence_kind: ParityEvidenceKind,
}

/// The one registry of every 0.9.0 parity capability, in canonical order.
pub const PARITY_WORKBENCH: [ParityCapabilitySpec; 22] = [
    spec(
        ParityCapability::ProcessDeepInspection,
        FeatureId::ThreadTopologyEnumeration,
        &[
            FeatureId::ThreadTopologyEnumeration,
            FeatureId::HandleEnumeration,
            FeatureId::MemoryVmaMap,
            FeatureId::ThreadWaitChannelClassification,
            FeatureId::ThreadUninterruptibleSleepDiagnosis,
        ],
        &["Threads", "VirtualMemory", "WaitChannel"],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::ProcessFacts,
    ),
    spec(
        ParityCapability::OnDemandDiagnostics,
        FeatureId::ProcessCoreDump,
        &[
            FeatureId::ProcessCoreDump,
            FeatureId::ThreadCallstackSampling,
            FeatureId::UnresponsiveAppDetection,
            FeatureId::TraceDataStandardExport,
        ],
        &[],
        DiagnosticSeverity::Warning,
        ParityEvidenceKind::DiagnosticReport,
    ),
    spec(
        ParityCapability::FileOccupationAudit,
        FeatureId::HandleReversePathSearch,
        &[
            FeatureId::HandleReversePathSearch,
            FeatureId::FileLocksAudit,
            FeatureId::DeletedFileHandleWatch,
            FeatureId::MountNamespaceRootLookup,
            FeatureId::HandleEnumeration,
        ],
        &["PID", "Name"],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::FileSocketQuery,
    ),
    spec(
        ParityCapability::PortConnectionBrowser,
        FeatureId::SocketInventory,
        &[
            FeatureId::SocketInventory,
            FeatureId::SocketStateTracking,
            FeatureId::ListeningPortTopology,
            FeatureId::SocketQueueBacklog,
            FeatureId::NetworkSocketReset,
            FeatureId::ProcessNetworkThroughput,
        ],
        &["PID", "Name"],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::FileSocketQuery,
    ),
    spec(
        ParityCapability::ResourceLeakHeuristic,
        FeatureId::MemoryLeakTrend,
        &[
            FeatureId::MemoryLeakTrend,
            FeatureId::HandleLeakTrendAnalysis,
        ],
        &["Memory", "Threads"],
        DiagnosticSeverity::Warning,
        ParityEvidenceKind::Timeline,
    ),
    spec(
        ParityCapability::ProcessAutomationPolicy,
        FeatureId::ProcessAutomationPolicy,
        &[
            FeatureId::ProcessAutomationPolicy,
            FeatureId::ProcessAutoRestartRule,
            FeatureId::ProcessEfficiencyMode,
            FeatureId::ProcessPriorityMapping,
            FeatureId::ProcessAffinityMask,
            FeatureId::ProcessIoPriority,
        ],
        &["Nice"],
        DiagnosticSeverity::Warning,
        ParityEvidenceKind::PolicyLedger,
    ),
    spec(
        ParityCapability::ProcessResourceBudget,
        FeatureId::ProcessCgroupResourceLimiting,
        &[
            FeatureId::ProcessCgroupResourceLimiting,
            FeatureId::ProcessEfficiencyMode,
        ],
        &["CPU", "Memory"],
        DiagnosticSeverity::Warning,
        ParityEvidenceKind::PolicyLedger,
    ),
    spec(
        ParityCapability::AcceleratorAttribution,
        FeatureId::ProcessGpuAttribution,
        &[
            FeatureId::ProcessGpuAttribution,
            FeatureId::NpuTelemetry,
            FeatureId::GpuEngineUtilization,
            FeatureId::NpuInferenceTelemetry,
            FeatureId::GpuMemoryReadout,
        ],
        &[
            "NpuUtilization",
            "NpuEngine",
            "NpuMemory",
            "GpuEngine",
            "GpuEngineKind",
        ],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::ProcessFacts,
    ),
    spec(
        ParityCapability::OptionalHardwareSensors,
        FeatureId::ThermalZoneSensors,
        &[
            FeatureId::ThermalZoneSensors,
            FeatureId::FanSpeedTelemetry,
            FeatureId::RaplPowerDraw,
            FeatureId::CpuThermalBoostStatus,
        ],
        &[],
        DiagnosticSeverity::Warning,
        ParityEvidenceKind::DiagnosticReport,
    ),
    spec(
        ParityCapability::MacosEnergySensors,
        FeatureId::EnergyImpactScore,
        &[
            FeatureId::EnergyImpactScore,
            FeatureId::ProcessWakeupFrequency,
            FeatureId::SleepInhibitLocks,
            FeatureId::GpuEngineUtilization,
            FeatureId::SessionEnergyCostCalculation,
        ],
        &["EnergyImpact", "Wakeups", "SleepInhibit", "GpuEngine"],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::ProcessFacts,
    ),
    spec(
        ParityCapability::MacosFileSocketInventory,
        FeatureId::HandleEnumeration,
        &[
            FeatureId::HandleEnumeration,
            FeatureId::SocketInventory,
            FeatureId::FileLocksAudit,
        ],
        &["PID", "Name"],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::FileSocketQuery,
    ),
    spec(
        ParityCapability::StartupInventoryExtension,
        FeatureId::StartupItemControl,
        &[
            FeatureId::StartupItemControl,
            FeatureId::StartupImpactAssessment,
            FeatureId::ServiceTimerSchedule,
            FeatureId::ServiceRestartChurn,
        ],
        &["Name"],
        DiagnosticSeverity::Warning,
        ParityEvidenceKind::PolicyLedger,
    ),
    spec(
        ParityCapability::SystemEntryIntegration,
        FeatureId::SystemEntryIntegration,
        &[
            FeatureId::SystemEntryIntegration,
            FeatureId::StartupImpactAssessment,
        ],
        &[],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::SurfaceProjection,
    ),
    spec(
        ParityCapability::LongRangeHistoryPlayback,
        FeatureId::TimeTravelScrubber,
        &[
            FeatureId::TimeTravelScrubber,
            FeatureId::LeaderboardRankEvolution,
            FeatureId::MultiResolutionRingBuffer,
            FeatureId::GhostProcessesCapture,
            FeatureId::HistoryLttbDownsampling,
        ],
        &["CPU", "Memory"],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::Timeline,
    ),
    spec(
        ParityCapability::LocalReadOnlyMcp,
        FeatureId::LocalReadOnlyMcpServer,
        &[
            FeatureId::LocalReadOnlyMcpServer,
            FeatureId::MultiFormatExport,
            FeatureId::TimeTravelScrubber,
        ],
        &[],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::ProtocolTool,
    ),
    spec(
        ParityCapability::StructuredExport,
        FeatureId::MultiFormatExport,
        &[
            FeatureId::MultiFormatExport,
            FeatureId::HistoryChartImageExport,
            FeatureId::TraceDataStandardExport,
            FeatureId::EnterprisePrivacyRedaction,
        ],
        &[],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::ExportDocument,
    ),
    spec(
        ParityCapability::ResidentMonitor,
        FeatureId::ResidentMonitorSurface,
        &[
            FeatureId::ResidentMonitorSurface,
            FeatureId::PressureNativeAlertIntegration,
            FeatureId::GpuEngineUtilization,
            FeatureId::NpuTelemetry,
            FeatureId::NetworkRollingBandwidth,
        ],
        &[],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::SurfaceProjection,
    ),
    spec(
        ParityCapability::CustomDashboard,
        FeatureId::CustomDashboardPages,
        &[
            FeatureId::CustomDashboardPages,
            FeatureId::MultiResolutionRingBuffer,
            FeatureId::MultiFormatExport,
            FeatureId::NpuTelemetry,
            FeatureId::GpuEngineUtilization,
        ],
        &[],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::SurfaceProjection,
    ),
    spec(
        ParityCapability::BatchAndCompoundQuery,
        FeatureId::ProcessCompoundFilter,
        &[
            FeatureId::ProcessCompoundFilter,
            FeatureId::ProcessAffinityMask,
            FeatureId::ProcessFreezeThawControl,
            FeatureId::ProcessTreeKill,
            FeatureId::ProcessCustomLabel,
        ],
        &["PID", "Name"],
        DiagnosticSeverity::Warning,
        ParityEvidenceKind::ProcessFacts,
    ),
    spec(
        ParityCapability::ServiceStartupDangerActions,
        FeatureId::ServiceLifecycleControl,
        &[
            FeatureId::ServiceLifecycleControl,
            FeatureId::StartupItemControl,
            FeatureId::ServiceUnitFileDropIns,
            FeatureId::ServiceFailureDiagnosis,
            FeatureId::ServiceTimerSchedule,
        ],
        &[],
        DiagnosticSeverity::Critical,
        ParityEvidenceKind::PolicyLedger,
    ),
    spec(
        ParityCapability::ContainerSandboxInventory,
        FeatureId::SandboxEnvironmentDetection,
        &[
            FeatureId::SandboxEnvironmentDetection,
            FeatureId::LinuxNamespaceAudit,
            FeatureId::ServiceCgroupResourceLimits,
        ],
        &["PID", "Memory"],
        DiagnosticSeverity::Warning,
        ParityEvidenceKind::DiagnosticReport,
    ),
    spec(
        ParityCapability::LocalReadOnlyWeb,
        FeatureId::LocalReadOnlyWebDashboard,
        &[
            FeatureId::LocalReadOnlyWebDashboard,
            FeatureId::MultiFormatExport,
            FeatureId::TimeTravelScrubber,
        ],
        &[],
        DiagnosticSeverity::Info,
        ParityEvidenceKind::ProtocolTool,
    ),
];

const fn spec(
    capability: ParityCapability,
    primary_feature: FeatureId,
    features: &'static [FeatureId],
    columns: &'static [&'static str],
    severity: DiagnosticSeverity,
    evidence_kind: ParityEvidenceKind,
) -> ParityCapabilitySpec {
    ParityCapabilitySpec {
        capability,
        scene_token: primary_feature.id(),
        primary_feature,
        features,
        columns,
        severity,
        evidence_kind,
    }
}

/// Look up one capability's registry entry.
#[must_use]
pub const fn parity_capability_spec(capability: ParityCapability) -> ParityCapabilitySpec {
    match capability {
        ParityCapability::ProcessDeepInspection => PARITY_WORKBENCH[0],
        ParityCapability::OnDemandDiagnostics => PARITY_WORKBENCH[1],
        ParityCapability::FileOccupationAudit => PARITY_WORKBENCH[2],
        ParityCapability::PortConnectionBrowser => PARITY_WORKBENCH[3],
        ParityCapability::ResourceLeakHeuristic => PARITY_WORKBENCH[4],
        ParityCapability::ProcessAutomationPolicy => PARITY_WORKBENCH[5],
        ParityCapability::ProcessResourceBudget => PARITY_WORKBENCH[6],
        ParityCapability::AcceleratorAttribution => PARITY_WORKBENCH[7],
        ParityCapability::OptionalHardwareSensors => PARITY_WORKBENCH[8],
        ParityCapability::MacosEnergySensors => PARITY_WORKBENCH[9],
        ParityCapability::MacosFileSocketInventory => PARITY_WORKBENCH[10],
        ParityCapability::StartupInventoryExtension => PARITY_WORKBENCH[11],
        ParityCapability::SystemEntryIntegration => PARITY_WORKBENCH[12],
        ParityCapability::LongRangeHistoryPlayback => PARITY_WORKBENCH[13],
        ParityCapability::LocalReadOnlyMcp => PARITY_WORKBENCH[14],
        ParityCapability::StructuredExport => PARITY_WORKBENCH[15],
        ParityCapability::ResidentMonitor => PARITY_WORKBENCH[16],
        ParityCapability::CustomDashboard => PARITY_WORKBENCH[17],
        ParityCapability::BatchAndCompoundQuery => PARITY_WORKBENCH[18],
        ParityCapability::ServiceStartupDangerActions => PARITY_WORKBENCH[19],
        ParityCapability::ContainerSandboxInventory => PARITY_WORKBENCH[20],
        ParityCapability::LocalReadOnlyWeb => PARITY_WORKBENCH[21],
    }
}

/// Resolve a parity capability by its unique scene token.
#[must_use]
pub fn parity_capability_for_scene(scene_token: &str) -> Option<ParityCapabilitySpec> {
    PARITY_WORKBENCH
        .iter()
        .find(|spec| spec.scene_token == scene_token)
        .copied()
}

/// The primary roadmap feature owning a parity capability.
#[must_use]
pub const fn parity_primary_feature(capability: ParityCapability) -> FeatureId {
    parity_capability_spec(capability).primary_feature
}

/// Whether a column token is admitted by the shared column vocabulary.
#[must_use]
pub fn parity_column_is_registered(token: &str) -> bool {
    find_any(token).is_some()
}

#[cfg(test)]
#[path = "../tests/headless/ui_parity_workbench.rs"]
mod tests;
