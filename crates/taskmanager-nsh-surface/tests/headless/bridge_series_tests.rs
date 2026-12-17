use super::{current_engine_value, merge_engine_names};
use taskforest_core::core::metrics::{GpuEngine, GpuEngineKind, GpuEngineMetric};

#[test]
fn gpu_engine_names_keep_snapshot_history_and_active_request_lanes() {
    let snapshot = vec!["Render".to_owned()];
    let history = vec!["Video Decode".to_owned(), "Render".to_owned()];
    let active = vec!["Compute".to_owned(), "".to_owned()];

    assert_eq!(
        merge_engine_names(&snapshot, &history, &active),
        vec!["Compute", "Render", "Video Decode"]
    );
}

#[test]
fn accepted_engine_readout_wins_and_idle_snapshot_is_the_fallback() {
    let snapshot = vec![GpuEngine {
        name: "Render".to_owned(),
        kind: GpuEngineKind::Render,
        usage_pct: 12.0,
        ..GpuEngine::default()
    }];
    let active = vec![GpuEngineMetric {
        name: "Render".to_owned(),
        kind: GpuEngineKind::Render,
        utilization_pct: 88.0,
    }];

    assert_eq!(
        current_engine_value("Render", &snapshot, &active),
        Some(88.0)
    );
    assert_eq!(
        current_engine_value("Render", &snapshot, &[]),
        Some(12.0)
    );
}
