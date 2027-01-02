use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::bounded;
use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::{ProcessItem, SystemSnapshot};
use taskmanager_application::trace_export::{
    TraceExportController, TraceExportDisposition, TraceExportErrorKind, TraceExportOutcome,
    TraceExportPayload, TraceExportRequest, TraceExportSample, TraceExportState, TraceExportTarget,
};

use super::*;

fn request(target: TraceExportTarget) -> TraceExportRequest {
    let sample = TraceExportSample::new(
        1_000,
        SystemSnapshot::default(),
        Arc::<[ProcessItem]>::from([ProcessItem::new(7, "worker")]),
    );
    let payload = TraceExportPayload::new(
        DiagnosticSourceIdentity::new("host-test", "trace-worker-test"),
        vec![sample],
        target,
    );
    let mut controller = TraceExportController::new();
    controller.begin(payload).expect("request")
}

fn test_directory(label: &str) -> std::path::PathBuf {
    crate::test_support::repo_temp_dir().join(format!("taskforest-trace-export-{label}"))
}

#[test]
fn app_host_worker_publishes_chrome_trace_off_the_caller_thread() {
    let directory = test_directory("real-write");
    std::fs::create_dir_all(&directory).expect("create isolated directory");
    let destination = directory.join("trace.json");
    std::fs::write(&destination, "previous contents").expect("seed previous file");
    let coordinator = TraceExportCoordinator::start().expect("worker");
    let mut client = coordinator.client();
    let mut controller = TraceExportController::new();
    let sample = TraceExportSample::new(
        1_000,
        SystemSnapshot::default(),
        Arc::<[ProcessItem]>::from([ProcessItem::new(7, "worker")]),
    );
    let request = controller
        .begin(TraceExportPayload::new(
            DiagnosticSourceIdentity::new("host-test", "trace-worker-test"),
            vec![sample],
            TraceExportTarget::file_path(&destination),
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
        TraceExportDisposition::Applied
    );
    assert!(matches!(
        controller.state(),
        TraceExportState::Ready { path, .. }
            if path.as_ref() == destination.to_string_lossy()
    ));
    let content = std::fs::read_to_string(&destination).expect("trace file");
    let json: serde_json::Value = serde_json::from_str(&content).expect("trace json");
    assert_eq!(json["displayTimeUnit"], "ms");
    assert_eq!(json["otherData"]["schema"], "taskforest.trace.v1");
    assert_eq!(json["otherData"]["sample_count"], "1");
    assert!(
        json["traceEvents"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
    );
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
    let destination = directory.join("trace.json");
    std::fs::create_dir(&destination).expect("conflicting directory");
    let coordinator = TraceExportCoordinator::start().expect("worker");
    let mut client = coordinator.client();
    client
        .try_submit(request(TraceExportTarget::file_path(&destination)))
        .expect("accepted");
    let completion = client
        .completion_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("completion");
    assert!(matches!(
        completion.outcome,
        TraceExportOutcome::Failed(ref error) if error.kind() == TraceExportErrorKind::Inspect
    ));
    drop(client);
    drop(coordinator);
    std::fs::remove_dir_all(&directory).expect("remove isolated directory");
}

#[test]
fn bounded_command_lane_rejects_without_waiting_for_filesystem_work() {
    let (started_tx, started_rx) = bounded(1);
    let (release_tx, release_rx) = bounded(1);
    let coordinator = TraceExportCoordinator::start_with_exporter(Arc::new(move |_| {
        let _ = started_tx.try_send(());
        let _ = release_rx.recv();
        TraceExportOutcome::Ready {
            path: Arc::from("fixture"),
        }
    }))
    .expect("worker");
    let mut blocked = coordinator.client();
    let mut queued = coordinator.client();
    let mut rejected = coordinator.client();
    blocked
        .try_submit(request(TraceExportTarget::current_directory("blocked")))
        .expect("first accepted");
    started_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("worker blocked");
    for index in 0..TRACE_EXPORT_COMMAND_CAPACITY {
        queued
            .try_submit(request(TraceExportTarget::current_directory(format!(
                "queued-{index}"
            ))))
            .expect("fill lane");
    }
    let error = rejected
        .try_submit(request(TraceExportTarget::current_directory("rejected")))
        .expect_err("full lane rejects");
    assert_eq!(error.kind(), TraceExportErrorKind::Backpressure);
    release_tx.send(()).expect("release worker");
}

#[test]
fn exporter_panic_resolves_the_request_and_types_the_dead_lane() {
    let coordinator = TraceExportCoordinator::start_with_exporter(Arc::new(|_| {
        panic!("fixture exporter fault");
    }))
    .expect("worker");
    let mut client = coordinator.client();
    let faulted = request(TraceExportTarget::current_directory("fault"));
    client.try_submit(faulted.clone()).expect("accepted");
    let completion = client
        .completion_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("faulted export resolves");
    assert_eq!(completion.request, faulted.id());
    let error = match completion.outcome {
        TraceExportOutcome::Failed(error) => error,
        outcome => panic!("faulted export must not report {outcome:?}"),
    };
    assert_eq!(error.kind(), TraceExportErrorKind::WorkerStopped);
    assert!(error.detail().contains("fixture exporter fault"));

    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match client.try_submit(request(TraceExportTarget::current_directory("after"))) {
            Err(error) if error.kind() == TraceExportErrorKind::WorkerStopped => break,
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
