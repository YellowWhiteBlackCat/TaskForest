//! Pure behavior for full-system snapshot differentials.

use crate::core::ScalarObservation;
use crate::core::metrics::{
    PressureWindow, ResourcePressure, SystemPressureSnapshot, SystemSnapshot,
};
use crate::core::process::{ProcessItem, ProcessScalarObservations};
use crate::core::snapshot_diff::{
    MAX_SNAPSHOT_DIFF_PROCESS_ROWS, SnapshotProcessDeltaKind, SnapshotResourceMetric,
    diff_system_snapshots,
};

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

fn snapshot(
    timestamp_ms: u64,
    cpu: Option<f32>,
    memory: Option<u64>,
    processes: usize,
) -> SystemSnapshot {
    let mut snapshot = SystemSnapshot {
        timestamp_ms,
        processes,
        threads: Some(processes * 2),
        ..SystemSnapshot::default()
    };
    if let Some(cpu) = cpu {
        snapshot.cpu.set_global_usage(cpu, 1);
    }
    if let Some(memory) = memory {
        snapshot.memory.set_used_and_total(memory, 16_000, 1);
    }
    snapshot
}

fn resource(
    diff: &crate::core::snapshot_diff::SystemSnapshotDiff,
    metric: SnapshotResourceMetric,
) -> &crate::core::snapshot_diff::SnapshotResourceDelta {
    diff.resources
        .iter()
        .find(|row| row.metric == metric)
        .expect("resource row")
}

#[test]
fn diff_contrasts_added_removed_and_changed_processes_deterministically() {
    let base = snapshot(1_000, Some(10.0), Some(1_000), 3);
    let target = snapshot(2_000, Some(25.0), Some(1_500), 3);
    let base_processes = [
        process(10, 100, "kept", 5.0, 100),
        process(20, 200, "grows", 10.0, 200),
        process(30, 300, "exits", 1.0, 50),
    ];
    let target_processes = [
        process(10, 100, "kept", 5.0, 100),
        process(20, 200, "grows", 15.0, 250),
        process(40, 400, "arrives", 7.0, 70),
    ];
    let diff = diff_system_snapshots(&base, &base_processes, &target, &target_processes);
    assert_eq!(diff.base_timestamp_ms, 1_000);
    assert_eq!(diff.target_timestamp_ms, 2_000);
    assert_eq!(diff.added_processes, 1);
    assert_eq!(diff.removed_processes, 1);
    assert_eq!(diff.changed_processes, 1);
    assert_eq!(diff.process_rows.len(), 3);
    let added = diff
        .process_rows
        .iter()
        .find(|row| row.kind == SnapshotProcessDeltaKind::Added)
        .expect("added process");
    assert_eq!((added.pid, added.name.as_str()), (40, "arrives"));
    assert_eq!(added.base_cpu_pct, None);
    assert_eq!(added.target_cpu_pct, Some(7.0));
    let removed = diff
        .process_rows
        .iter()
        .find(|row| row.kind == SnapshotProcessDeltaKind::Removed)
        .expect("removed process");
    assert_eq!((removed.pid, removed.name.as_str()), (30, "exits"));
    assert_eq!(removed.target_memory_bytes, None);
    let changed = diff
        .process_rows
        .iter()
        .find(|row| row.kind == SnapshotProcessDeltaKind::Changed)
        .expect("changed process");
    assert_eq!((changed.pid, changed.name.as_str()), (20, "grows"));
    assert_eq!(changed.base_cpu_pct, Some(10.0));
    assert_eq!(changed.target_cpu_pct, Some(15.0));
    assert_eq!(changed.base_memory_bytes, Some(200));
    assert_eq!(changed.target_memory_bytes, Some(250));
}

#[test]
fn recycled_pid_is_removed_and_added_by_exact_live_identity() {
    let base = snapshot(1_000, None, None, 1);
    let target = snapshot(2_000, None, None, 1);
    let diff = diff_system_snapshots(
        &base,
        &[process(42, 100, "old", 1.0, 10)],
        &target,
        &[process(42, 101, "new", 2.0, 20)],
    );
    assert_eq!(diff.added_processes, 1);
    assert_eq!(diff.removed_processes, 1);
    assert_eq!(diff.changed_processes, 0);
    assert_eq!(diff.process_rows.len(), 2);
    assert!(
        diff.process_rows
            .iter()
            .any(|row| row.kind == SnapshotProcessDeltaKind::Removed && row.name == "old")
    );
    assert!(
        diff.process_rows
            .iter()
            .any(|row| row.kind == SnapshotProcessDeltaKind::Added && row.name == "new")
    );
}

#[test]
fn resource_deltas_require_observed_values_at_both_endpoints() {
    let base = snapshot(1_000, Some(10.0), Some(1_000), 4);
    let target = snapshot(2_000, Some(25.0), Some(1_500), 5);
    let diff = diff_system_snapshots(&base, &[], &target, &[]);
    let cpu = resource(&diff, SnapshotResourceMetric::CpuUsagePct);
    assert_eq!(
        (cpu.base, cpu.target, cpu.delta),
        (Some(10.0), Some(25.0), Some(15.0))
    );
    let memory = resource(&diff, SnapshotResourceMetric::MemoryUsedBytes);
    assert_eq!(
        (memory.base, memory.target, memory.delta),
        (Some(1_000.0), Some(1_500.0), Some(500.0))
    );
    let swap = resource(&diff, SnapshotResourceMetric::SwapUsedBytes);
    assert_eq!((swap.base, swap.target, swap.delta), (None, None, None));
    let processes = resource(&diff, SnapshotResourceMetric::ProcessCount);
    assert_eq!(processes.delta, Some(1.0));
    let threads = resource(&diff, SnapshotResourceMetric::ThreadCount);
    assert_eq!(
        (threads.base, threads.target, threads.delta),
        (Some(8.0), Some(10.0), Some(2.0))
    );

    let empty_base = SystemSnapshot {
        timestamp_ms: 1_000,
        ..SystemSnapshot::default()
    };
    let empty_target = SystemSnapshot {
        timestamp_ms: 2_000,
        ..SystemSnapshot::default()
    };
    let unavailable = diff_system_snapshots(&empty_base, &[], &empty_target, &[]);
    for metric in [
        SnapshotResourceMetric::CpuUsagePct,
        SnapshotResourceMetric::MemoryUsedBytes,
        SnapshotResourceMetric::SwapUsedBytes,
        SnapshotResourceMetric::ThreadCount,
        SnapshotResourceMetric::HealthScore,
    ] {
        let row = resource(&unavailable, metric);
        assert_eq!(row.base, None, "{metric:?}");
        assert_eq!(row.target, None, "{metric:?}");
        assert_eq!(row.delta, None, "{metric:?}");
    }
}

#[test]
fn health_score_diff_uses_the_shared_score_authority() {
    let mut base = snapshot(1_000, Some(10.0), Some(1_000), 4);
    let mut target = snapshot(2_000, Some(80.0), Some(1_500), 4);
    base.pressure = Some(SystemPressureSnapshot {
        cpu: ScalarObservation::available(
            ResourcePressure::some_only(PressureWindow::new(10.0, 0.0, 0.0, 0)),
            1,
        ),
        ..SystemPressureSnapshot::default()
    });
    target.pressure = Some(SystemPressureSnapshot {
        cpu: ScalarObservation::available(
            ResourcePressure::some_only(PressureWindow::new(70.0, 0.0, 0.0, 0)),
            1,
        ),
        ..SystemPressureSnapshot::default()
    });
    let base_score = base.health_score().expect("base score");
    let target_score = target.health_score().expect("target score");
    assert!(target_score.score < base_score.score);
    let diff = diff_system_snapshots(&base, &[], &target, &[]);
    let health = resource(&diff, SnapshotResourceMetric::HealthScore);
    assert_eq!(health.base, Some(f64::from(base_score.score)));
    assert_eq!(health.target, Some(f64::from(target_score.score)));
    assert_eq!(
        health.delta,
        Some(f64::from(target_score.score) - f64::from(base_score.score))
    );
}

#[test]
fn process_rows_are_bounded_while_totals_remain_complete() {
    let base = snapshot(1_000, None, None, 0);
    let target = snapshot(2_000, None, None, 0);
    let processes: Vec<_> = (0..(MAX_SNAPSHOT_DIFF_PROCESS_ROWS + 10))
        .map(|index| process(index as u32 + 1, index as u64 + 1, "worker", 1.0, 10))
        .collect();
    let diff = diff_system_snapshots(&base, &[], &target, &processes);
    assert_eq!(diff.added_processes, processes.len());
    assert_eq!(diff.process_rows.len(), MAX_SNAPSHOT_DIFF_PROCESS_ROWS);
}
