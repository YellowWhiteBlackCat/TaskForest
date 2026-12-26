use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::bounded;
use taskforest_core::{HistoricalSample, HistoryMetric, HistorySeriesKey};
use taskmanager_application::{
    HistoryReplayCompletionOutcome, HistoryReplayController, HistoryReplayErrorKind,
    MAX_HISTORY_REPLAY_POINTS,
};
use taskmanager_history_store::{PersistentHistoryStore, RecordSampleOutcome, RetentionPolicy};

use super::*;

#[test]
fn worker_completion_is_correlated_and_command_backpressure_is_typed() {
    let (started_tx, started_rx) = bounded(1);
    let (release_tx, release_rx) = bounded(1);
    let loader = Arc::new(move |_request, _now_ms| {
        let _ = started_tx.try_send(());
        let _ = release_rx.recv();
        Ok(Arc::from([]))
    });
    let coordinator = HistoryReplayCoordinator::start_with_loader(loader).expect("start worker");
    let mut blocked_client = coordinator.client();
    let mut queued_client = coordinator.client();
    let mut rejected_client = coordinator.client();
    let mut controller = HistoryReplayController::default();

    let first = controller.open().expect("open replay");
    blocked_client
        .try_request(first)
        .expect("accept first query");
    started_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("worker entered loader");

    for _ in 0..HISTORY_REPLAY_COMMAND_CAPACITY {
        queued_client
            .try_request(controller.refresh().expect("refresh open replay"))
            .expect("fill bounded command lane");
    }
    let error = rejected_client
        .try_request(controller.refresh().expect("refresh open replay"))
        .expect_err("full command lane must reject without blocking");
    assert_eq!(error.kind(), HistoryReplayErrorKind::Backpressure);

    release_tx.send(()).expect("release loader");
    let completion = blocked_client
        .completion_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("correlated completion");
    assert_eq!(completion.request, first);
    assert!(matches!(
        completion.outcome,
        HistoryReplayCompletionOutcome::Loaded(ref rows) if rows.is_empty()
    ));

    drop(release_tx);
    drop(rejected_client);
    drop(queued_client);
    drop(blocked_client);
    drop(coordinator);
}

#[test]
fn client_completion_lane_has_an_independent_hard_bound() {
    let coordinator =
        HistoryReplayCoordinator::start_with_loader(Arc::new(|_, _| Ok(Arc::from([]))))
            .expect("start worker");
    let mut client = coordinator.client();
    let mut controller = HistoryReplayController::default();
    let _ = controller.open().expect("open replay");

    for _ in 0..HISTORY_REPLAY_COMPLETION_CAPACITY {
        client
            .try_request(controller.refresh().expect("refresh open replay"))
            .expect("accept within client bound");
    }
    let error = client
        .try_request(controller.refresh().expect("refresh open replay"))
        .expect_err("client must reject before its completion lane can overflow");
    assert_eq!(error.kind(), HistoryReplayErrorKind::Backpressure);
}

#[test]
fn blocked_read_cannot_block_the_bounded_shutdown_seam() {
    let (started_tx, started_rx) = bounded(1);
    let (release_tx, release_rx) = bounded(1);
    let coordinator = HistoryReplayCoordinator::start_with_loader(Arc::new(move |_, _| {
        let _ = started_tx.try_send(());
        let _ = release_rx.recv();
        Ok(Arc::from([]))
    }))
    .expect("start worker");
    let mut client = coordinator.client();
    let mut controller = HistoryReplayController::default();
    let request = controller.open().expect("open replay");
    client.try_request(request).expect("submit blocked query");
    started_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("worker entered blocked loader");

    let (dropped_tx, dropped_rx) = bounded(1);
    let drop_join = std::thread::spawn(move || {
        drop(client);
        drop(coordinator);
        let _ = dropped_tx.try_send(());
    });
    dropped_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("last-handle drop must not wait forever for read I/O");
    drop_join.join().expect("bounded drop thread");

    release_tx.send(()).expect("release detached reader");
}

#[test]
fn storage_query_is_published_as_bounded_honest_rows() {
    static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let fixture_id = NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../.tmp/app-host-history-replay")
        .join(format!("{}-{fixture_id}", std::process::id()));
    let store = PersistentHistoryStore::open(
        &root,
        RetentionPolicy::for_tests(u64::MAX, u64::MAX),
        |_| false,
    )
    .expect("open history fixture");
    let key = HistorySeriesKey::system(HistoryMetric::CpuUsagePct);
    for sample in [
        HistoricalSample {
            revision: 1,
            completed_at_ms: 1_000,
            measured_at_ms: Some(1_000),
            value: Some(41.0),
        },
        HistoricalSample {
            revision: 2,
            completed_at_ms: 2_000,
            measured_at_ms: None,
            value: None,
        },
    ] {
        assert_eq!(
            store.try_record_sample(key.clone(), sample),
            RecordSampleOutcome::Accepted
        );
    }
    store.flush(2_000).expect("flush history fixture");
    drop(store);

    let mut controller = HistoryReplayController::default();
    let request = controller.open().expect("open replay");
    let rows = query_rows(&HistoryQuery::new(&root), request, 2_000).expect("query fixture");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].peak_value, Some(41.0));
    assert_eq!(rows[0].observed, 1);
    assert_eq!(rows[0].gaps, 1);
    assert_eq!(rows[0].samples.len(), 2);
    assert_eq!(rows[0].sample_times_ms.as_ref(), &[1_000, 2_000]);
    assert!(rows[0].samples[1].is_nan());

    std::fs::remove_dir_all(&root).expect("remove exact history fixture");
}

#[test]
fn loader_panic_resolves_requests_and_never_masquerades_as_backpressure() {
    let (entered_tx, entered_rx) = bounded(1);
    let (release_tx, release_rx) = bounded(1);
    let loader = Arc::new(move |_request, _now_ms| {
        let _ = entered_tx.try_send(());
        let _ = release_rx.recv();
        panic!("fixture loader fault");
    });
    let coordinator = HistoryReplayCoordinator::start_with_loader(loader).expect("start worker");
    let mut client = coordinator.client();
    let mut controller = HistoryReplayController::default();
    let faulted = controller.open().expect("open replay");
    client.try_request(faulted).expect("submit faulted query");
    entered_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("worker entered the faulting loader");

    // Fill the client's completion budget behind the blocked query so a
    // leaking implementation stays pinned at the bound and reports
    // Backpressure instead of the dead lane's typed stop.
    for _ in 1..HISTORY_REPLAY_COMPLETION_CAPACITY {
        client
            .try_request(controller.refresh().expect("refresh open replay"))
            .expect("queue behind the faulted query");
    }
    release_tx.send(()).expect("release the faulting loader");

    let completion = client
        .completion_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("faulted query still resolves with a terminal completion");
    assert_eq!(completion.request, faulted);
    let error = match completion.outcome {
        HistoryReplayCompletionOutcome::Failed(error) => error,
        outcome => panic!("faulted query must not report {outcome:?}"),
    };
    assert_eq!(error.kind(), HistoryReplayErrorKind::WorkerStopped);
    assert!(error.detail().contains("fixture loader fault"));

    // The dead lane admits no zombie work: admission converges on the typed
    // stop even while stranded credits still occupy the completion budget.
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let error = client
            .try_request(controller.refresh().expect("refresh open replay"))
            .expect_err("dead lane must reject admission");
        if error.kind() == HistoryReplayErrorKind::WorkerStopped {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "lane never reported its typed stop (last error: {error:?})"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(client.drain().is_empty());
    drop(client);
    drop(coordinator);
}

/// Exactly controlled history, without a collector or a native UI. Long
/// series exercise the same persisted query and projection as either host.
fn bounded_replay_fixture(
    tag: &str,
    count: u64,
    sample: impl Fn(u64) -> (u64, f64),
) -> HistoryReplayRow {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../.tmp/app-host-history-replay")
        .join(format!("{tag}-{}", std::process::id()));
    let store = PersistentHistoryStore::open(
        &root,
        RetentionPolicy::for_tests(u64::MAX, u64::MAX),
        |_| false,
    )
    .expect("open isolated replay fixture");
    let key = HistorySeriesKey::system(HistoryMetric::CpuUsagePct);
    let mut end = 0;
    for index in 0..count {
        let (at, value) = sample(index);
        end = end.max(at);
        assert_eq!(
            store.try_record_sample(
                key.clone(),
                HistoricalSample {
                    revision: index + 1,
                    completed_at_ms: at,
                    measured_at_ms: Some(at - 125),
                    value: Some(value),
                },
            ),
            RecordSampleOutcome::Accepted,
        );
    }
    store.flush(end).expect("flush exact replay evidence");
    drop(store);

    let mut scope = HistoryReplayController::default();
    let request = scope.open().expect("query the one-hour window");
    let rows = query_rows(&HistoryQuery::new(&root), request, end).expect("read isolated history");
    std::fs::remove_dir_all(&root).expect("remove exact replay fixture");
    assert_eq!(rows.len(), 1);
    rows[0].clone()
}

#[test]
fn bounded_replay_keeps_a_recording_outage_hidden_by_sparse_peak_spacing() {
    const RAW_COUNT: u64 = 1_200;
    const BREAK_AT: u64 = 600;
    const START: u64 = 1_000_000;
    let time = |index| START + index * 1_000 + if index >= BREAK_AT { 3_000 } else { 0 };
    let row = bounded_replay_fixture("hidden-gap", RAW_COUNT, |index| {
        let value = match index {
            BREAK_AT => 97.0,
            i if i < BREAK_AT => 12.0,
            _ => 41.0,
        };
        (time(index), value)
    });
    assert_eq!(row.observed, RAW_COUNT as usize);
    assert_eq!(row.gaps, 0, "the outage was not a recorded gap");
    assert_eq!(row.clock_jumps, 0);
    assert_eq!(row.peak_value, Some(97.0));
    assert_eq!(row.peak_measured_at_ms, Some(time(BREAK_AT) - 125));
    let painted = row.gap_aware_samples();
    let gap = painted
        .iter()
        .position(|point| point.is_nan())
        .expect("the four-second pause must not become a line");
    assert!(painted[..gap].contains(&12.0));
    assert!(painted[gap + 1..].contains(&41.0));
    assert_eq!(row.samples.len(), row.sample_times_ms.len());
    assert_eq!(row.sample_times_ms[gap], time(BREAK_AT - 1));
    assert!(painted.len() <= MAX_HISTORY_REPLAY_POINTS);
}

#[test]
fn bounded_replay_does_not_create_outages_from_alternating_peak_positions() {
    // Three records per plotted cell, with its maximum always alternating
    // between the last and first raw position. The graph's completion
    // spacing changes even though collection never paused.
    const BUCKET_SIZE: u64 = 3;
    let raw_len = BUCKET_SIZE * MAX_HISTORY_REPLAY_POINTS as u64;
    let row = bounded_replay_fixture("continuous-sparse-maxima", raw_len, |index| {
        let bucket = index / BUCKET_SIZE;
        let chosen = if bucket.is_multiple_of(2) {
            BUCKET_SIZE - 1
        } else {
            0
        };
        let peak = if index % BUCKET_SIZE == chosen {
            64.0
        } else {
            6.0
        };
        (1_000_000 + index * 1_000, peak)
    });
    let mut published_ends = row.sample_times_ms.windows(2);
    assert!(
        published_ends
            .clone()
            .any(|pair| pair[1] - pair[0] == 1_000)
    );
    assert!(published_ends.any(|pair| pair[1] - pair[0] == 5_000));
    assert_eq!(row.observed, raw_len as usize);
    assert_eq!(row.gaps, 0);
    assert_eq!(row.peak_value, Some(64.0));
    assert_eq!(row.samples.len(), MAX_HISTORY_REPLAY_POINTS);
    assert!(row.gap_aware_samples().iter().all(|sample| *sample == 64.0));
}

#[test]
fn bounded_replay_preserves_a_recorded_clock_reversal_without_counting_a_measurement() {
    const COUNT: u64 = 1_200;
    let row = bounded_replay_fixture("clock-reversal", COUNT, |index| {
        let time = 1_000_000 + index * 1_000 - if index >= COUNT / 2 { 2_000 } else { 0 };
        (time, 7.0)
    });
    assert_eq!(row.clock_jumps, 1);
    assert_eq!(row.observed, COUNT as usize);
    assert_eq!(row.gaps, 0);
    assert_eq!(row.peak_value, Some(7.0));
    let curve = row.gap_aware_samples();
    assert!(curve.len() <= MAX_HISTORY_REPLAY_POINTS);
    assert!(curve.iter().any(|point| point.is_nan()));
    assert_eq!(row.samples.len(), row.sample_times_ms.len());
}

#[test]
fn short_replay_leaves_real_zero_and_regular_records_unbroken() {
    let row = bounded_replay_fixture("short-continuous", 3, |index| {
        (1_000 + 60_000 * index, index as f64)
    });
    assert_eq!(row.sample_times_ms.as_ref(), &[1_000, 61_000, 121_000]);
    assert_eq!(row.gap_aware_samples().as_ref(), &[0.0, 1.0, 2.0]);
}
