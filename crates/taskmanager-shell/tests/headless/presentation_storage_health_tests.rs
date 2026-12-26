//! Behavior tests for the partition ↔ filesystem projection (CORE-55).

use crate::presentation::storage_health;
use std::path::PathBuf;
use taskforest_core::core::device_state::DeviceState;
use taskforest_core::core::metrics::{DiskMetrics, DiskPartition};
use taskforest_core::core::storage_health::{
    FilesystemBackingKind, FilesystemHealth, FilesystemHealthSnapshot, FilesystemHealthStatus,
};

fn partition(name: &str, mount_point: &str) -> DiskPartition {
    let mut partition = DiskPartition::new(name);
    partition.mount_point = mount_point.to_string();
    partition
}

fn disk_with_partitions(partitions: Vec<DiskPartition>) -> DiskMetrics {
    let mut disk = DiskMetrics::new("nvme0n1");
    disk.device_id = "disk:wwid:nvme0n1".to_string();
    disk.partitions = partitions;
    disk
}

fn filesystems(
    mount_point: &str,
    read_only: bool,
    error_count: Option<u64>,
) -> FilesystemHealthSnapshot {
    FilesystemHealthSnapshot {
        state: DeviceState::healthy(1_000),
        filesystems: vec![FilesystemHealth {
            mount_point: PathBuf::from(mount_point),
            source: Some(PathBuf::from("/dev/nvme0n1p2")),
            fs_type: "ext4".to_string(),
            backing_kind: FilesystemBackingKind::PhysicalBlock,
            read_only: Some(read_only),
            error_count,
            inode_used: None,
            inode_total: None,
            inode_usage_percent: None,
            status: if read_only {
                FilesystemHealthStatus::ReadOnly
            } else {
                FilesystemHealthStatus::Healthy
            },
            state: DeviceState::healthy(1_000),
            integrity_state: DeviceState::healthy(1_000),
        }],
        pools: Vec::new(),
    }
}

#[test]
fn a_mounted_partition_reads_its_filesystem_health_fact() {
    let disks = [disk_with_partitions(vec![
        partition("nvme0n1p1", "/"),
        partition("nvme0n1p2", "/data"),
    ])];
    let snapshot = filesystems("/data", true, Some(3));

    let facts = storage_health::partition_health_facts(&disks, Some(&snapshot));
    assert_eq!(facts.len(), 2);
    assert_eq!(facts[0].disk_device_id, "disk:wwid:nvme0n1");
    assert!(
        facts[0].filesystem.is_none(),
        "a partition whose mount was not observed carries no filesystem fact"
    );
    let health = facts[1]
        .filesystem
        .expect("the mounted partition resolves its filesystem fact");
    assert_eq!(health.read_only, Some(true));
    assert_eq!(health.error_count, Some(3));
    assert_eq!(health.status, FilesystemHealthStatus::ReadOnly);
}

#[test]
fn an_unobserved_filesystem_snapshot_leaves_every_partition_without_a_fact() {
    let disks = [disk_with_partitions(vec![partition("nvme0n1p1", "/")])];
    let facts = storage_health::partition_health_facts(&disks, None);
    assert_eq!(facts.len(), 1);
    assert!(
        facts[0].filesystem.is_none(),
        "an unavailable filesystem provider must not fabricate a healthy row"
    );
}

#[test]
fn a_disk_without_partitions_projects_no_rows() {
    let disks = [disk_with_partitions(Vec::new())];
    let snapshot = filesystems("/", false, None);
    assert!(storage_health::partition_health_facts(&disks, Some(&snapshot)).is_empty());
}

#[test]
fn a_single_partition_resolves_its_filesystem_fact_directly() {
    let disks = [disk_with_partitions(vec![partition("nvme0n1p2", "/data")])];
    let snapshot = filesystems("/data", true, Some(7));
    let health =
        storage_health::partition_filesystem_health(&disks[0].partitions[0], Some(&snapshot))
            .expect("the mounted partition resolves its filesystem fact");
    assert_eq!(health.read_only, Some(true));
    assert_eq!(health.error_count, Some(7));
    assert!(
        storage_health::partition_filesystem_health(&disks[0].partitions[0], None).is_none(),
        "an unavailable filesystem provider resolves no fact"
    );
}

#[test]
fn storage_io_stall_summary_renders_disk_and_pressure_findings_compactly() {
    use crate::presentation::{storage_io_stall_rows, storage_io_stall_summary};
    use taskforest_core::core::metrics::{
        DiskScalarObservations, PressureWindow, ResourcePressure, ScalarObservation,
        SystemPressureSnapshot,
    };
    use taskmanager_application::i18n::t;

    let mut disk = DiskMetrics::new("nvme0n1");
    assert_eq!(
        storage_io_stall_summary(&disk, &SystemPressureSnapshot::default()),
        None,
        "a clean or unmeasured disk raises no stall line"
    );
    assert!(
        storage_io_stall_rows(&disk, &SystemPressureSnapshot::default()).is_empty(),
        "a clean or unmeasured disk raises no detail rows"
    );
    disk.apply_scalar_observations(DiskScalarObservations {
        average_queue_depth: ScalarObservation::available(3.25, 1),
        response_time_ms: ScalarObservation::available(240.0, 1),
        service_time_ms: ScalarObservation::available(1.8, 1),
        active_time_pct: ScalarObservation::available(12.7, 1),
        ..Default::default()
    });
    assert_eq!(
        storage_io_stall_summary(&disk, &SystemPressureSnapshot::default()),
        Some(format!(
            "nvme0n1 {} 3.25 · {} 240.0 ms",
            t("disk.stall_queue_backlog"),
            t("disk.stall_response_latency")
        )),
        "per-disk findings name the device once and quote observed values"
    );
    assert_eq!(
        storage_io_stall_rows(&disk, &SystemPressureSnapshot::default()),
        vec![
            (
                t("disk.stall_queue_backlog").to_owned(),
                "nvme0n1 3.25".to_owned()
            ),
            (
                t("disk.stall_response_latency").to_owned(),
                "nvme0n1 240.0 ms".to_owned()
            ),
        ],
        "detail rows pair each localized stall kind with its source and reading"
    );
    let pressure = SystemPressureSnapshot {
        io: ScalarObservation::available(
            ResourcePressure::new(
                PressureWindow::new(1.0, 0.0, 0.0, 0),
                PressureWindow::new(12.5, 0.0, 0.0, 0),
            ),
            1,
        ),
        ..Default::default()
    };
    assert_eq!(
        storage_io_stall_summary(&disk, &pressure),
        Some(format!(
            "{} {} 12.5% · nvme0n1 {} 3.25 · {} 240.0 ms",
            t("disk.host_storage"),
            t("disk.stall_full_pressure"),
            t("disk.stall_queue_backlog"),
            t("disk.stall_response_latency")
        )),
        "host pressure leads the ordered disk findings"
    );
    let rows = storage_io_stall_rows(&disk, &pressure);
    assert_eq!(
        rows[0],
        (
            t("disk.stall_full_pressure").to_owned(),
            format!("{} 12.5%", t("disk.host_storage"))
        ),
        "the PSI pressure row identifies the host as its source"
    );
}

#[test]
fn filesystem_lock_latency_derives_metadata_and_inode_waits() {
    use crate::presentation::{filesystem_lock_latency_rows, filesystem_lock_latency_summary};
    use taskforest_core::core::metrics::{DiskScalarObservations, ScalarObservation};
    use taskmanager_application::i18n::t;

    let mut disk = DiskMetrics::new("nvme0n1");
    assert_eq!(filesystem_lock_latency_summary(&disk), None);
    assert!(filesystem_lock_latency_rows(&disk).is_empty());
    disk.apply_scalar_observations(DiskScalarObservations {
        response_time_ms: ScalarObservation::available(240.0, 1),
        service_time_ms: ScalarObservation::available(1.8, 1),
        average_queue_depth: ScalarObservation::available(3.25, 1),
        ..Default::default()
    });
    let metadata_wait = 240.0_f32 - 1.8_f32;
    let inode_wait = 3.25_f32 * 1.8_f32;
    assert_eq!(
        filesystem_lock_latency_summary(&disk),
        Some(format!(
            "nvme0n1 {} {metadata_wait:.1} ms · {} {inode_wait:.1} ms",
            t("disk.metadata_lock_wait"),
            t("disk.inode_lock_wait")
        )),
        "summary names the device and both derived lock waits"
    );
    assert_eq!(
        filesystem_lock_latency_rows(&disk),
        vec![
            (
                t("disk.metadata_lock_wait").to_owned(),
                format!("{metadata_wait:.1} ms")
            ),
            (
                t("disk.inode_lock_wait").to_owned(),
                format!("{inode_wait:.1} ms")
            ),
        ],
        "detail rows pair each localized lock estimate with its derived wait"
    );
    let mut clean = DiskMetrics::new("sda");
    clean.apply_scalar_observations(DiskScalarObservations {
        response_time_ms: ScalarObservation::available(6.0, 1),
        service_time_ms: ScalarObservation::available(2.0, 1),
        average_queue_depth: ScalarObservation::available(1.0, 1),
        ..Default::default()
    });
    assert_eq!(filesystem_lock_latency_summary(&clean), None);
    assert!(filesystem_lock_latency_rows(&clean).is_empty());
}
