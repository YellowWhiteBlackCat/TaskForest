//! Competitive-parity workbench registry tests (UIFRAME-161).

use std::collections::BTreeSet;

use taskforest_contract::PlatformAxis;
use taskmanager_application::diagnostic_workbench::DiagnosticSeverity;
use taskmanager_application::parity_workbench::{
    ParityCapability, ParityEvidenceKind, ParityPlatformPosture,
};

use super::{
    PARITY_WORKBENCH, parity_capability_for_scene, parity_capability_spec,
    parity_column_is_registered, parity_primary_feature,
};
use crate::feature_coverage::FeatureId;

#[test]
fn every_capability_has_exactly_one_registry_entry() {
    assert_eq!(PARITY_WORKBENCH.len(), ParityCapability::ALL.len());
    assert_eq!(
        PARITY_WORKBENCH
            .iter()
            .map(|spec| spec.capability)
            .collect::<Vec<_>>(),
        ParityCapability::ALL.to_vec()
    );

    let mut scenes = BTreeSet::new();
    let mut primaries = BTreeSet::new();
    let mut capabilities = BTreeSet::new();
    for spec in PARITY_WORKBENCH {
        assert!(capabilities.insert(spec.capability));
        assert!(scenes.insert(spec.scene_token));
        assert!(primaries.insert(spec.primary_feature));
        assert!(
            FeatureId::ALL.contains(&spec.primary_feature),
            "{} must name a registered FeatureId",
            spec.scene_token
        );
        assert_eq!(spec.features.first(), Some(&spec.primary_feature));
        assert!(!spec.features.is_empty());
        for feature in spec.features {
            assert!(
                FeatureId::ALL.contains(feature),
                "{} references an unregistered feature",
                spec.scene_token
            );
        }
        let mut unique_features = spec.features.to_vec();
        unique_features.sort_unstable();
        unique_features.dedup();
        assert_eq!(unique_features.len(), spec.features.len());
        assert_eq!(spec.scene_token, spec.primary_feature.id());
        assert_eq!(
            parity_capability_spec(spec.capability),
            spec,
            "the exhaustive lookup matches the registry row"
        );
        assert_eq!(
            parity_primary_feature(spec.capability),
            spec.primary_feature
        );
        assert_eq!(
            parity_capability_for_scene(spec.scene_token),
            Some(spec),
            "scene lookup must round-trip"
        );
        assert!(DiagnosticSeverity::ALL.contains(&spec.severity));
        assert!(ParityEvidenceKind::ALL.contains(&spec.evidence_kind));
        for column in spec.columns {
            assert!(
                parity_column_is_registered(column),
                "{} references an unregistered column {column}",
                spec.scene_token
            );
        }
    }
    assert!(parity_capability_for_scene("process.unknown").is_none());
}

#[test]
fn every_capability_declares_a_typed_platform_posture_for_all_three_platforms() {
    for capability in ParityCapability::ALL {
        for axis in PlatformAxis::ALL {
            let posture = capability.platform_posture(axis);
            match posture {
                ParityPlatformPosture::Native | ParityPlatformPosture::Projection => {
                    assert_eq!(posture.note(), None);
                }
                ParityPlatformPosture::Partial(reason)
                | ParityPlatformPosture::Unsupported(reason)
                | ParityPlatformPosture::ExternalBlocked(reason) => {
                    assert!(!reason.is_empty());
                    assert_eq!(posture.note(), Some(reason));
                }
            }
        }
    }
}

#[test]
fn parity_registry_covers_all_0_9_parity_features() {
    let covered: BTreeSet<FeatureId> = PARITY_WORKBENCH
        .iter()
        .flat_map(|spec| spec.features.iter().copied())
        .collect();
    for feature in [
        FeatureId::ProcessAutomationPolicy,
        FeatureId::SystemEntryIntegration,
        FeatureId::ResidentMonitorSurface,
        FeatureId::CustomDashboardPages,
        FeatureId::LocalReadOnlyMcpServer,
        FeatureId::LocalReadOnlyWebDashboard,
    ] {
        assert!(
            covered.contains(&feature),
            "{} must be covered",
            feature.id()
        );
    }
}
