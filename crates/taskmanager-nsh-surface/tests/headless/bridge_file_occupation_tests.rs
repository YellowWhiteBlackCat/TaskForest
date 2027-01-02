// test-intent: behavior
use super::{FileOccupationAction, Session};
use taskforest_contract::{CapabilityId, EventSequence, RequestId};
use taskforest_core::ProviderId;
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::file_occupation::{
    FileHandleObservation, FileLockInventory, FileOccupationScanStatus, FileOccupationScanSummary,
    FileOccupationSnapshot, OccupationHandle, OccupationPathScope, OccupationProcessIdentity,
    OccupationTargetKind, ProcessFileObservation,
};
use taskmanager_application::i18n::t;
use taskmanager_application::{
    CorrelatedFileOccupationEvent, FileOccupationEvent, ParityCapability, PlatformEventBatch,
    PlatformEventContext,
};

fn complete_snapshot() -> FileOccupationSnapshot {
    FileOccupationSnapshot {
        observed_at_ms: Some(1_000),
        processes: vec![ProcessFileObservation {
            identity: OccupationProcessIdentity::new(42, Some(7), Some("demo".to_owned())),
            mount: Default::default(),
            state: DiagnosticEvidenceState::Observed,
            handles: vec![FileHandleObservation {
                handle: OccupationHandle::FileDescriptor(3),
                state: DiagnosticEvidenceState::Observed,
                raw_target: Some("/tmp/taskforest-demo".to_owned()),
                normalized_path: Some("/tmp/taskforest-demo".to_owned()),
                ghost: false,
                kind: OccupationTargetKind::Path,
            }],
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
            handles_scanned: 1,
            ..Default::default()
        },
    }
}

fn correlated(snapshot: FileOccupationSnapshot) -> CorrelatedFileOccupationEvent {
    let context = PlatformEventContext {
        request_id: RequestId::new(1).expect("request id"),
        capability: CapabilityId::FILESYSTEM_FILE_OCCUPATION,
        provider: Some(ProviderId::borrowed("fixture.file-occupation")),
        sequence: EventSequence::new(1),
        observed_at_ms: 1_000,
    };
    CorrelatedFileOccupationEvent::new(context, FileOccupationEvent::Snapshot(snapshot))
}

#[test]
fn file_occupation_panel_stays_typed_before_any_scan() {
    let mut session = Session::demo();
    session.open_file_occupation();
    let view = session
        .view_model()
        .file_occupation
        .expect("file occupation panel is open");
    assert_eq!(view.status, t("file_occupation.no_scan"));
    assert!(!view.available);
    assert!(view.summary.is_none());
    assert!(view.matches.is_empty());
    assert!(!view.path_ready);
    session.file_occupation_action(FileOccupationAction::Scan);
    let view = session
        .view_model()
        .file_occupation
        .expect("panel remains open");
    assert!(view.matches.is_empty());
    assert!(view.failures.is_empty());
}

#[test]
fn observed_snapshot_projects_matches_ghost_audit_and_workbench_state() {
    let mut session = Session::demo();
    session.open_file_occupation();
    session.set_file_occupation_path("/tmp/taskforest-demo".to_owned());
    let mut batch = PlatformEventBatch::default();
    batch
        .file_occupation_events
        .push(correlated(complete_snapshot()));
    let _ = session.shell.apply_platform_batch(batch);

    let view = session
        .view_model()
        .file_occupation
        .expect("file occupation panel is open");
    assert!(view.summary.is_some());
    assert_eq!(view.matches.len(), 1);
    assert!(view.matches[0].contains("demo"));
    assert!(view.matches[0].contains("/tmp/taskforest-demo"));
    assert!(view.failures.is_empty());
    assert!(!view.no_match);

    session.open_workbench();
    session.workbench_action(super::super::workbench::WorkbenchAction::Select(
        ParityCapability::FileOccupationAudit,
    ));
    let workbench = session
        .view_model()
        .workbench
        .expect("workbench panel is open");
    let selected = workbench.selected_capability().expect("selected");
    assert!(selected.rows.len() >= 2);
    assert!(
        selected
            .rows
            .iter()
            .any(|row| row.contains("fixture.file-occupation"))
    );

    session.open_file_occupation();
    session.file_occupation_action(FileOccupationAction::SetScope(
        OccupationPathScope::DirectorySubtree,
    ));
    session.file_occupation_action(FileOccupationAction::ToggleGhosts);
    session.file_occupation_action(FileOccupationAction::GhostAudit);
    let view = session.view_model().file_occupation.expect("panel is open");
    assert_eq!(view.mode, super::FileOccupationMode::Ghosts);
    assert!(!view.include_ghosts);
}

#[test]
fn partial_snapshot_keeps_failures_and_never_claims_a_confirmed_no_match() {
    let mut session = Session::demo();
    session.open_file_occupation();
    session.set_file_occupation_path("/tmp/missing".to_owned());
    let mut snapshot = complete_snapshot();
    snapshot.processes[0].state = DiagnosticEvidenceState::PermissionDenied;
    snapshot.processes[0].handles.clear();
    let mut batch = PlatformEventBatch::default();
    batch.file_occupation_events.push(correlated(snapshot));
    let _ = session.shell.apply_platform_batch(batch);

    let view = session.view_model().file_occupation.expect("panel is open");
    assert!(view.matches.is_empty());
    assert!(!view.no_match);
    assert!(!view.failures.is_empty());
    assert!(view.summary.is_some());

    session.open_workbench();
    let workbench = session.view_model().workbench.expect("workbench");
    let selected = workbench
        .capabilities
        .iter()
        .find(|row| row.capability == ParityCapability::FileOccupationAudit)
        .expect("row");
    // Permission-denied snapshot projects typed unavailable, not observed.
    assert_eq!(selected.rows.len(), 1);
}
