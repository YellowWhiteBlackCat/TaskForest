//! Diagnostic-workbench registry: one FeatureId, scene token, severity and
//! evidence kind per capability.

use std::collections::BTreeSet;

use taskmanager_application::diagnostic_workbench::{
    DiagnosticCapability, DiagnosticEvidenceKind, DiagnosticSeverity,
};

use super::{
    DIAGNOSTIC_WORKBENCH, diagnostic_capability_for_scene, diagnostic_capability_spec,
    diagnostic_feature,
};
use crate::feature_coverage::FeatureId;

#[test]
fn every_capability_has_exactly_one_registry_entry() {
    assert_eq!(DIAGNOSTIC_WORKBENCH.len(), DiagnosticCapability::ALL.len());
    assert_eq!(
        DIAGNOSTIC_WORKBENCH
            .iter()
            .map(|spec| spec.capability)
            .collect::<Vec<_>>(),
        DiagnosticCapability::ALL.to_vec()
    );

    let mut features = BTreeSet::new();
    let mut scenes = BTreeSet::new();
    let mut capabilities = BTreeSet::new();
    for spec in DIAGNOSTIC_WORKBENCH {
        assert!(capabilities.insert(spec.capability));
        assert!(features.insert(spec.feature));
        assert!(scenes.insert(spec.scene_token));
        assert!(
            FeatureId::ALL.contains(&spec.feature),
            "{} must be a registered FeatureId",
            spec.scene_token
        );
        assert_eq!(
            spec.scene_token,
            spec.feature.id(),
            "the diagnostic scene token and feature id share one parity route"
        );
        assert_eq!(
            diagnostic_capability_spec(spec.capability),
            spec,
            "the exhaustive lookup matches the registry row"
        );
        assert_eq!(diagnostic_feature(spec.capability), spec.feature);
        assert_eq!(
            diagnostic_capability_for_scene(spec.scene_token),
            Some(spec),
            "scene lookup must round-trip"
        );
    }
    assert!(diagnostic_capability_for_scene("diagnostics.unknown").is_none());
}

#[test]
fn registry_registers_severity_and_evidence_type_for_every_capability() {
    for capability in DiagnosticCapability::ALL {
        let spec = diagnostic_capability_spec(capability);
        assert!(DiagnosticSeverity::ALL.contains(&spec.severity));
        assert!(DiagnosticEvidenceKind::ALL.contains(&spec.evidence_kind));
    }
    assert_eq!(
        diagnostic_capability_spec(DiagnosticCapability::SnapshotDiff).evidence_kind,
        DiagnosticEvidenceKind::SnapshotDelta
    );
    assert_eq!(
        diagnostic_capability_spec(DiagnosticCapability::TraceExport).evidence_kind,
        DiagnosticEvidenceKind::StandardTrace
    );
    assert_eq!(
        diagnostic_capability_spec(DiagnosticCapability::ProcessAncestorLineage).evidence_kind,
        DiagnosticEvidenceKind::AncestorTimeline
    );
    assert_eq!(
        diagnostic_capability_spec(DiagnosticCapability::ServiceDependencyGraph).evidence_kind,
        DiagnosticEvidenceKind::DependencyGraph
    );
    assert_eq!(
        diagnostic_capability_spec(DiagnosticCapability::StartupCriticalChain).evidence_kind,
        DiagnosticEvidenceKind::StartupChain
    );
    assert_eq!(
        diagnostic_capability_spec(DiagnosticCapability::SmartHealthTrend).evidence_kind,
        DiagnosticEvidenceKind::SmartTrend
    );
    assert_eq!(
        diagnostic_capability_spec(DiagnosticCapability::ThermalCorrelation).evidence_kind,
        DiagnosticEvidenceKind::ThermalCorrelation
    );
    assert_eq!(
        diagnostic_capability_spec(DiagnosticCapability::RedactionExport).evidence_kind,
        DiagnosticEvidenceKind::RedactionManifest
    );
    assert_eq!(
        diagnostic_capability_spec(DiagnosticCapability::RedactionExport).severity,
        DiagnosticSeverity::Critical
    );
    assert_eq!(
        diagnostic_capability_spec(DiagnosticCapability::SnapshotDiff).severity,
        DiagnosticSeverity::Info
    );
}
