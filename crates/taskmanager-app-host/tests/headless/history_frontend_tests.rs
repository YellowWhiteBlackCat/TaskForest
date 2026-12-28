use super::*;
use taskforest_core::core::time::LocalTimeRulesObservation;

#[test]
fn disabled_frontend_history_is_inert_before_any_path_or_worker_lookup() {
    let root = fixture_root("disabled");
    let host = fixture_host(root.join("config.json"), root.join("history"));
    let _connector = host
        .history_frontend_connector()
        .expect("control connector starts without touching history storage");
    assert!(host.history_replay_runtime.get().is_none());
    assert!(!root.exists());
}

#[test]
fn connector_submission_is_bounded_and_request_ids_are_monotonic() {
    let (request_tx, request_rx) = std::sync::mpsc::sync_channel(2);
    let (completion_tx, completion_rx) = std::sync::mpsc::sync_channel(1);
    let start_result = std::sync::OnceLock::new();
    let _ = start_result.set(Ok(()));
    let mut connector = HistoryFrontendConnector {
        inner: std::sync::Arc::new(HistoryFrontendRuntimeInner {
            requests: request_tx,
            start_receiver: std::sync::Mutex::new(None),
            completion_tx,
            host: fixture_host(
                std::path::PathBuf::from("config.json"),
                std::path::PathBuf::from("history"),
            ),
            start_result,
            join: std::sync::Mutex::new(None),
        }),
        completions: completion_rx,
        next_request: Some(1),
    };

    let first = connector.try_connect().expect("first request");
    let second = connector.try_connect().expect("second request");
    assert_ne!(first, second);
    assert_eq!(
        connector.try_connect(),
        Err(HistoryFrontendConnectSubmitError::Busy)
    );
    assert_eq!(request_rx.try_recv().expect("queued first").id, first);
    assert_eq!(request_rx.try_recv().expect("queued second").id, second);
}

#[test]
fn fixture_rows_activate_replay_without_a_native_worker() {
    use taskforest_core::core::history::{
        ApplicationHistoryIdentity, HistoryMetric, HistorySeriesKey,
    };
    use taskmanager_application::{
        ApplicationHistoryCapability, ApplicationHistoryStatus, HistoryReplayErrorKind,
        HistoryReplayRow,
    };

    let identity =
        ApplicationHistoryIdentity::verified_launcher("demo.app").expect("fixture identity");
    let row = HistoryReplayRow {
        key: HistorySeriesKey::for_application(HistoryMetric::ApplicationCpuUsagePct, identity),
        samples: std::sync::Arc::from([1.0_f32, 2.0]),
        sample_times_ms: std::sync::Arc::from([1_000_u64, 2_000]),
        peak_value: Some(2.0),
        peak_measured_at_ms: Some(2_000),
        observed: 2,
        gaps: 0,
        clock_jumps: 0,
    };
    let mut runtime = crate::HistoryFrontendRuntime::default();
    runtime.adopt_fixture_rows(std::sync::Arc::from([row]));
    assert_eq!(
        runtime.capability(),
        ApplicationHistoryCapability::Available
    );
    assert!(runtime.is_active());
    assert!(runtime.record_sink().is_none());
    let projection = runtime.application_history_projection();
    assert_eq!(projection.status, ApplicationHistoryStatus::Ready);
    assert_eq!(projection.rows.len(), 1);
    assert!(projection.rows[0].peak_cpu_usage_pct().is_some());

    runtime.refresh_replay();
    assert_eq!(
        runtime.controller().failure().map(|error| error.kind()),
        Some(HistoryReplayErrorKind::WorkerStopped)
    );
    assert!(!runtime.drain_changes());
}

fn fixture_root(tag: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(".tmp")
        .join(format!(
            "taskforest-history-frontend-{}-{tag}",
            std::process::id()
        ))
}

fn fixture_host(
    config_path: std::path::PathBuf,
    history_root: std::path::PathBuf,
) -> NativeAppHost {
    NativeAppHost {
        config_path,
        history_root,
        local_time_cache: std::sync::Arc::new(crate::StartupLocalTimeCache::capture(
            LocalTimeRulesObservation::unsupported(0),
        )),
        config_runtime: std::sync::Arc::new(std::sync::OnceLock::new()),
        history_replay_runtime: std::sync::Arc::new(std::sync::OnceLock::new()),
        history_persistence_runtime: std::sync::Arc::new(std::sync::OnceLock::new()),
        snapshot_export_runtime: std::sync::Arc::new(std::sync::OnceLock::new()),
        trace_export_runtime: std::sync::Arc::new(std::sync::OnceLock::new()),
        snapshot_diff_export_runtime: std::sync::Arc::new(std::sync::OnceLock::new()),
        window_capture_runtime: std::sync::Arc::new(std::sync::OnceLock::new()),
        diagnostic_bundle_runtime: std::sync::Arc::new(std::sync::OnceLock::new()),
        host_mode: std::sync::Arc::new(std::sync::OnceLock::new()),
    }
}
