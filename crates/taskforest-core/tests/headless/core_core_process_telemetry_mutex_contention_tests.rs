use super::*;
use crate::core::device_state::DeviceState;
use crate::core::process_telemetry::{FutexWaitParameters, ProcessThreadInfo, ThreadState};

fn thread(tid: u32, uaddr: Option<u64>) -> ProcessThreadInfo {
    ProcessThreadInfo {
        tid,
        comm: format!("worker-{tid}"),
        state: ThreadState::Sleep,
        cpu_time_secs: None,
        cpu_percent: None,
        wchan: uaddr.map(|_| "futex_wait".to_owned()),
        run_queue_wait_ns: None,
        wait_kind: None,
        voluntary_context_switches: None,
        involuntary_context_switches: None,
        nice: None,
        cpu_affinity: None,
        futex_wait: uaddr.map(|uaddr| FutexWaitParameters {
            uaddr,
            op: 0x80,
            value: 1,
        }),
    }
}

fn threads(now_ms: u64, waits: &[(u32, Option<u64>)]) -> ProcessThreads {
    ProcessThreads {
        state: DeviceState::healthy(now_ms),
        threads: waits
            .iter()
            .map(|&(tid, uaddr)| thread(tid, uaddr))
            .collect(),
        ..ProcessThreads::default()
    }
}

fn identity(pid: u32, start_token: u64) -> ProcessIdentity {
    ProcessIdentity { pid, start_token }
}

#[test]
fn tracker_accumulates_sampled_wait_per_futex_address_and_ranks_entries() {
    let mut tracker = MutexContentionTracker::default();
    let first = threads(
        1_000,
        &[(7, Some(0x2000)), (8, Some(0x1000)), (9, Some(0x1000))],
    );
    let baseline = tracker
        .observe(identity(42, 5), &first)
        .expect("first healthy observation builds a baseline");
    assert_eq!(baseline.sampled_intervals, 0);
    assert_eq!(baseline.total_sampled_wait_ms(), 0);
    assert_eq!(baseline.total_active_waiters(), 3);
    assert_eq!(baseline.entries.len(), 2);

    let second = threads(
        2_000,
        &[(7, Some(0x2000)), (8, Some(0x1000)), (9, Some(0x1000))],
    );
    let after = tracker
        .observe(identity(42, 5), &second)
        .expect("second observation projects");
    assert_eq!(after.sampled_intervals, 1);
    assert_eq!(after.entries[0].uaddr, 0x1000);
    assert_eq!(after.entries[0].sampled_wait_ms, 2_000);
    assert_eq!(after.entries[0].longest_wait_ms, 1_000);
    assert_eq!(after.entries[0].active_waiters, 2);
    assert_eq!(after.entries[1].uaddr, 0x2000);
    assert_eq!(after.entries[1].sampled_wait_ms, 1_000);
    assert_eq!(after.total_sampled_wait_ms(), 3_000);

    let changed = threads(
        3_500,
        &[(7, Some(0x2000)), (9, Some(0x1000)), (10, Some(0x1000))],
    );
    let projection = tracker
        .observe(identity(42, 5), &changed)
        .expect("thread turnover projects");
    assert_eq!(projection.sampled_intervals, 2);
    let old = projection
        .entries
        .iter()
        .find(|entry| entry.uaddr == 0x1000)
        .expect("old address retained");
    assert_eq!(old.sampled_wait_ms, 2_000 + 1_500);
    assert_eq!(old.longest_wait_ms, 2_500);
    assert_eq!(old.active_waiters, 2);
    let long = projection
        .entries
        .iter()
        .find(|entry| entry.uaddr == 0x2000)
        .expect("other address retained");
    assert_eq!(long.sampled_wait_ms, 1_000 + 1_500);
    assert_eq!(long.longest_wait_ms, 2_500);
    assert_eq!(long.active_waiters, 1);
}

#[test]
fn tracker_ignores_rollback_duplicate_unhealthy_and_new_identity() {
    let mut tracker = MutexContentionTracker::default();
    let waiting = threads(1_000, &[(7, Some(0x4000))]);
    tracker.observe(identity(42, 5), &waiting);
    let duplicate = tracker.observe(identity(42, 5), &waiting);
    assert_eq!(
        duplicate
            .expect("duplicate snapshot still projects")
            .sampled_intervals,
        0
    );
    let older = threads(500, &[(7, Some(0x4000))]);
    let rollback = tracker.observe(identity(42, 5), &older);
    assert_eq!(
        rollback
            .expect("rolled-back snapshot still projects")
            .sampled_intervals,
        0
    );
    let newer = threads(2_000, &[(7, Some(0x4000))]);
    assert_eq!(
        tracker
            .observe(identity(42, 5), &newer)
            .expect("newer snapshot")
            .sampled_intervals,
        1
    );

    let mut stale = newer.clone();
    stale.state = DeviceState {
        status: DeviceStatus::Stale,
        last_success_ms: Some(3_000),
    };
    assert_eq!(tracker.observe(identity(42, 5), &stale), None);
    assert_eq!(tracker.projection(), None);
    assert_eq!(
        tracker
            .observe(identity(42, 6), &newer)
            .expect("new identity")
            .sampled_intervals,
        0
    );
    assert_eq!(
        tracker
            .observe(identity(43, 6), &newer)
            .expect("new pid")
            .sampled_intervals,
        0
    );
}

#[test]
fn tracker_bounds_tracked_addresses() {
    let mut tracker = MutexContentionTracker::default();
    let waits: Vec<_> = (0..(MAX_TRACKED_MUTEX_WORDS as u32 + 5))
        .map(|index| (index + 1, Some(0x1000 + u64::from(index))))
        .collect();
    let baseline = tracker
        .observe(identity(42, 5), &threads(1_000, &waits))
        .expect("baseline");
    assert_eq!(baseline.entries.len(), MAX_TRACKED_MUTEX_WORDS);
    assert_eq!(
        baseline.entries.iter().map(|entry| entry.uaddr).max(),
        Some(0x1000 + MAX_TRACKED_MUTEX_WORDS as u64 - 1)
    );
    let projection = tracker
        .observe(identity(42, 5), &threads(2_000, &waits))
        .expect("second sample");
    assert_eq!(projection.entries.len(), MAX_TRACKED_MUTEX_WORDS);
    assert!(
        projection
            .entries
            .iter()
            .all(|entry| entry.sampled_wait_ms == 1_000)
    );
}
