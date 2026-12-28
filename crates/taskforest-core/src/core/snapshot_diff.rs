//! Pure full-system snapshot differentials over two recorded observations.
//!
//! The diff contrasts CPU, memory, disk, network, GPU, process, service, and
//! health facts between two recorded endpoints. Missing observations remain
//! `None` and never become zero; a delta is computed only when both endpoints
//! have a current finite value. Process identity changes (a recycled PID with
//! a different live start token) are marked separately from ordinary changes,
//! and comparing two hosts keeps host attribution on every set delta.

mod process;
mod resources;
mod service;
mod summary;
mod types;

pub use summary::snapshot_diff_summary_text;
pub use types::{
    MAX_SNAPSHOT_DIFF_DEVICE_ROWS, MAX_SNAPSHOT_DIFF_PROCESS_ROWS, MAX_SNAPSHOT_DIFF_SERVICE_ROWS,
    SNAPSHOT_DIFF_SCHEMA_ID, SNAPSHOT_DIFF_SCHEMA_VERSION, SnapshotDiffDocument, SnapshotEndpoint,
    SnapshotGroupDelta, SnapshotMetricGroup, SnapshotObservationState, SnapshotProcessDelta,
    SnapshotProcessDeltaKind, SnapshotResourceDelta, SnapshotResourceMetric, SnapshotServiceDelta,
    SnapshotServiceDeltaKind, SystemSnapshotDiff,
};

use process::process_deltas;
use resources::{disk_rows, gpu_rows, group_rows, network_rows, system_resource_rows};
use service::service_deltas;

/// Compare two full system observations grouped by CPU, memory, disk, network,
/// GPU, process, service, and health facts.
#[must_use]
pub fn diff_system_snapshots(
    base: &SnapshotEndpoint<'_>,
    target: &SnapshotEndpoint<'_>,
) -> SystemSnapshotDiff {
    let mut resources = Vec::new();
    let mut truncated = false;
    system_resource_rows(base.snapshot, target.snapshot, &mut resources);
    disk_rows(
        base.snapshot,
        target.snapshot,
        &mut resources,
        &mut truncated,
    );
    network_rows(
        base.snapshot,
        target.snapshot,
        &mut resources,
        &mut truncated,
    );
    gpu_rows(
        base.snapshot,
        target.snapshot,
        &mut resources,
        &mut truncated,
    );

    let processes = process_deltas(base, target);
    truncated |= processes.truncated;
    let services = service_deltas(base, target);
    truncated |= services.truncated;
    let groups = group_rows(base, target);

    SystemSnapshotDiff {
        base_source: base.source.clone(),
        target_source: target.source.clone(),
        base_timestamp_ms: base.timestamp_ms,
        target_timestamp_ms: target.timestamp_ms,
        cross_host: base.source.host != target.source.host,
        added_processes: processes.added,
        removed_processes: processes.removed,
        changed_processes: processes.changed,
        identity_changed_processes: processes.identity_changed,
        process_rows: processes.rows,
        added_services: services.added,
        removed_services: services.removed,
        changed_services: services.changed,
        service_rows: services.rows,
        resources,
        groups,
        truncated,
    }
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_snapshot_diff_tests.rs"]
mod tests;
