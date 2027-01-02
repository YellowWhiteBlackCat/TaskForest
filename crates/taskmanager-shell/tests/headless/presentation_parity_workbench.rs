//! Shell presentation tests for the parity workbench projections.

use taskforest_contract::PlatformAxis;
use taskforest_core::core::DiagnosticEvidenceState;
use taskforest_core::core::DiagnosticSourceIdentity;
use taskmanager_application::i18n::{parity_capability_label, parity_domain_label};
use taskmanager_application::parity_workbench::{
    ParityCapability, ParityCapabilityProjection, ParityPlatformPosture,
};

use crate::presentation::parity_workbench::{
    parity_platform_matrix_rows, parity_projection_rows, parity_projection_summary,
};

#[test]
fn observed_projection_keeps_source_and_detail_rows() {
    let projection = ParityCapabilityProjection::observed(
        ParityCapability::ProcessDeepInspection,
        DiagnosticSourceIdentity::new("host-a", "procfs"),
    )
    .with_detail("bounded rows");
    let summary = parity_projection_summary(&projection);
    assert!(summary.contains(parity_capability_label(
        ParityCapability::ProcessDeepInspection
    )));
    assert!(summary.contains(parity_domain_label(
        ParityCapability::ProcessDeepInspection.domain()
    )));
    let rows = parity_projection_rows(&projection);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0], summary);
    assert_eq!(rows[1], "host-a · procfs");
    assert_eq!(rows[2], "bounded rows");
}

#[test]
fn unavailable_projection_never_fabricates_source_or_detail() {
    for state in [
        DiagnosticEvidenceState::MissingObservation,
        DiagnosticEvidenceState::PermissionDenied,
        DiagnosticEvidenceState::Unsupported,
        DiagnosticEvidenceState::ExternalBlocked,
    ] {
        let projection =
            ParityCapabilityProjection::unavailable(ParityCapability::PortConnectionBrowser, state)
                .with_detail("must not appear");
        let rows = parity_projection_rows(&projection);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0], parity_projection_summary(&projection));
        assert!(!rows[0].contains("must not appear"));
        assert!(!rows[0].contains("host-a"));
    }
}

#[test]
fn platform_matrix_renders_all_axes_and_typed_notes() {
    for capability in ParityCapability::ALL {
        let rows = parity_platform_matrix_rows(capability);
        assert_eq!(rows.len(), PlatformAxis::ALL.len());
        for axis in PlatformAxis::ALL {
            let posture = capability.platform_posture(axis);
            let row = rows
                .iter()
                .find(|row| row.starts_with(axis.id()))
                .expect("every platform axis is rendered");
            if let Some(note) = posture.note() {
                assert!(row.contains(note), "{row} must carry {note}");
            }
        }
    }
    let rows = parity_platform_matrix_rows(ParityCapability::OptionalHardwareSensors);
    assert!(
        rows.iter()
            .any(|row| row.starts_with("windows") && row.contains("signed optional-sensor ADR"))
    );
    assert_eq!(
        ParityCapability::OptionalHardwareSensors
            .platform_posture(PlatformAxis::Windows)
            .stable_code(),
        "external_blocked"
    );
    assert_eq!(
        ParityPlatformPosture::Unsupported("none").stable_code(),
        "unsupported"
    );
}
