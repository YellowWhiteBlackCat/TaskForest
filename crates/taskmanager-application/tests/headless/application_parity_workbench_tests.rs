//! Shared parity-workbench vocabulary tests (UIFRAME-161).

use std::collections::BTreeSet;

use taskforest_contract::PlatformAxis;
use taskforest_core::core::DiagnosticEvidenceState;
use taskforest_core::core::DiagnosticSourceIdentity;

use crate::i18n::{
    parity_capability_label, parity_domain_label, parity_evidence_kind_label,
    parity_platform_posture_label,
};
use crate::parity_workbench::{
    ParityCapability, ParityCapabilityProjection, ParityDomain, ParityEvidenceKind,
    ParityPlatformPosture,
};

#[test]
fn every_capability_has_unique_code_key_and_domain() {
    let codes: BTreeSet<&str> = ParityCapability::ALL
        .iter()
        .map(|capability| capability.stable_code())
        .collect();
    let keys: BTreeSet<&str> = ParityCapability::ALL
        .iter()
        .map(|capability| capability.i18n_key())
        .collect();
    let labels: BTreeSet<&str> = ParityCapability::ALL
        .iter()
        .map(|capability| parity_capability_label(*capability))
        .collect();
    assert_eq!(codes.len(), ParityCapability::ALL.len());
    assert_eq!(keys.len(), ParityCapability::ALL.len());
    assert_eq!(labels.len(), ParityCapability::ALL.len());
    for capability in ParityCapability::ALL {
        assert!(ParityDomain::ALL.contains(&capability.domain()));
        assert!(!parity_capability_label(capability).is_empty());
    }
}

#[test]
fn domains_and_evidence_kinds_are_unique_and_localized() {
    let domain_codes: BTreeSet<&str> = ParityDomain::ALL
        .iter()
        .map(|domain| domain.stable_code())
        .collect();
    let domain_keys: BTreeSet<&str> = ParityDomain::ALL
        .iter()
        .map(|domain| domain.i18n_key())
        .collect();
    assert_eq!(domain_codes.len(), ParityDomain::ALL.len());
    assert_eq!(domain_keys.len(), ParityDomain::ALL.len());
    for domain in ParityDomain::ALL {
        assert!(!parity_domain_label(domain).is_empty());
    }
    let evidence_codes: BTreeSet<&str> = ParityEvidenceKind::ALL
        .iter()
        .map(|kind| kind.stable_code())
        .collect();
    let evidence_keys: BTreeSet<&str> = ParityEvidenceKind::ALL
        .iter()
        .map(|kind| kind.i18n_key())
        .collect();
    assert_eq!(evidence_codes.len(), ParityEvidenceKind::ALL.len());
    assert_eq!(evidence_keys.len(), ParityEvidenceKind::ALL.len());
    for kind in ParityEvidenceKind::ALL {
        assert!(!parity_evidence_kind_label(kind).is_empty());
    }
}

#[test]
fn every_capability_declares_three_typed_platform_postures() {
    for capability in ParityCapability::ALL {
        for axis in PlatformAxis::ALL {
            let posture = capability.platform_posture(axis);
            assert!(matches!(
                posture,
                ParityPlatformPosture::Native
                    | ParityPlatformPosture::Projection
                    | ParityPlatformPosture::Partial(_)
                    | ParityPlatformPosture::Unsupported(_)
                    | ParityPlatformPosture::ExternalBlocked(_)
            ));
            assert!(!posture.stable_code().is_empty());
            assert!(!parity_platform_posture_label(posture).is_empty());
            match posture {
                ParityPlatformPosture::Native | ParityPlatformPosture::Projection => {
                    assert_eq!(posture.note(), None);
                }
                ParityPlatformPosture::Partial(reason)
                | ParityPlatformPosture::Unsupported(reason)
                | ParityPlatformPosture::ExternalBlocked(reason) => {
                    assert!(
                        !reason.is_empty(),
                        "{} on {}",
                        capability.stable_code(),
                        axis
                    );
                    assert_eq!(posture.note(), Some(reason));
                }
            }
        }
    }
}

#[test]
fn posture_labels_are_unique_and_honest() {
    let native = ParityPlatformPosture::Native;
    let projection = ParityPlatformPosture::Projection;
    let partial = ParityPlatformPosture::Partial("bounded");
    let unsupported = ParityPlatformPosture::Unsupported("no platform source");
    let blocked = ParityPlatformPosture::ExternalBlocked("needs hardware");
    let postures = [native, projection, partial, unsupported, blocked];
    let codes: BTreeSet<&str> = postures
        .iter()
        .map(|posture| posture.stable_code())
        .collect();
    let keys: BTreeSet<&str> = postures.iter().map(|posture| posture.i18n_key()).collect();
    assert_eq!(codes.len(), postures.len());
    assert_eq!(keys.len(), postures.len());

    assert_eq!(
        ParityCapability::OptionalHardwareSensors.platform_posture(PlatformAxis::Windows),
        ParityPlatformPosture::ExternalBlocked(
            "signed optional-sensor ADR, driver boundary and hardware receipt"
        )
    );
    assert_eq!(
        ParityCapability::ProcessResourceBudget.platform_posture(PlatformAxis::Macos),
        ParityPlatformPosture::Unsupported(
            "macOS has no per-process hard quota primitive in the 0.9 scope"
        )
    );
    assert_eq!(
        ParityCapability::LocalReadOnlyMcp.platform_posture(PlatformAxis::Linux),
        ParityPlatformPosture::Projection
    );
}

#[test]
fn unavailable_projections_never_fabricate_source_or_detail() {
    for state in [
        DiagnosticEvidenceState::MissingObservation,
        DiagnosticEvidenceState::PermissionDenied,
        DiagnosticEvidenceState::Unsupported,
        DiagnosticEvidenceState::ExternalBlocked,
    ] {
        let projection =
            ParityCapabilityProjection::unavailable(ParityCapability::PortConnectionBrowser, state)
                .with_detail("must not leak into unavailable state");
        assert_eq!(projection.state, state);
        assert!(!projection.is_observed());
        assert_eq!(projection.source, None);
        assert_eq!(projection.detail, None);
    }
    let observed = ParityCapabilityProjection::observed(
        ParityCapability::ProcessDeepInspection,
        DiagnosticSourceIdentity::new("host-a", "procfs"),
    )
    .with_detail("bounded observation");
    assert!(observed.is_observed());
    assert_eq!(observed.detail.as_deref(), Some("bounded observation"));
    assert!(observed.source.is_some());
}
