//! Reducer and session behavior for non-blocking snapshot-diff export.

use std::collections::VecDeque;
use std::sync::Arc;

use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::core::snapshot_diff::{SnapshotDiffDocument, SystemSnapshotDiff};

use super::*;

#[derive(Debug, Default)]
struct FakePort {
    submitted: Vec<SnapshotDiffExportRequest>,
    completions: VecDeque<SnapshotDiffExportCompletion>,
}

impl SnapshotDiffExportPort for FakePort {
    fn try_submit(
        &mut self,
        request: SnapshotDiffExportRequest,
    ) -> Result<(), SnapshotDiffExportError> {
        self.submitted.push(request);
        Ok(())
    }

    fn drain(&mut self) -> Vec<SnapshotDiffExportCompletion> {
        self.completions.drain(..).collect()
    }
}

fn document() -> SnapshotDiffDocument {
    SnapshotDiffDocument::from_diff(SystemSnapshotDiff {
        base_source: DiagnosticSourceIdentity::new("host-a", "application-test"),
        target_source: DiagnosticSourceIdentity::new("host-a", "application-test"),
        base_timestamp_ms: 1_000,
        target_timestamp_ms: 2_000,
        cross_host: false,
        added_processes: 0,
        removed_processes: 0,
        changed_processes: 0,
        identity_changed_processes: 0,
        process_rows: Vec::new(),
        added_services: 0,
        removed_services: 0,
        changed_services: 0,
        service_rows: Vec::new(),
        resources: Vec::new(),
        groups: Vec::new(),
        truncated: false,
    })
}

fn payload(label: &str) -> SnapshotDiffExportPayload {
    SnapshotDiffExportPayload::new(
        document(),
        SnapshotDiffExportTarget::current_directory(label),
    )
}

#[test]
fn queued_running_ready_lifecycle_is_correlated() {
    let mut controller = SnapshotDiffExportController::new();
    let request = controller.begin(payload("diff")).expect("request");
    assert!(matches!(
        controller.state(),
        SnapshotDiffExportState::Queued(_)
    ));
    assert_eq!(
        controller.mark_running(request.id()),
        SnapshotDiffExportDisposition::Applied
    );
    assert!(matches!(
        controller.state(),
        SnapshotDiffExportState::Running(_)
    ));
    assert_eq!(
        controller.complete(SnapshotDiffExportCompletion {
            request: request.id(),
            outcome: SnapshotDiffExportOutcome::Ready {
                path: Arc::from("diff.json"),
            },
        }),
        SnapshotDiffExportDisposition::Applied
    );
    assert!(matches!(
        controller.state(),
        SnapshotDiffExportState::Ready { path, .. } if path.as_ref() == "diff.json"
    ));
}

#[test]
fn active_request_rejects_reentry_and_submission_failure_is_terminal() {
    let mut controller = SnapshotDiffExportController::new();
    let request = controller.begin(payload("one")).expect("request");
    assert!(matches!(
        controller.begin(payload("two")),
        Err(SnapshotDiffExportStartError::Busy(id)) if id == request.id()
    ));
    let error = SnapshotDiffExportError::new(SnapshotDiffExportErrorKind::Backpressure, "full");
    assert_eq!(
        controller.fail_submission(request.id(), error.clone()),
        SnapshotDiffExportDisposition::Applied
    );
    assert!(matches!(
        controller.state(),
        SnapshotDiffExportState::Failed { error: actual, .. } if actual == &error
    ));
}

#[test]
fn targets_keep_portable_stems_distinct_from_explicit_paths() {
    assert!(SnapshotDiffExportTarget::current_directory("diff").is_valid());
    for stem in ["", ".", "..", "nested/diff", r"nested\diff", "NUL"] {
        assert!(!SnapshotDiffExportTarget::current_directory(stem).is_valid());
    }
    assert!(SnapshotDiffExportTarget::file_path("../explicit/diff.json").is_valid());
    assert!(!SnapshotDiffExportTarget::file_path("").is_valid());
}

#[test]
fn session_submission_rejection_and_drain_use_one_reducer() {
    let mut session = SnapshotDiffExportSession::new(FakePort::default());
    let error = session
        .submit(SnapshotDiffExportPayload::new(
            document(),
            SnapshotDiffExportTarget::current_directory("../escape"),
        ))
        .expect_err("invalid target");
    assert!(matches!(
        error,
        SnapshotDiffExportSubmitError::Rejected(error)
            if error.kind() == SnapshotDiffExportErrorKind::Inspect
    ));
    assert!(matches!(session.state(), SnapshotDiffExportState::Closed));
    assert!(session.port.submitted.is_empty());

    let id = session.submit(payload("diff")).expect("accepted");
    assert!(matches!(
        session.state(),
        SnapshotDiffExportState::Running(_)
    ));
    assert!(matches!(
        session.submit(payload("busy")),
        Err(SnapshotDiffExportSubmitError::Busy(busy)) if busy == id
    ));
    session
        .port
        .completions
        .push_back(SnapshotDiffExportCompletion {
            request: id,
            outcome: SnapshotDiffExportOutcome::Ready {
                path: Arc::from("diff.json"),
            },
        });
    assert_eq!(session.drain(), 1);
    assert!(matches!(
        session.state(),
        SnapshotDiffExportState::Ready { .. }
    ));
}

#[test]
fn close_makes_late_completion_inert_and_next_request_wins() {
    let mut controller = SnapshotDiffExportController::new();
    let first = controller.begin(payload("one")).expect("first");
    let _ = controller.mark_running(first.id());
    controller.close();
    assert_eq!(
        controller.complete(SnapshotDiffExportCompletion {
            request: first.id(),
            outcome: SnapshotDiffExportOutcome::Ready {
                path: Arc::from("late"),
            },
        }),
        SnapshotDiffExportDisposition::LateIgnored
    );
    let second = controller.begin(payload("two")).expect("second");
    assert!(second.id() > first.id());
}

#[test]
fn duplicate_terminal_cannot_replace_first_terminal() {
    let mut controller = SnapshotDiffExportController::new();
    let request = controller.begin(payload("one")).expect("request");
    let _ = controller.mark_running(request.id());
    assert_eq!(
        controller.complete(SnapshotDiffExportCompletion {
            request: request.id(),
            outcome: SnapshotDiffExportOutcome::Ready {
                path: Arc::from("first"),
            },
        }),
        SnapshotDiffExportDisposition::Applied
    );
    assert_eq!(
        controller.complete(SnapshotDiffExportCompletion {
            request: request.id(),
            outcome: SnapshotDiffExportOutcome::Failed(SnapshotDiffExportError::new(
                SnapshotDiffExportErrorKind::Commit,
                "second",
            )),
        }),
        SnapshotDiffExportDisposition::DuplicateIgnored
    );
    assert!(matches!(
        controller.state(),
        SnapshotDiffExportState::Ready { .. }
    ));
}
