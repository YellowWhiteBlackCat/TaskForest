use super::*;
use taskforest_core::FilesystemBackingKind;

const MOUNTINFO: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/proc_mountinfo.txt"
));

#[test]
fn mountinfo_preserves_read_only_and_unknown_integrity() {
    let filesystems = parse_mountinfo(MOUNTINFO, 100);
    assert_eq!(filesystems.len(), 3);
    assert_eq!(filesystems[0].mount_point, Path::new("/"));
    assert_eq!(filesystems[0].read_only, Some(false));
    assert_eq!(filesystems[1].status, FilesystemHealthStatus::ReadOnly);
    assert_eq!(filesystems[2].mount_point, Path::new("/media/My Disk"));
    assert_eq!(filesystems[2].error_count, None);
    assert_eq!(
        filesystems[2].integrity_state.status,
        DeviceStatus::Unsupported
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ext4_error_counter_is_typed_and_missing_counter_stays_none() {
    let root = crate::test_support::repo_temp_dir().join(format!(
        "tm-storage-health-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(root.join("sys/ext4/nvme0n1p2")).unwrap();
    std::fs::write(root.join("mountinfo"), MOUNTINFO).unwrap();
    std::fs::write(root.join("sys/ext4/nvme0n1p2/errors_count"), "3\n").unwrap();
    let snapshot = collect_filesystem_health_from(&root.join("mountinfo"), &root.join("sys"), 500);
    assert_eq!(snapshot.filesystems[0].error_count, Some(3));
    assert_eq!(
        snapshot.filesystems[0].status,
        FilesystemHealthStatus::ErrorsReported
    );
    assert_eq!(snapshot.filesystems[2].error_count, None);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn btrfs_and_xfs_health_parsers_preserve_zero_and_reported_errors() {
    assert_eq!(
        parse_btrfs_error_stats(
            "write_errs 0\nread_errs 2\nflush_errs 0\ncorruption_errs 1\ngeneration_errs 0\n"
        ),
        Some(3)
    );
    assert_eq!(parse_btrfs_error_stats("not-a-counter 9\n"), None);
    assert_eq!(
        parse_xfs_health_output("Health Status: 1/1 checked, 0 warnings\nfilesystem: healthy\n"),
        Some(0)
    );
    assert_eq!(
        parse_xfs_health_output("AG 0 metadata is sick\n2 warnings\n"),
        Some(3)
    );
    assert_eq!(
        parse_xfs_health_output("unrecognised provider output"),
        None
    );
}

#[test]
fn mount_sources_are_classified_by_filesystem_topology() {
    let filesystems = parse_mountinfo(
        "1 1 0:1 / / rw - overlay overlay rw\n2 1 0:2 / /tmp rw - tmpfs tmpfs rw\n3 1 0:3 / /home rw - btrfs /dev/nvme0n1p2 rw\n4 1 0:4 / /net rw - nfs server:/export rw\n5 1 0:5 / /var rw - ext4 /dev/sda1 rw\n",
        1,
    );
    assert_eq!(
        filesystems
            .iter()
            .map(|filesystem| filesystem.backing_kind)
            .collect::<Vec<_>>(),
        vec![
            FilesystemBackingKind::Overlay,
            FilesystemBackingKind::Tmpfs,
            FilesystemBackingKind::BtrfsSubvolume,
            FilesystemBackingKind::Network,
            FilesystemBackingKind::PhysicalBlock,
        ]
    );
}

#[cfg(target_os = "linux")]
#[test]
fn btrfs_sysfs_error_stats_are_aggregated_without_a_privileged_command() {
    let root = crate::test_support::repo_temp_dir().join(format!(
        "tm-btrfs-health-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let fs = root.join("sys/btrfs/fixture-fsid");
    std::fs::create_dir_all(fs.join("devices/nvme0n1p2")).unwrap();
    std::fs::create_dir_all(fs.join("devinfo/1")).unwrap();
    std::fs::write(
        fs.join("devinfo/1/error_stats"),
        "write_errs 1\nread_errs 2\nflush_errs 0\ncorruption_errs 0\ngeneration_errs 0\n",
    )
    .unwrap();
    std::fs::write(
        root.join("mountinfo"),
        "36 25 259:2 / / rw,relatime - btrfs /dev/nvme0n1p2 rw\n",
    )
    .unwrap();
    let snapshot = collect_filesystem_health_from(&root.join("mountinfo"), &root.join("sys"), 700);
    assert_eq!(snapshot.filesystems[0].error_count, Some(3));
    assert_eq!(
        snapshot.filesystems[0].status,
        FilesystemHealthStatus::ErrorsReported
    );
    assert_eq!(
        snapshot.filesystems[0].integrity_state,
        DeviceState::healthy(700)
    );
    std::fs::remove_dir_all(root).ok();
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "host-dependent: reads the live mountinfo and statvfs table"]
fn live_filesystem_health_feeds_inode_depletion_observations() {
    use taskforest_core::core::storage_depletion::{
        StorageDepletionTracker, storage_depletion_observations,
    };

    let now = 1_700_000_000_000;
    let snapshot = collect_filesystem_health(now);
    let observations = storage_depletion_observations(&snapshot, &[]);
    assert!(
        !observations.is_empty(),
        "live mountinfo yields at least one filesystem observation"
    );
    let inode_observations: Vec<_> = observations
        .iter()
        .filter(|observation| observation.inodes.is_some())
        .collect();
    assert!(
        !inode_observations.is_empty(),
        "at least one live filesystem exposes inode counts: {observations:?}"
    );
    let mut tracker = StorageDepletionTracker::default();
    tracker.replace_observations(&observations);
    for observation in inode_observations {
        let projection = tracker
            .projection_for(Path::new(&observation.mount_point))
            .expect("live axis projects");
        let inodes = projection.inodes.expect("observed inode axis");
        assert!(inodes.capacity > 0);
        assert!(inodes.used <= inodes.capacity);
        assert_eq!(inodes.observed_at_ms, now);
        assert_eq!(
            inodes.rate_per_hour, None,
            "a single live sample remains typed as collecting history"
        );
        assert_eq!(inodes.hours_remaining, None);
    }
}
