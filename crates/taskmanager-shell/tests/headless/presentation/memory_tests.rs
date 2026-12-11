use super::*;
use taskforest_core::core::ScalarObservation;
use taskforest_core::core::metrics::{
    FdPoolReadout, MemoryMetrics, MemoryOptionalObservations, MemoryScalarObservations,
    MessageQueueInventory, SysvMessageQueue,
};

#[test]
fn the_shared_used_rate_floor_matches_the_legacy_predicate() {
    for step in -100_i16..=100 {
        let rate = f32::from(step) * 0.01;
        assert_eq!(
            memory_usage_rate_is_visible(rate),
            rate.abs() >= 0.05,
            "{rate}"
        );
    }
    assert!(!memory_usage_rate_is_visible(f32::NAN));
    assert!(!memory_usage_rate_is_visible(f32::INFINITY));
    assert!(!memory_usage_rate_is_visible(f32::NEG_INFINITY));
    assert!(memory_usage_rate_is_visible(0.05));
    assert!(memory_usage_rate_is_visible(-0.05));
}

fn oom_fixture(total: u64, available: u64, direct_scan: u64, swap_in: u64) -> MemoryMetrics {
    MemoryMetrics::from_observations(
        MemoryScalarObservations {
            total_bytes: ScalarObservation::available(total, 100),
            available_bytes: ScalarObservation::available(available, 100),
            direct_scan_pages_per_sec: ScalarObservation::available(direct_scan, 100),
            swap_in_bytes_per_sec: ScalarObservation::available(swap_in, 100),
            ..Default::default()
        },
        MemoryOptionalObservations::default(),
    )
}

#[test]
fn oom_warning_requires_scarce_memory_scanning_and_swap_in_together() {
    assert_eq!(
        oom_imminent_warning(&oom_fixture(1000, 40, 500, 100)).as_deref(),
        Some(i18n::t("mem.oom_warning")),
        "at most 5% available with direct scanning and swap-in warns"
    );
    assert_eq!(
        oom_imminent_warning(&oom_fixture(1000, 50, 1, 1)).as_deref(),
        Some(i18n::t("mem.oom_warning")),
        "the 5% boundary still warns"
    );
    assert_eq!(
        oom_imminent_warning(&oom_fixture(1000, 51, 1, 1)).as_deref(),
        Some(i18n::t("mem.oom_watch")),
        "just above 5% watches instead"
    );
    assert_eq!(
        oom_imminent_warning(&oom_fixture(1000, 100, 0, 1)).as_deref(),
        Some(i18n::t("mem.oom_watch")),
        "swap-in alone at the 10% boundary watches"
    );
}

#[test]
fn oom_verdict_stays_absent_without_stress_signals_or_facts() {
    assert_eq!(
        oom_imminent_warning(&oom_fixture(1000, 40, 0, 0)),
        None,
        "scarce but idle memory is not an OOM verdict"
    );
    assert_eq!(
        oom_imminent_warning(&oom_fixture(1000, 500, 500, 100)),
        None,
        "ample available memory never warns"
    );
    assert_eq!(
        oom_imminent_warning(&oom_fixture(1000, 101, 500, 100)),
        None,
        "above the watch ratio the signals alone do not verdict"
    );
    let facts_missing = MemoryMetrics::from_observations(
        MemoryScalarObservations::default(),
        MemoryOptionalObservations::default(),
    );
    assert_eq!(
        oom_imminent_warning(&facts_missing),
        None,
        "unavailable facts yield no verdict, never a fabricated one"
    );
}

fn msg_inventory(bytes: u64, max_bytes: Option<u64>) -> MessageQueueInventory {
    MessageQueueInventory {
        sysv: vec![SysvMessageQueue {
            key: 1,
            id: 7,
            perms: 0o600,
            bytes,
            depth: 4,
            last_sender_pid: None,
            last_receiver_pid: None,
            creator_uid: 1000,
        }],
        posix_names: Vec::new(),
        max_queues: None,
        max_bytes,
        max_msg_bytes: None,
    }
}

#[test]
fn ipc_saturation_uses_the_worst_participating_channel_ratio() {
    let calm = msg_inventory(512, Some(16_384));
    assert_eq!(
        ipc_buffer_saturation(&calm, None),
        None,
        "a queue at ~3% of its ceiling is calm"
    );
    let pressured = msg_inventory(13_000, Some(16_384));
    assert_eq!(
        ipc_buffer_saturation(&pressured, None).as_deref(),
        Some(i18n::t("mem.ipc_pressure")),
        "a queue near 79% of its ceiling reports pressure"
    );
    let saturated_fd = FdPoolReadout {
        allocated: 950_000,
        unused: 0,
        max: 1_048_576,
    };
    assert_eq!(
        ipc_buffer_saturation(&calm, Some(saturated_fd)).as_deref(),
        Some(i18n::t("mem.ipc_saturated")),
        "the FD pool past 90% saturates even when queues are calm"
    );
    let boundary = FdPoolReadout {
        allocated: 9,
        unused: 0,
        max: 10,
    };
    assert_eq!(
        ipc_buffer_saturation(&MessageQueueInventory::default(), Some(boundary)).as_deref(),
        Some(i18n::t("mem.ipc_saturated")),
        "exactly 90% filling saturates"
    );
    let watch_boundary = FdPoolReadout {
        allocated: 3,
        unused: 0,
        max: 4,
    };
    assert_eq!(
        ipc_buffer_saturation(&MessageQueueInventory::default(), Some(watch_boundary)).as_deref(),
        Some(i18n::t("mem.ipc_pressure")),
        "exactly 75% filling pressures"
    );
}

#[test]
fn ipc_saturation_stays_absent_without_known_ceilings() {
    let unbounded = msg_inventory(1_000_000, None);
    assert_eq!(
        ipc_buffer_saturation(&unbounded, None),
        None,
        "a queue without a known ceiling cannot saturate by ratio"
    );
    assert_eq!(
        ipc_buffer_saturation(&MessageQueueInventory::default(), None),
        None,
        "no inventory, no verdict"
    );
}
