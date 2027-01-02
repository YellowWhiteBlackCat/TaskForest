//! Shell presentation tests for the DIAG-0903 file-occupation projection.

use taskforest_core::ProviderId;
use taskforest_core::core::DiagnosticEvidenceState;
use taskforest_core::core::file_occupation::{
    FileHandleObservation, FileLockInventory, FileOccupationScanStatus, FileOccupationScanSummary,
    FileOccupationSnapshot, OccupationHandle, OccupationPathScope, OccupationProcessIdentity,
    OccupationTargetKind, ProcessFileObservation,
};
use taskmanager_application::i18n::{
    diagnostic_evidence_state_label, file_occupation_availability_label, t,
};
use taskmanager_application::parity_workbench::{ParityCapability, ParityCapabilityProjection};

use crate::presentation::file_occupation::{
    file_occupation_parity_projection, file_occupation_presentation,
};

fn observed_snapshot(
    ghost: bool,
    process_state: DiagnosticEvidenceState,
) -> FileOccupationSnapshot {
    FileOccupationSnapshot {
        observed_at_ms: Some(1_000),
        processes: vec![ProcessFileObservation {
            identity: OccupationProcessIdentity::new(42, Some(7), Some("demo".to_owned())),
            mount: Default::default(),
            state: process_state,
            handles: if process_state.is_observed() {
                vec![FileHandleObservation {
                    handle: OccupationHandle::FileDescriptor(3),
                    state: DiagnosticEvidenceState::Observed,
                    raw_target: Some(if ghost {
                        "/tmp/demo.log (deleted)".to_owned()
                    } else {
                        "/tmp/demo.log".to_owned()
                    }),
                    normalized_path: Some("/tmp/demo.log".to_owned()),
                    ghost,
                    kind: OccupationTargetKind::Path,
                }]
            } else {
                Vec::new()
            },
            omitted_handles: 0,
        }],
        locks: FileLockInventory {
            state: DiagnosticEvidenceState::Observed,
            entries: Vec::new(),
        },
        scan: FileOccupationScanSummary {
            performed: true,
            root_state: DiagnosticEvidenceState::Observed,
            status: FileOccupationScanStatus::Complete,
            processes_scanned: 1,
            handles_scanned: usize::from(process_state.is_observed()),
            ..FileOccupationScanSummary::default()
        },
    }
}

#[test]
fn observed_match_projects_typed_summary_rows_and_scan_bounds() {
    let snapshot = observed_snapshot(true, DiagnosticEvidenceState::Observed);
    let result = snapshot.lookup_path("/tmp/demo.log", OccupationPathScope::Exact, 10);
    assert!(result.evidence.is_observed());
    assert_eq!(
        result.availability,
        taskforest_core::core::file_occupation::FileOccupationQueryAvailability::Complete
    );
    let presentation = file_occupation_presentation(&snapshot, &result);
    assert!(
        presentation
            .summary
            .contains(file_occupation_availability_label(result.availability))
    );
    assert!(
        presentation
            .summary
            .contains(diagnostic_evidence_state_label(result.evidence))
    );
    assert_eq!(presentation.matches.len(), 1);
    let row = &presentation.matches[0];
    assert!(row.contains("demo"));
    assert!(row.contains("42"));
    assert!(row.contains("/tmp/demo.log"));
    assert!(row.contains(t("file_occupation.ghost_suffix")));
    assert!(row.contains(t("file_occupation.fd_handle").replace("{fd}", "3").as_str()));
    assert!(presentation.failures.is_empty());
    assert!(!presentation.no_match);
    assert_eq!(presentation.scan.len(), 1);
    assert!(presentation.scan[0].contains("1"));

    let projection =
        file_occupation_parity_projection(&snapshot, Some(&ProviderId::borrowed("fixture.proc")));
    assert_eq!(projection.capability, ParityCapability::FileOccupationAudit);
    assert!(projection.is_observed());
    assert_eq!(
        projection
            .source
            .as_ref()
            .map(|source| source.collector.as_str()),
        Some("fixture.proc")
    );
    assert!(
        projection
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("1"))
    );
}

#[test]
fn complete_observed_no_match_is_the_only_confirmed_no_match() {
    let snapshot = observed_snapshot(false, DiagnosticEvidenceState::Observed);
    let absent = snapshot.lookup_path("/tmp/absent", OccupationPathScope::Exact, 10);
    let presentation = file_occupation_presentation(&snapshot, &absent);
    assert!(presentation.matches.is_empty());
    assert!(presentation.failures.is_empty());
    assert!(presentation.no_match);

    let partial = observed_snapshot(false, DiagnosticEvidenceState::PermissionDenied);
    let unobserved = partial.lookup_path("/tmp/demo.log", OccupationPathScope::Exact, 10);
    let presentation = file_occupation_presentation(&partial, &unobserved);
    assert!(
        !presentation.no_match,
        "an unobserved process is not a no-match"
    );
    assert!(!presentation.failures.is_empty());
    assert!(
        presentation.failures[0].contains(diagnostic_evidence_state_label(
            DiagnosticEvidenceState::PermissionDenied
        ))
    );
    let projection =
        file_occupation_parity_projection(&partial, Some(&ProviderId::borrowed("fixture.proc")));
    assert_eq!(
        projection,
        ParityCapabilityProjection::unavailable(
            ParityCapability::FileOccupationAudit,
            DiagnosticEvidenceState::PermissionDenied,
        )
    );
}
