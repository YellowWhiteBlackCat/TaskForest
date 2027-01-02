//! Diagnostic-workbench registry (UIFRAME-157).
//!
//! Every 0.8.0 diagnostic capability has one entry binding the application's
//! shared [`DiagnosticCapability`] to the roadmap `FeatureId` it delivers, a
//! unique scene/evidence token, its default severity and the evidence kind a
//! surface renders. The application owns the projection and localized labels;
//! this registry owns the parity binding so a new diagnostic surface cannot
//! enter either NSH or TUI without a tracked feature cell and evidence route.

use taskmanager_application::diagnostic_workbench::{
    DiagnosticCapability, DiagnosticEvidenceKind, DiagnosticSeverity,
};

use crate::feature_coverage::FeatureId;

/// One diagnostic capability registered with the parity feature matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiagnosticCapabilitySpec {
    pub capability: DiagnosticCapability,
    pub feature: FeatureId,
    /// Stable scene/evidence token shared by NSH and TUI.
    pub scene_token: &'static str,
    pub severity: DiagnosticSeverity,
    pub evidence_kind: DiagnosticEvidenceKind,
}

/// The one registry of every diagnostic-workbench capability, in canonical
/// order.
pub const DIAGNOSTIC_WORKBENCH: [DiagnosticCapabilitySpec; 8] = [
    spec(
        DiagnosticCapability::SnapshotDiff,
        FeatureId::SystemSnapshotDiff,
        "history.snapshot-diff",
        DiagnosticSeverity::Info,
        DiagnosticEvidenceKind::SnapshotDelta,
    ),
    spec(
        DiagnosticCapability::TraceExport,
        FeatureId::TraceDataStandardExport,
        "tracing.standard-export",
        DiagnosticSeverity::Info,
        DiagnosticEvidenceKind::StandardTrace,
    ),
    spec(
        DiagnosticCapability::ProcessAncestorLineage,
        FeatureId::ProcessAncestorLineage,
        "process.ancestor-lineage",
        DiagnosticSeverity::Info,
        DiagnosticEvidenceKind::AncestorTimeline,
    ),
    spec(
        DiagnosticCapability::ServiceDependencyGraph,
        FeatureId::SystemdDependencyDag,
        "services.dependency-dag",
        DiagnosticSeverity::Warning,
        DiagnosticEvidenceKind::DependencyGraph,
    ),
    spec(
        DiagnosticCapability::StartupCriticalChain,
        FeatureId::StartupImpactAssessment,
        "startup.impact-assessment",
        DiagnosticSeverity::Warning,
        DiagnosticEvidenceKind::StartupChain,
    ),
    spec(
        DiagnosticCapability::SmartHealthTrend,
        FeatureId::DiskSmartHealth,
        "storage.smart-health",
        DiagnosticSeverity::Warning,
        DiagnosticEvidenceKind::SmartTrend,
    ),
    spec(
        DiagnosticCapability::ThermalCorrelation,
        FeatureId::ThermalZoneSensors,
        "power.thermal-zones",
        DiagnosticSeverity::Warning,
        DiagnosticEvidenceKind::ThermalCorrelation,
    ),
    spec(
        DiagnosticCapability::RedactionExport,
        FeatureId::EnterprisePrivacyRedaction,
        "history.enterprise-privacy-redaction",
        DiagnosticSeverity::Critical,
        DiagnosticEvidenceKind::RedactionManifest,
    ),
];

const fn spec(
    capability: DiagnosticCapability,
    feature: FeatureId,
    scene_token: &'static str,
    severity: DiagnosticSeverity,
    evidence_kind: DiagnosticEvidenceKind,
) -> DiagnosticCapabilitySpec {
    DiagnosticCapabilitySpec {
        capability,
        feature,
        scene_token,
        severity,
        evidence_kind,
    }
}

/// Look up one capability's registry entry.
#[must_use]
pub const fn diagnostic_capability_spec(
    capability: DiagnosticCapability,
) -> DiagnosticCapabilitySpec {
    match capability {
        DiagnosticCapability::SnapshotDiff => DIAGNOSTIC_WORKBENCH[0],
        DiagnosticCapability::TraceExport => DIAGNOSTIC_WORKBENCH[1],
        DiagnosticCapability::ProcessAncestorLineage => DIAGNOSTIC_WORKBENCH[2],
        DiagnosticCapability::ServiceDependencyGraph => DIAGNOSTIC_WORKBENCH[3],
        DiagnosticCapability::StartupCriticalChain => DIAGNOSTIC_WORKBENCH[4],
        DiagnosticCapability::SmartHealthTrend => DIAGNOSTIC_WORKBENCH[5],
        DiagnosticCapability::ThermalCorrelation => DIAGNOSTIC_WORKBENCH[6],
        DiagnosticCapability::RedactionExport => DIAGNOSTIC_WORKBENCH[7],
    }
}

/// Resolve a diagnostic capability by its unique scene token.
#[must_use]
pub fn diagnostic_capability_for_scene(scene_token: &str) -> Option<DiagnosticCapabilitySpec> {
    DIAGNOSTIC_WORKBENCH
        .iter()
        .find(|spec| spec.scene_token == scene_token)
        .copied()
}

/// The roadmap feature that owns a diagnostic capability.
#[must_use]
pub const fn diagnostic_feature(capability: DiagnosticCapability) -> FeatureId {
    diagnostic_capability_spec(capability).feature
}

#[cfg(test)]
#[path = "../tests/headless/ui_diagnostic_workbench.rs"]
mod tests;
