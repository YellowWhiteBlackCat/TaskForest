use super::*;
use taskforest_core::core::process_telemetry::{
    ProcessIdentity, VmaSnapshotState, VmaSnapshotTracker, diff_vma_snapshots,
};
use taskforest_core::core::{DeviceState, DeviceStatus};

#[cfg(target_os = "linux")]
#[test]
#[ignore = "host-dependent: reads the live /proc/self/maps table"]
fn live_proc_maps_feeds_vma_snapshot_diff() {
    let first = collect_memory_maps_from_proc_dir(Path::new("/proc/self"), 1_000);
    assert_eq!(first.state.status, DeviceStatus::Healthy);
    assert!(
        !first.regions.is_empty(),
        "live process exposes mapped regions"
    );
    assert!(first.regions.len() <= MAX_MEMORY_REGIONS);
    assert!(
        first.regions.iter().all(|region| region.start < region.end),
        "every live region carries an ordered address range"
    );

    let mut current = collect_memory_maps_from_proc_dir(Path::new("/proc/self"), 2_000);
    assert_eq!(current.state.status, DeviceStatus::Healthy);
    let live_diff = diff_vma_snapshots(&first, &current);
    assert!(
        live_diff.complete,
        "two consecutive live maps reads produce a complete comparison"
    );

    let identity = ProcessIdentity {
        pid: std::process::id(),
        start_token: 1,
    };
    let mut tracker = VmaSnapshotTracker::default();
    assert_eq!(
        tracker.observe(identity, &first),
        Some(VmaSnapshotState::BaselineOnly)
    );
    let Some(VmaSnapshotState::Compared(diff)) = tracker.observe(identity, &current) else {
        panic!("second live snapshot projects a comparison");
    };
    assert!(diff.complete);

    let mapping = first.regions[0].clone();
    let mut added = mapping.clone();
    added.start = 0x1000;
    added.end = 0x2000;
    added.file_offset = 0;
    current.regions.push(added.clone());
    current.state = DeviceState::healthy(3_000);
    let changed = diff_vma_snapshots(&first, &current);
    assert!(changed.complete);
    assert!(
        changed.added.contains(&added),
        "the newly appended live region projects as an addition"
    );
}
