use super::*;
use crate::core::device_state::DeviceState;

fn region(start: u64, end: u64, perms: &str, pathname: Option<&str>) -> MemoryRegion {
    let mut chars = perms.chars();
    MemoryRegion {
        start,
        end,
        readable: chars.next() == Some('r'),
        writable: chars.next() == Some('w'),
        executable: chars.next() == Some('x'),
        shared: chars.next() == Some('s'),
        file_offset: 0,
        inode: 7,
        pathname: pathname.map(ToOwned::to_owned),
    }
}

fn maps(
    observed_at_ms: u64,
    regions: Vec<MemoryRegion>,
    truncated_count: u64,
) -> ProcessMemoryMaps {
    ProcessMemoryMaps {
        state: DeviceState::healthy(observed_at_ms),
        regions,
        truncated_count,
        rollup: None,
        string_probe: None,
    }
}

fn identity(pid: u32, start_token: u64) -> ProcessIdentity {
    ProcessIdentity { pid, start_token }
}

#[test]
fn diff_classifies_added_permission_mutations_and_released_regions() {
    let previous = maps(
        1_000,
        vec![
            region(0x1000, 0x2000, "r-xp", Some("/bin/app")),
            region(0x3000, 0x4000, "rw-p", Some("[heap]")),
            region(0x5000, 0x6000, "r--p", Some("/usr/lib/old.so")),
        ],
        0,
    );
    let current = maps(
        2_000,
        vec![
            region(0x1000, 0x2000, "rwxp", Some("/bin/app")),
            region(0x3000, 0x4000, "rw-p", Some("[heap]")),
            region(0x7000, 0x8000, "rwxs", Some("/dev/shm/new")),
        ],
        0,
    );
    let diff = diff_vma_snapshots(&previous, &current);
    assert!(diff.complete);
    assert_eq!(diff.added.len(), 1);
    assert_eq!(diff.added[0].start, 0x7000);
    assert_eq!(diff.permission_mutations.len(), 1);
    assert_eq!(diff.permission_mutations[0].region.start, 0x1000);
    assert!(diff.permission_mutations[0].region.writable);
    assert!(!diff.permission_mutations[0].previous_permissions.writable);
    assert_eq!(diff.released.len(), 1);
    assert_eq!(diff.released[0].start, 0x5000);
    assert_eq!(diff.total_changes(), 3);
    assert!(!diff.is_empty());

    let changed_path = diff_vma_snapshots(
        &maps(
            1_000,
            vec![region(0x1000, 0x2000, "r-xp", Some("/bin/a"))],
            0,
        ),
        &maps(
            2_000,
            vec![region(0x1000, 0x2000, "r-xp", Some("/bin/b"))],
            0,
        ),
    );
    assert_eq!(changed_path.added.len(), 1);
    assert_eq!(changed_path.released.len(), 1);
    assert!(changed_path.permission_mutations.is_empty());
}

#[test]
fn diff_marks_truncated_snapshots_incomplete_without_hiding_visible_changes() {
    let previous = maps(1_000, vec![region(0x1000, 0x2000, "r-xp", None)], 4);
    let current = maps(
        2_000,
        vec![
            region(0x1000, 0x2000, "r-xp", None),
            region(0x3000, 0x4000, "rw-p", None),
        ],
        0,
    );
    let diff = diff_vma_snapshots(&previous, &current);
    assert!(!diff.complete);
    assert_eq!(diff.added.len(), 1);
    assert_eq!(diff.released.len(), 0);
}

#[test]
fn tracker_requires_same_identity_second_newer_snapshot() {
    let mut tracker = VmaSnapshotTracker::default();
    let first = maps(1_000, vec![region(0x1000, 0x2000, "r-xp", None)], 0);
    assert_eq!(
        tracker.observe(identity(42, 9), &first),
        Some(VmaSnapshotState::BaselineOnly)
    );
    assert_eq!(tracker.state(), Some(&VmaSnapshotState::BaselineOnly));

    let duplicate = tracker.observe(identity(42, 9), &first);
    assert_eq!(duplicate, Some(VmaSnapshotState::BaselineOnly));

    let second = maps(2_000, vec![region(0x1000, 0x2000, "rwxp", None)], 0);
    let Some(VmaSnapshotState::Compared(diff)) = tracker.observe(identity(42, 9), &second) else {
        panic!("a newer same-identity snapshot projects a diff");
    };
    assert_eq!(diff.permission_mutations.len(), 1);
    assert!(diff.complete);

    let older = maps(1_500, vec![region(0x1000, 0x2000, "r-xp", None)], 0);
    let after_older = tracker.observe(identity(42, 9), &older);
    assert!(matches!(after_older, Some(VmaSnapshotState::Compared(_))));

    let different_pid = tracker.observe(identity(43, 9), &second);
    assert_eq!(different_pid, Some(VmaSnapshotState::BaselineOnly));

    let reused_pid = tracker.observe(identity(42, 10), &second);
    assert_eq!(reused_pid, Some(VmaSnapshotState::BaselineOnly));
}

#[test]
fn tracker_rejects_unhealthy_and_timestampless_snapshots() {
    let mut tracker = VmaSnapshotTracker::default();
    let healthy = maps(1_000, vec![region(0x1000, 0x2000, "r-xp", None)], 0);
    tracker.observe(identity(42, 9), &healthy);
    let mut stale = healthy.clone();
    stale.state = DeviceState {
        status: DeviceStatus::Stale,
        last_success_ms: Some(2_000),
    };
    assert_eq!(tracker.observe(identity(42, 9), &stale), None);
    assert_eq!(tracker.state(), None);

    let mut missing_time = healthy;
    missing_time.state = DeviceState {
        status: DeviceStatus::Healthy,
        last_success_ms: None,
    };
    assert_eq!(tracker.observe(identity(42, 9), &missing_time), None);
    assert_eq!(tracker.state(), None);
}
