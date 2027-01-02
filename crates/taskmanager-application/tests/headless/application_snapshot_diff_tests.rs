//! Bounded snapshot recording and arbitrary timestamp selection behavior.

use crate::snapshot_diff::{
    MAX_SNAPSHOT_DIFF_SAMPLES, SnapshotDiffController, SnapshotDiffObservation,
};
use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::core::ScalarObservation;
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::process::{ProcessItem, ProcessScalarObservations};
use taskforest_core::core::services::{ServiceItem, ServiceStatus};
use taskforest_core::core::snapshot_diff::{SNAPSHOT_DIFF_SCHEMA_ID, SnapshotProcessDeltaKind};

fn source() -> DiagnosticSourceIdentity {
    DiagnosticSourceIdentity::new("host-a", "application-test")
}

fn snapshot(timestamp_ms: u64, cpu: f32, memory: u64) -> SystemSnapshot {
    let mut snapshot = SystemSnapshot {
        timestamp_ms,
        processes: 1,
        threads: Some(2),
        ..SystemSnapshot::default()
    };
    snapshot.cpu.set_global_usage(cpu, 1);
    snapshot.memory.set_used_and_total(memory, 16_000, 1);
    snapshot
}

fn process(pid: u32, token: u64, name: &str, cpu: f32, memory: u64) -> ProcessItem {
    let mut item = ProcessItem::new(pid, name);
    item.apply_scalar_observations(ProcessScalarObservations {
        start_token: ScalarObservation::available(token, 1),
        cpu_percentage: ScalarObservation::available(cpu, 1),
        memory_bytes: ScalarObservation::available(memory, 1),
        ..ProcessScalarObservations::default()
    });
    item
}

fn observation(
    snapshot: SystemSnapshot,
    processes: Vec<ProcessItem>,
    services: Option<Vec<ServiceItem>>,
) -> SnapshotDiffObservation {
    SnapshotDiffObservation::new(source(), snapshot, processes, services)
}

#[test]
fn record_keeps_chronological_bounded_history_and_defaults_to_adjacent_pair() {
    let mut controller = SnapshotDiffController::default();
    assert!(controller.is_empty());
    assert!(!controller.record(observation(snapshot(0, 1.0, 100), Vec::new(), None)));
    assert!(controller.record(observation(snapshot(1_000, 10.0, 100), Vec::new(), None)));
    assert!(!controller.record(observation(snapshot(1_000, 20.0, 200), Vec::new(), None)));
    assert_eq!(controller.len(), 1);
    assert!(controller.record(observation(snapshot(2_000, 20.0, 200), Vec::new(), None)));
    assert_eq!(controller.base_index(), 0);
    assert_eq!(controller.target_index(), 1);
    assert_eq!(controller.base_timestamp_ms(), Some(1_000));
    assert_eq!(controller.target_timestamp_ms(), Some(2_000));

    for index in 0..(MAX_SNAPSHOT_DIFF_SAMPLES as u64 + 4) {
        assert!(controller.record(observation(
            snapshot(3_000 + index * 1_000, 30.0, 300),
            vec![process(10, 100, "worker", 1.0, 10)],
            Some(vec![ServiceItem::from_inventory(
                "svc",
                "worker",
                ServiceStatus::Active,
                "description",
                "loaded",
                "active",
                "running",
            )]),
        )));
    }
    assert_eq!(controller.len(), MAX_SNAPSHOT_DIFF_SAMPLES);
    let points = controller.points();
    assert_eq!(points.len(), MAX_SNAPSHOT_DIFF_SAMPLES);
    assert!(
        points
            .windows(2)
            .all(|pair| pair[0].timestamp_ms < pair[1].timestamp_ms)
    );
    assert_eq!(points[0].process_count, 1);
    assert!(points[0].timestamp_ms > 2_000);
}

#[test]
fn arbitrary_timestamp_selection_steps_swaps_and_builds_the_diff() {
    let mut controller = SnapshotDiffController::default();
    controller.record(observation(
        snapshot(1_000, 10.0, 100),
        vec![process(10, 100, "worker", 1.0, 10)],
        Some(Vec::new()),
    ));
    controller.record(observation(
        snapshot(2_000, 20.0, 200),
        vec![process(10, 100, "worker", 2.0, 20)],
        None,
    ));
    controller.record(observation(
        snapshot(3_000, 30.0, 300),
        vec![
            process(10, 100, "worker", 3.0, 30),
            process(11, 101, "new", 1.0, 5),
        ],
        Some(vec![ServiceItem::from_inventory(
            "svc-a",
            "nginx",
            ServiceStatus::Active,
            "description",
            "loaded",
            "active",
            "running",
        )]),
    ));
    assert!(!controller.select_base_timestamp(999));
    assert!(!controller.select_target_timestamp(1_001));
    assert!(controller.select_base_timestamp(1_000));
    assert!(!controller.select_target_timestamp(3_000));
    assert!(controller.select_target_timestamp(2_000));
    assert!(controller.select_target_timestamp(3_000));
    assert_eq!(controller.base_timestamp_ms(), Some(1_000));
    assert_eq!(controller.target_timestamp_ms(), Some(3_000));
    let diff = controller.diff().expect("diff");
    assert_eq!(diff.added_processes, 1);
    assert_eq!(diff.changed_processes, 1);
    assert_eq!(diff.added_services, 1);
    let document = controller.diff_document().expect("diff document");
    assert_eq!(document.schema, SNAPSHOT_DIFF_SCHEMA_ID);
    assert!(document.summary.contains("same-host"));
    assert!(!controller.step_base(false));
    assert!(controller.step_base(true));
    assert_eq!(controller.base_timestamp_ms(), Some(2_000));
    assert!(controller.step_base(false));
    assert_eq!(controller.base_timestamp_ms(), Some(1_000));
    assert!(controller.swap());
    assert_eq!(controller.base_timestamp_ms(), Some(3_000));
    assert_eq!(controller.target_timestamp_ms(), Some(1_000));
    let reversed = controller.diff().expect("reversed diff");
    assert_eq!(reversed.added_processes, 0);
    assert_eq!(reversed.removed_processes, 1);
    assert!(controller.step_base(false));
    assert_eq!(controller.base_timestamp_ms(), Some(2_000));
    assert!(controller.step_base(false));
    assert_eq!(controller.base_timestamp_ms(), Some(1_000));
    assert!(!controller.step_base(false));
    assert!(!controller.step_target(false));
    assert!(controller.step_target(true));
    assert_eq!(controller.target_timestamp_ms(), Some(2_000));
    controller.clear();
    assert!(controller.is_empty());
    assert!(controller.diff().is_none());
    assert!(controller.diff_document().is_none());
}

#[test]
fn recorded_identity_change_and_unobserved_services_flow_into_the_document() {
    let mut controller = SnapshotDiffController::default();
    controller.record(observation(
        snapshot(1_000, 10.0, 100),
        vec![process(42, 100, "old", 1.0, 10)],
        None,
    ));
    controller.record(observation(
        snapshot(2_000, 20.0, 200),
        vec![process(42, 101, "new", 2.0, 20)],
        None,
    ));
    let diff = controller.diff().expect("diff");
    assert_eq!(diff.identity_changed_processes, 1);
    assert_eq!(diff.process_rows.len(), 1);
    assert_eq!(
        diff.process_rows[0].kind,
        SnapshotProcessDeltaKind::IdentityChanged
    );
    let document = controller.diff_document().expect("document");
    let json: serde_json::Value =
        serde_json::from_str(&document.encode_json().expect("encode")).expect("parse");
    assert_eq!(json["schema"], SNAPSHOT_DIFF_SCHEMA_ID);
    assert_eq!(json["diff"]["identity_changed_processes"], 1);
    assert_eq!(
        json["diff"]["groups"]
            .as_array()
            .and_then(|groups| groups.iter().find(|group| group["group"] == "service"))
            .map(|group| group["base_state"].clone()),
        Some(serde_json::Value::from("missing"))
    );
}
