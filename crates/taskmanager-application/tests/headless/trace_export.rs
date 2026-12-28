use std::collections::VecDeque;
use std::sync::Arc;

use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::{ProcessItem, SystemSnapshot};

use super::*;
use crate::snapshot_diff::{SnapshotDiffController, SnapshotDiffObservation};

#[derive(Debug, Default)]
struct FakePort {
    submitted: Vec<TraceExportRequest>,
    completions: VecDeque<TraceExportCompletion>,
}

impl TraceExportPort for FakePort {
    fn try_submit(&mut self, request: TraceExportRequest) -> Result<(), TraceExportError> {
        self.submitted.push(request);
        Ok(())
    }

    fn drain(&mut self) -> Vec<TraceExportCompletion> {
        self.completions.drain(..).collect()
    }
}

fn payload(label: &str) -> TraceExportPayload {
    TraceExportPayload::new(
        DiagnosticSourceIdentity::new("host", "application-test"),
        Arc::<[TraceExportSample]>::from([]),
        TraceExportTarget::current_directory(label),
    )
}

#[test]
fn queued_running_ready_lifecycle_is_correlated() {
    let mut controller = TraceExportController::new();
    let request = controller.begin(payload("trace")).expect("request");
    assert!(matches!(controller.state(), TraceExportState::Queued(_)));
    assert_eq!(
        controller.mark_running(request.id()),
        TraceExportDisposition::Applied
    );
    assert!(matches!(controller.state(), TraceExportState::Running(_)));
    assert_eq!(
        controller.complete(TraceExportCompletion {
            request: request.id(),
            outcome: TraceExportOutcome::Ready {
                path: Arc::from("/tmp/trace.json"),
            },
        }),
        TraceExportDisposition::Applied
    );
    assert!(matches!(
        controller.state(),
        TraceExportState::Ready { path, .. } if path.as_ref() == "/tmp/trace.json"
    ));
}

#[test]
fn active_request_rejects_reentry_and_submission_failure_is_terminal() {
    let mut controller = TraceExportController::new();
    let request = controller.begin(payload("one")).expect("request");
    assert!(matches!(
        controller.begin(payload("two")),
        Err(TraceExportStartError::Busy(id)) if id == request.id()
    ));
    let error = TraceExportError::new(TraceExportErrorKind::Backpressure, "full");
    assert_eq!(
        controller.fail_submission(request.id(), error.clone()),
        TraceExportDisposition::Applied
    );
    assert!(matches!(
        controller.state(),
        TraceExportState::Failed { error: actual, .. } if actual == &error
    ));
}

#[test]
fn targets_keep_portable_stems_distinct_from_explicit_paths() {
    assert!(TraceExportTarget::current_directory("trace").is_valid());
    for stem in ["", ".", "..", "nested/trace", r"nested\trace", "NUL"] {
        assert!(!TraceExportTarget::current_directory(stem).is_valid());
    }
    assert!(TraceExportTarget::file_path("../explicit/trace.json").is_valid());
    assert!(!TraceExportTarget::file_path("").is_valid());
}

#[test]
fn session_submission_rejection_and_drain_use_one_reducer() {
    let mut session = TraceExportSession::new(FakePort::default());
    let error = session
        .submit(TraceExportPayload::new(
            DiagnosticSourceIdentity::new("host", "test"),
            Arc::<[TraceExportSample]>::from([]),
            TraceExportTarget::current_directory("../escape"),
        ))
        .expect_err("invalid target");
    assert!(matches!(
        error,
        TraceExportSubmitError::Rejected(error)
            if error.kind() == TraceExportErrorKind::Inspect
    ));
    assert!(matches!(session.state(), TraceExportState::Closed));
    assert!(session.port.submitted.is_empty());

    let id = session.submit(payload("trace")).expect("accepted");
    assert!(matches!(session.state(), TraceExportState::Running(_)));
    assert!(matches!(
        session.submit(payload("busy")),
        Err(TraceExportSubmitError::Busy(busy)) if busy == id
    ));
    session.port.completions.push_back(TraceExportCompletion {
        request: id,
        outcome: TraceExportOutcome::Ready {
            path: Arc::from("/tmp/trace.json"),
        },
    });
    assert_eq!(session.drain(), 1);
    assert!(matches!(session.state(), TraceExportState::Ready { .. }));
}

#[test]
fn close_makes_late_completion_inert_and_next_request_wins() {
    let mut controller = TraceExportController::new();
    let first = controller.begin(payload("one")).expect("first");
    let _ = controller.mark_running(first.id());
    controller.close();
    assert_eq!(
        controller.complete(TraceExportCompletion {
            request: first.id(),
            outcome: TraceExportOutcome::Ready {
                path: Arc::from("late"),
            },
        }),
        TraceExportDisposition::LateIgnored
    );
    let second = controller.begin(payload("two")).expect("second");
    assert!(second.id() > first.id());
}

#[test]
fn duplicate_terminal_cannot_replace_first_terminal() {
    let mut controller = TraceExportController::new();
    let request = controller.begin(payload("one")).expect("request");
    let _ = controller.mark_running(request.id());
    assert_eq!(
        controller.complete(TraceExportCompletion {
            request: request.id(),
            outcome: TraceExportOutcome::Ready {
                path: Arc::from("first"),
            },
        }),
        TraceExportDisposition::Applied
    );
    assert_eq!(
        controller.complete(TraceExportCompletion {
            request: request.id(),
            outcome: TraceExportOutcome::Failed(TraceExportError::new(
                TraceExportErrorKind::Commit,
                "duplicate",
            )),
        }),
        TraceExportDisposition::DuplicateIgnored
    );
    assert!(matches!(
        controller.state(),
        TraceExportState::Ready { path, .. } if path.as_ref() == "first"
    ));
}

#[test]
fn error_detail_is_bounded_and_kind_is_stable() {
    let error = TraceExportError::new(TraceExportErrorKind::Stage, "x".repeat(800));
    assert_eq!(error.detail().chars().count(), MAX_TRACE_EXPORT_ERROR_CHARS);
    assert_eq!(error.kind().code(), "stage");
    assert_eq!(TraceExportErrorKind::Backpressure.code(), "backpressure");
    assert_eq!(TraceExportErrorKind::WorkerStopped.code(), "worker_stopped");
}

#[test]
fn snapshot_ring_exports_trace_samples_in_chronological_order() {
    let mut ring = SnapshotDiffController::default();
    let mut later = SystemSnapshot {
        timestamp_ms: 2_000,
        ..SystemSnapshot::default()
    };
    later.processes = 2;
    let mut earlier = SystemSnapshot {
        timestamp_ms: 1_000,
        ..SystemSnapshot::default()
    };
    earlier.processes = 1;
    let processes = [ProcessItem::new(7, "worker")];
    let source = || DiagnosticSourceIdentity::new("host", "application-test");
    assert!(ring.record(SnapshotDiffObservation::new(
        source(),
        later,
        processes,
        None
    )));
    assert!(ring.record(SnapshotDiffObservation::new(
        source(),
        earlier,
        Vec::new(),
        None
    )));
    let samples = ring.trace_samples();
    assert_eq!(samples.len(), 2);
    assert_eq!(samples[0].timestamp_ms(), 1_000);
    assert_eq!(samples[0].snapshot().processes, 1);
    assert!(samples[0].processes().is_empty());
    assert_eq!(samples[1].timestamp_ms(), 2_000);
    assert_eq!(samples[1].processes().len(), 1);
}
