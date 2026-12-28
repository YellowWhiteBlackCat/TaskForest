use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::bounded;
use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::core::snapshot_diff::{SnapshotDiffDocument, SystemSnapshotDiff};
use taskmanager_application::snapshot_diff_export::{
    SnapshotDiffExportController, SnapshotDiffExportDisposition, SnapshotDiffExportErrorKind,
    SnapshotDiffExportOutcome, SnapshotDiffExportPayload, SnapshotDiffExportRequest,
    SnapshotDiffExportState, SnapshotDiffExportTarget,
};

use super::*;

fn document() -> SnapshotDiffDocument {
    SnapshotDiffDocument::from_diff(SystemSnapshotDiff {
        base_source: DiagnosticSourceIdentity::new("host-test", "diff-worker-test"),
        target_source: DiagnosticSourceIdentity::new("host-test", "diff-worker-test"),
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

fn request(target: SnapshotDiffExportTarget) -> SnapshotDiffExportRequest {
    let payload = SnapshotDiffExportPayload::new(document(), target);
    let mut controller = SnapshotDiffExportController::new();
    controller.begin(payload).expect("request")
}

fn test_directory(label: &str) -> std::path::PathBuf {
    crate::test_support::repo_temp_dir().join(format!("taskforest-diff-export-{label}"))
}

#[test]
fn app_host_worker_publishes_snapshot_diff_off_the_caller_thread() {
    let directory = test_directory("real-write");
    std::fs::create_dir_all(&directory).expect("create isolated directory");
    let destination = directory.join("diff.json");
    std::fs::write(&destination, "previous contents").expect("seed previous file");
    let coordinator = SnapshotDiffExportCoordinator::start().expect("worker");
    let mut client = coordinator.client();
    let mut controller = SnapshotDiffExportController::new();
    let request = controller
        .begin(SnapshotDiffExportPayload::new(
            document(),
            SnapshotDiffExportTarget::file_path(&destination),
        ))
        .expect("request");
    client.try_submit(request.clone()).expect("accepted");
    let _ = controller.mark_running(request.id());
    let completion = client
        .completion_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("completion");
    client.outstanding = client.outstanding.saturating_sub(1);
    assert_eq!(
        controller.complete(completion),
        SnapshotDiffExportDisposition::Applied
    );
    assert!(matches!(
        controller.state(),
        SnapshotDiffExportState::Ready { path, .. }
            if path.as_ref() == destination.to_string_lossy()
    ));
    let content = std::fs::read_to_string(&destination).expect("diff file");
    let json: serde_json::Value = serde_json::from_str(&content).expect("diff json");
    assert_eq!(json["schema"], "taskforest.snapshot-diff.v1");
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["diff"]["base_source"]["host"], "host-test");
    let entries: Vec<_> = std::fs::read_dir(&directory)
        .expect("read directory")
        .collect::<Result<_, _>>()
        .expect("entries");
    assert_eq!(entries.len(), 1, "no staging or backup files remain");
    drop(client);
    drop(coordinator);
    std::fs::remove_dir_all(&directory).expect("remove isolated directory");
}

#[test]
fn non_regular_destination_is_a_typed_worker_failure() {
    let directory = test_directory("failure");
    std::fs::create_dir_all(&directory).expect("create isolated directory");
    let destination = directory.join("diff.json");
    std::fs::create_dir(&destination).expect("conflicting directory");
    let coordinator = SnapshotDiffExportCoordinator::start().expect("worker");
    let mut client = coordinator.client();
    client
        .try_submit(request(SnapshotDiffExportTarget::file_path(&destination)))
        .expect("accepted");
    let completion = client
        .completion_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("completion");
    assert!(matches!(
        completion.outcome,
        SnapshotDiffExportOutcome::Failed(ref error)
            if error.kind() == SnapshotDiffExportErrorKind::Inspect
    ));
    drop(client);
    drop(coordinator);
    std::fs::remove_dir_all(&directory).expect("remove isolated directory");
}

#[test]
fn bounded_command_lane_rejects_without_waiting_for_filesystem_work() {
    let (started_tx, started_rx) = bounded(1);
    let (release_tx, release_rx) = bounded(1);
    let coordinator = SnapshotDiffExportCoordinator::start_with_exporter(Arc::new(move |_| {
        let _ = started_tx.try_send(());
        let _ = release_rx.recv();
        SnapshotDiffExportOutcome::Ready {
            path: Arc::from("fixture"),
        }
    }))
    .expect("worker");
    let mut blocked = coordinator.client();
    let mut queued = coordinator.client();
    let mut rejected = coordinator.client();
    blocked
        .try_submit(request(SnapshotDiffExportTarget::current_directory(
            "blocked",
        )))
        .expect("first accepted");
    started_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("worker blocked");
    for index in 0..SNAPSHOT_DIFF_EXPORT_COMMAND_CAPACITY {
        queued
            .try_submit(request(SnapshotDiffExportTarget::current_directory(
                format!("queued-{index}"),
            )))
            .expect("fill lane");
    }
    let error = rejected
        .try_submit(request(SnapshotDiffExportTarget::current_directory(
            "rejected",
        )))
        .expect_err("full lane rejects");
    assert_eq!(error.kind(), SnapshotDiffExportErrorKind::Backpressure);
    release_tx.send(()).expect("release worker");
}

#[test]
fn exporter_panic_resolves_the_request_and_types_the_dead_lane() {
    let coordinator = SnapshotDiffExportCoordinator::start_with_exporter(Arc::new(|_| {
        panic!("fixture diff exporter fault");
    }))
    .expect("worker");
    let mut client = coordinator.client();
    let faulted = request(SnapshotDiffExportTarget::current_directory("fault"));
    client.try_submit(faulted.clone()).expect("accepted");
    let completion = client
        .completion_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("faulted export resolves");
    assert_eq!(completion.request, faulted.id());
    let error = match completion.outcome {
        SnapshotDiffExportOutcome::Failed(error) => error,
        outcome => panic!("faulted export must not report {outcome:?}"),
    };
    assert_eq!(error.kind(), SnapshotDiffExportErrorKind::WorkerStopped);
    assert!(error.detail().contains("fixture diff exporter fault"));

    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match client.try_submit(request(SnapshotDiffExportTarget::current_directory(
            "after",
        ))) {
            Err(error) if error.kind() == SnapshotDiffExportErrorKind::WorkerStopped => break,
            Err(error) => {
                assert!(
                    Instant::now() < deadline,
                    "lane never reported its typed stop (last error: {error:?})"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(()) => {
                assert!(
                    Instant::now() < deadline,
                    "lane never reported its typed stop"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
    assert!(client.drain().is_empty());
    drop(client);
    drop(coordinator);
}
