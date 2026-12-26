//! Bounded snapshot recording and arbitrary timestamp selection behavior.

use crate::snapshot_diff::{MAX_SNAPSHOT_DIFF_SAMPLES, SnapshotDiffController};
use taskforest_core::core::ScalarObservation;
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::process::{ProcessItem, ProcessScalarObservations};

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

#[test]
fn record_keeps_chronological_bounded_history_and_defaults_to_adjacent_pair() {
    let mut controller = SnapshotDiffController::default();
    assert!(controller.is_empty());
    assert!(!controller.record(&snapshot(0, 1.0, 100), &[]));
    assert!(controller.record(&snapshot(1_000, 10.0, 100), &[]));
    assert!(!controller.record(&snapshot(1_000, 20.0, 200), &[]));
    assert_eq!(controller.len(), 1);
    assert!(controller.record(&snapshot(2_000, 20.0, 200), &[]));
    assert_eq!(controller.base_index(), 0);
    assert_eq!(controller.target_index(), 1);
    assert_eq!(controller.base_timestamp_ms(), Some(1_000));
    assert_eq!(controller.target_timestamp_ms(), Some(2_000));

    for index in 0..(MAX_SNAPSHOT_DIFF_SAMPLES as u64 + 4) {
        assert!(controller.record(
            &snapshot(3_000 + index * 1_000, 30.0, 300),
            &[process(10, 100, "worker", 1.0, 10)]
        ));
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
    controller.record(
        &snapshot(1_000, 10.0, 100),
        &[process(10, 100, "worker", 1.0, 10)],
    );
    controller.record(
        &snapshot(2_000, 20.0, 200),
        &[process(10, 100, "worker", 2.0, 20)],
    );
    controller.record(
        &snapshot(3_000, 30.0, 300),
        &[
            process(10, 100, "worker", 3.0, 30),
            process(11, 101, "new", 1.0, 5),
        ],
    );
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
}
