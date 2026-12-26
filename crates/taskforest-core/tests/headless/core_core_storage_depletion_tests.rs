use super::*;
use crate::core::device_state::DeviceState;
use crate::core::metrics::{
    DiskPartitionScalarObservations, DiskScalarObservations, ScalarObservation,
};
use crate::core::storage_health::{
    FilesystemBackingKind, FilesystemHealthSnapshot, FilesystemHealthStatus,
};
use std::path::{Path, PathBuf};

fn sample(used: u64, capacity: u64, observed_at_ms: u64) -> StorageConsumptionSample {
    StorageConsumptionSample {
        used,
        capacity,
        observed_at_ms,
    }
}

fn observation(
    mount: &str,
    space: Option<StorageConsumptionSample>,
    inodes: Option<StorageConsumptionSample>,
) -> StorageDepletionObservation {
    StorageDepletionObservation {
        mount_point: mount.to_owned(),
        space,
        inodes,
    }
}

fn filesystem(mount: &str, observed_at_ms: u64) -> FilesystemHealth {
    FilesystemHealth {
        mount_point: PathBuf::from(mount),
        source: None,
        fs_type: "ext4".into(),
        backing_kind: FilesystemBackingKind::PhysicalBlock,
        read_only: Some(false),
        error_count: Some(0),
        inode_used: Some(500),
        inode_total: Some(1_000),
        inode_usage_percent: Some(50.0),
        status: FilesystemHealthStatus::Healthy,
        state: DeviceState::healthy(observed_at_ms),
        integrity_state: DeviceState::healthy(observed_at_ms),
    }
}

#[test]
fn axis_projection_requires_two_ordered_samples_and_positive_growth() {
    let first = project_storage_axis(None, sample(100, 1_000, 1_000))
        .expect("first valid sample projects without a rate");
    assert_eq!(first.rate_per_hour, None);
    assert_eq!(first.hours_remaining, None);
    assert_eq!(first.remaining(), 900);

    let growing = project_storage_axis(
        Some(sample(100, 1_000, 1_000)),
        sample(200, 1_000, 3_601_000),
    )
    .expect("two ordered samples project");
    assert!((growing.rate_per_hour.expect("rate") - 100.0).abs() < 0.001);
    assert!((growing.hours_remaining.expect("countdown") - 8.0).abs() < 0.001);

    let stable = project_storage_axis(
        Some(sample(200, 1_000, 1_000)),
        sample(200, 1_000, 3_601_000),
    )
    .expect("stable usage keeps its measured zero rate");
    assert_eq!(stable.rate_per_hour, Some(0.0));
    assert_eq!(stable.hours_remaining, None);

    let shrinking = project_storage_axis(
        Some(sample(200, 1_000, 1_000)),
        sample(150, 1_000, 3_601_000),
    )
    .expect("shrinking usage keeps the negative rate without a countdown");
    assert!((shrinking.rate_per_hour.expect("rate") + 50.0).abs() < 0.001);
    assert_eq!(shrinking.hours_remaining, None);

    assert_eq!(project_storage_axis(None, sample(1, 0, 1_000)), None);
    assert_eq!(project_storage_axis(None, sample(2, 1, 1_000)), None);
}

#[test]
fn axis_projection_rejects_capacity_changes_and_clock_rollback() {
    let changed = project_storage_axis(
        Some(sample(100, 1_000, 1_000)),
        sample(200, 2_000, 3_601_000),
    )
    .expect("capacity change still reports current usage");
    assert_eq!(changed.rate_per_hour, None);
    assert_eq!(changed.hours_remaining, None);

    let rollback = project_storage_axis(Some(sample(100, 1_000, 5_000)), sample(200, 1_000, 1_000))
        .expect("clock rollback keeps usage");
    assert_eq!(rollback.rate_per_hour, None);
    assert_eq!(rollback.hours_remaining, None);

    let same_instant =
        project_storage_axis(Some(sample(100, 1_000, 1_000)), sample(200, 1_000, 1_000))
            .expect("equal timestamps do not invent elapsed time");
    assert_eq!(same_instant.rate_per_hour, None);
}

#[test]
fn tracker_tracks_space_and_inodes_independently_and_ignores_duplicates() {
    let mut tracker = StorageDepletionTracker::default();
    tracker.observe(&observation(
        "/",
        Some(sample(100, 1_000, 0)),
        Some(sample(10, 100, 0)),
    ));
    tracker.observe(&observation("/", Some(sample(200, 1_000, 3_600_000)), None));
    assert_eq!(tracker.projection_for(Path::new("/missing")), None);
    let projection = tracker
        .projection_for(Path::new("/"))
        .expect("tracked mount projects");
    let space = projection.space.expect("space axis");
    assert!((space.rate_per_hour.expect("space rate") - 100.0).abs() < 0.001);
    assert!((space.hours_remaining.expect("space countdown") - 8.0).abs() < 0.001);
    assert_eq!(
        projection.inodes, None,
        "a missing inode axis clears stale history"
    );

    // A duplicate refresh with the same timestamp must not reset or fabricate.
    tracker.observe(&observation(
        "/",
        Some(sample(200, 1_000, 3_600_000)),
        Some(sample(20, 100, 3_600_000)),
    ));
    let projection = tracker.projection_for(Path::new("/")).expect("tracked");
    assert_eq!(
        projection.space.expect("space").rate_per_hour,
        space.rate_per_hour
    );
    assert_eq!(
        projection.inodes.expect("inode").rate_per_hour,
        None,
        "the single inode sample has no prior observation"
    );
}

#[test]
fn tracker_replaces_disappeared_mounts_and_clears_invalid_samples() {
    let mut tracker = StorageDepletionTracker::default();
    tracker.replace_observations(&[
        observation("/", Some(sample(100, 1_000, 0)), None),
        observation("/data", None, Some(sample(5, 100, 0))),
    ]);
    assert!(tracker.projection_for(Path::new("/")).is_some());
    assert!(tracker.projection_for(Path::new("/data")).is_some());

    tracker.replace_observations(&[observation("/", Some(sample(100, 0, 5)), None)]);
    assert_eq!(tracker.projection_for(Path::new("/")), None);
    assert_eq!(tracker.projection_for(Path::new("/data")), None);
}

#[test]
fn observations_join_mount_scoped_space_and_filesystem_inodes() {
    let observed_at_ms = 42_000;
    let filesystems = FilesystemHealthSnapshot {
        state: DeviceState::healthy(observed_at_ms),
        filesystems: vec![filesystem("/", observed_at_ms)],
        pools: Vec::new(),
    };
    let mut disk = DiskMetrics::new("nvme0n1");
    disk.mount_point = "/".into();
    disk.apply_scalar_observations(DiskScalarObservations {
        capacity_bytes: ScalarObservation::available(1_000, observed_at_ms),
        available_bytes: ScalarObservation::available(400, observed_at_ms),
        ..Default::default()
    });
    let observations = storage_depletion_observations(&filesystems, &[disk]);
    assert_eq!(observations.len(), 1);
    assert_eq!(observations[0].mount_point, "/");
    assert_eq!(
        observations[0].space,
        Some(sample(600, 1_000, observed_at_ms))
    );
    assert_eq!(
        observations[0].inodes,
        Some(sample(500, 1_000, observed_at_ms))
    );

    let mut left = DiskMetrics::new("first");
    left.mount_point = "/".into();
    left.apply_scalar_observations(DiskScalarObservations {
        capacity_bytes: ScalarObservation::available(1_000, observed_at_ms),
        available_bytes: ScalarObservation::available(400, observed_at_ms),
        ..Default::default()
    });
    let mut right = DiskMetrics::new("second");
    right.mount_point = "/".into();
    right.apply_scalar_observations(DiskScalarObservations {
        capacity_bytes: ScalarObservation::available(1_000, observed_at_ms),
        available_bytes: ScalarObservation::available(400, observed_at_ms),
        ..Default::default()
    });
    let ambiguous_observations = storage_depletion_observations(&filesystems, &[left, right]);
    assert_eq!(ambiguous_observations[0].space, None);
}

#[test]
fn observations_prefer_measured_partition_space() {
    let observed_at_ms = 7_000;
    let filesystems = FilesystemHealthSnapshot {
        state: DeviceState::healthy(observed_at_ms),
        filesystems: vec![filesystem("/home", observed_at_ms)],
        pools: Vec::new(),
    };
    let mut partition = DiskPartition::new("nvme0n1p2");
    partition.mount_point = "/home".into();
    partition.apply_scalar_observations(DiskPartitionScalarObservations {
        capacity_bytes: ScalarObservation::available(2_000, observed_at_ms),
        used_bytes: ScalarObservation::available(500, observed_at_ms),
        free_bytes: ScalarObservation::available(1_500, observed_at_ms),
    });
    let mut disk = DiskMetrics::new("nvme0n1");
    disk.mount_point = "/".into();
    disk.apply_scalar_observations(DiskScalarObservations {
        capacity_bytes: ScalarObservation::available(9_000, observed_at_ms),
        available_bytes: ScalarObservation::available(1_000, observed_at_ms),
        ..Default::default()
    });
    disk.partitions.push(partition);

    let observations = storage_depletion_observations(&filesystems, &[disk]);
    assert_eq!(
        observations[0].space,
        Some(sample(500, 2_000, observed_at_ms))
    );
}
