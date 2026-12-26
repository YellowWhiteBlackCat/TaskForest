use super::*;
use crate::core::metrics::OptionalObservation;

fn scalar_truth(total: u64, used: u64, at_ms: u64) -> MemoryScalarObservations {
    MemoryScalarObservations {
        total_bytes: ScalarObservation::available(total, at_ms),
        used_bytes: ScalarObservation::available(used, at_ms),
        available_bytes: ScalarObservation::available(total.saturating_sub(used), at_ms),
        swap_total_bytes: ScalarObservation::available(0, at_ms),
        swap_used_bytes: ScalarObservation::available(0, at_ms),
        used_rate_mib_per_sec: ScalarObservation::available(0.0, at_ms),
        ..Default::default()
    }
}

#[test]
fn typed_memory_scalars_distinguish_real_zero_from_unavailable() {
    let observed = MemoryMetrics::from_observations(scalar_truth(0, 0, 10), Default::default());
    assert_eq!(observed.current_total_bytes(), Some(0));
    assert_eq!(observed.current_used_bytes(), Some(0));
    assert_eq!(observed.current_used_rate_mib_per_sec(), Some(0.0));

    let unavailable = MemoryMetrics::from_observations(
        MemoryScalarObservations::unavailable(FailureKind::PermissionDenied),
        MemoryOptionalObservations::unavailable(FailureKind::PermissionDenied),
    );
    assert_eq!(unavailable.current_total_bytes(), None);
    assert_eq!(unavailable.current_used_bytes(), None);
    assert_eq!(unavailable.current_used_rate_mib_per_sec(), None);
}

/// The swap percentage is a RATIO, so it needs two observed facts and a
/// trustworthy denominator: a swap capacity of zero has no percentage, and
/// a missing swap observation stays missing rather than becoming 0%.
///
/// This is the only coverage of `swap_percentage_observed`; without it the
/// ratio's denominator guard and its `None` branches are unproven.
#[test]
fn swap_percentage_needs_an_observed_capacity_and_never_invents_a_ratio() {
    let swap_truth = |total: u64, used: u64| {
        MemoryMetrics::from_observations(
            MemoryScalarObservations {
                swap_total_bytes: ScalarObservation::available(total, 10),
                swap_used_bytes: ScalarObservation::available(used, 10),
                ..Default::default()
            },
            Default::default(),
        )
    };

    // A real ratio: 2 of 10 swap bytes in use is 20%.
    assert_eq!(swap_truth(10, 2).swap_percentage_observed(), Some(20.0));
    // A full swap is 100%, an empty one 0% — both are REAL observations.
    assert_eq!(swap_truth(10, 10).swap_percentage_observed(), Some(100.0));
    assert_eq!(swap_truth(10, 0).swap_percentage_observed(), Some(0.0));
    // A zero capacity has NO percentage: the denominator is untrustworthy,
    // so the ratio stays missing instead of becoming a division by zero.
    assert_eq!(swap_truth(0, 0).swap_percentage_observed(), None);
    // A missing capacity is missing too, never a fabricated 0%.
    let no_capacity = MemoryMetrics::from_observations(
        MemoryScalarObservations {
            swap_used_bytes: ScalarObservation::available(5, 10),
            ..Default::default()
        },
        Default::default(),
    );
    assert_eq!(no_capacity.swap_percentage_observed(), None);
    // A missing used figure keeps the ratio missing as well.
    let no_used = MemoryMetrics::from_observations(
        MemoryScalarObservations {
            swap_total_bytes: ScalarObservation::available(10, 10),
            ..Default::default()
        },
        Default::default(),
    );
    assert_eq!(no_used.swap_percentage_observed(), None);
    // An unavailable swap group stays unavailable — never a silent 0%.
    let denied = MemoryMetrics::from_observations(
        MemoryScalarObservations::unavailable(FailureKind::PermissionDenied),
        MemoryOptionalObservations::unavailable(FailureKind::PermissionDenied),
    );
    assert_eq!(denied.swap_percentage_observed(), None);
}

/// The physical-memory percentage shares the ratio's shape: it needs an
/// observed capacity and reports a missing ratio as missing.
#[test]
fn used_percentage_needs_an_observed_capacity() {
    let physical = |total: u64, used: u64| {
        MemoryMetrics::from_observations(
            MemoryScalarObservations {
                total_bytes: ScalarObservation::available(total, 10),
                used_bytes: ScalarObservation::available(used, 10),
                ..Default::default()
            },
            Default::default(),
        )
    };

    assert_eq!(physical(100, 40).used_percentage_observed(), Some(40.0));
    assert_eq!(physical(0, 0).used_percentage_observed(), None);
}

#[test]
fn legacy_only_wire_hydrates_when_total_is_a_trustworthy_denominator() {
    let memory: MemoryMetrics = serde_json::from_value(serde_json::json!({
        "total_bytes": 100,
        "used_bytes": 40,
        "available_bytes": 60,
        "swap_total_bytes": 10,
        "swap_used_bytes": 2,
        "cached_bytes": 0,
        "mem_used_rate_mbps": 1.5
    }))
    .expect("legacy memory payload should hydrate canonical observations");

    assert_eq!(memory.current_total_bytes(), Some(100));
    assert_eq!(memory.used_percentage_observed(), Some(40.0));
    assert_eq!(memory.current_cached_bytes(), Some(0));
    assert_eq!(memory.current_used_rate_mib_per_sec(), Some(1.5));
}

#[test]
fn typed_only_wire_round_trips_without_legacy_keys() {
    let scalar = scalar_truth(100, 25, 10);
    let optional = MemoryOptionalObservations {
        modules: MemoryModuleObservations {
            speed_mhz: OptionalObservation::present(8_533, 10),
            module_type: OptionalObservation::present("LPDDR5".into(), 10),
            ..Default::default()
        },
        ..Default::default()
    };
    let memory: MemoryMetrics = serde_json::from_value(serde_json::json!({
        "scalar_observations": scalar,
        "optional_observations": optional
    }))
    .expect("typed-only memory payload should deserialize");

    assert_eq!(memory.current_total_bytes(), Some(100));
    assert_eq!(memory.current_used_bytes(), Some(25));
    assert_eq!(memory.current_speed_mhz(), Some(8_533));
    assert_eq!(memory.current_module_type(), Some("LPDDR5"));
}

#[test]
fn typed_failure_wins_over_conflicting_legacy_success() {
    let memory: MemoryMetrics = serde_json::from_value(serde_json::json!({
        "total_bytes": 100,
        "used_bytes": 40,
        "cached_bytes": 99,
        "scalar_observations": MemoryScalarObservations::unavailable(
            FailureKind::TemporarilyUnavailable
        ),
        "optional_observations": MemoryOptionalObservations {
            composition: MemoryCompositionObservations {
                cached_bytes: OptionalObservation::unavailable(FailureKind::TimedOut),
                ..Default::default()
            },
            ..Default::default()
        }
    }))
    .expect("mixed memory payload should deserialize");

    assert_eq!(memory.current_total_bytes(), None);
    assert_eq!(memory.current_used_bytes(), None);
    assert_eq!(memory.current_cached_bytes(), None);
    assert_eq!(
        memory
            .optional_observations()
            .composition
            .cached_bytes
            .availability(),
        ScalarAvailability::Unavailable(FailureKind::TimedOut)
    );
}

#[test]
fn failure_and_confirmed_absence_never_serialize_as_legacy_success() {
    let metrics = MemoryMetrics::from_observations(
        MemoryScalarObservations::unavailable(FailureKind::PermissionDenied),
        MemoryOptionalObservations {
            composition: MemoryCompositionObservations {
                cached_bytes: OptionalObservation::absent(10),
                buffers_bytes: OptionalObservation::unavailable(FailureKind::Unsupported),
                ..Default::default()
            },
            ..Default::default()
        },
    );

    let wire = serde_json::to_value(metrics).expect("memory metrics should serialize");
    assert!(wire.get("total_bytes").is_none());
    assert!(wire.get("cached_bytes").is_none());
    assert!(wire.get("buffers_bytes").is_none());
}

#[test]
fn legacy_optional_values_require_a_trustworthy_memory_identity() {
    let missing_identity: MemoryMetrics =
        serde_json::from_value(serde_json::json!({ "cached_bytes": 0 }))
            .expect("legacy memory payload should deserialize");
    assert_eq!(missing_identity.current_cached_bytes(), None);

    let with_identity: MemoryMetrics = serde_json::from_value(serde_json::json!({
        "total_bytes": 1_024,
        "cached_bytes": 0
    }))
    .expect("legacy memory payload should deserialize");
    assert_eq!(with_identity.current_cached_bytes(), Some(0));
}

#[test]
fn failed_refresh_retains_scalar_and_optional_truth_only_as_stale() {
    let previous = MemoryMetrics::from_observations(
        MemoryScalarObservations {
            used_rate_mib_per_sec: ScalarObservation::available(3.5, 10),
            ..Default::default()
        },
        MemoryOptionalObservations {
            compression: MemoryCompressionObservations {
                compressed_swap_cache_enabled: OptionalObservation::absent(10),
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let mut current = MemoryMetrics::from_observations(
        MemoryScalarObservations {
            used_rate_mib_per_sec: ScalarObservation::unavailable(
                FailureKind::TemporarilyUnavailable,
            ),
            ..Default::default()
        },
        MemoryOptionalObservations {
            compression: MemoryCompressionObservations {
                compressed_swap_cache_enabled: OptionalObservation::unavailable(
                    FailureKind::PermissionDenied,
                ),
                ..Default::default()
            },
            ..Default::default()
        },
    );

    current.retain_previous_observations(&previous);

    let rate = current.scalar_observations().used_rate_mib_per_sec;
    assert_eq!(
        rate.availability(),
        ScalarAvailability::Stale(FailureKind::TemporarilyUnavailable)
    );
    assert_eq!(rate.current_value(), None);
    assert_eq!(rate.last_known_value(), Some(&3.5));
    let compressed_swap = &current
        .optional_observations()
        .compression
        .compressed_swap_cache_enabled;
    assert_eq!(
        compressed_swap.availability(),
        ScalarAvailability::Stale(FailureKind::PermissionDenied)
    );
    assert_eq!(compressed_swap.current_value(), None);
    assert_eq!(compressed_swap.last_success_ms(), Some(10));
}

#[test]
fn zfs_arc_layers_onto_reclaimable_and_availability_without_redefining_facts() {
    fn memory_with(arc: OptionalObservation<u64>) -> MemoryMetrics {
        MemoryMetrics::from_observations(
            scalar_truth(1_000, 600, 10),
            MemoryOptionalObservations {
                composition: MemoryCompositionObservations {
                    reclaimable_bytes: OptionalObservation::present(100, 10),
                    zfs_arc_bytes: arc,
                    ..Default::default()
                },
                ..Default::default()
            },
        )
    }

    // Without an ARC the projections equal the raw kernel facts.
    let without_arc = memory_with(OptionalObservation::absent(10));
    assert_eq!(without_arc.current_reclaimable_with_arc_bytes(), Some(100));
    assert_eq!(without_arc.projected_available_bytes(), Some(400));

    // With an ARC the fold sums the reclaimable family and availability
    // gains the cache — while the kernel facts stay exactly as reported.
    let with_arc = memory_with(OptionalObservation::present(300, 10));
    assert_eq!(with_arc.current_reclaimable_with_arc_bytes(), Some(400));
    assert_eq!(with_arc.projected_available_bytes(), Some(700));
    assert_eq!(with_arc.current_available_bytes(), Some(400));
    assert_eq!(with_arc.current_reclaimable_bytes(), Some(100));
    assert_eq!(with_arc.current_zfs_arc_bytes(), Some(300));

    // An unavailable kernel availability is never papered over by the ARC.
    let no_kernel_available = MemoryMetrics::from_observations(
        MemoryScalarObservations {
            available_bytes: ScalarObservation::unavailable(FailureKind::TimedOut),
            ..scalar_truth(1_000, 600, 10)
        },
        MemoryOptionalObservations {
            composition: MemoryCompositionObservations {
                zfs_arc_bytes: OptionalObservation::present(300, 10),
                ..Default::default()
            },
            ..Default::default()
        },
    );
    assert_eq!(no_kernel_available.projected_available_bytes(), None);
}

#[test]
fn compressed_swap_ratio_is_guarded_against_zero_and_missing_inputs() {
    fn compression(
        original: OptionalObservation<u64>,
        compressed: OptionalObservation<u64>,
    ) -> MemoryCompressionObservations {
        MemoryCompressionObservations {
            compressed_swap_original_bytes: original,
            compressed_swap_compressed_bytes: compressed,
            ..Default::default()
        }
    }

    let healthy = compression(
        OptionalObservation::present(3_221_225_472, 10),
        OptionalObservation::present(1_073_741_824, 10),
    );
    assert_eq!(healthy.compression_ratio(), Some(3.0));

    // A zero or unavailable denominator must not fabricate 0:1 or infinity.
    assert_eq!(
        compression(
            OptionalObservation::present(3_221_225_472, 10),
            OptionalObservation::present(0, 10),
        )
        .compression_ratio(),
        None
    );
    assert_eq!(
        compression(
            OptionalObservation::present(3_221_225_472, 10),
            OptionalObservation::unavailable(FailureKind::ProviderFault),
        )
        .compression_ratio(),
        None
    );
    // The numerator is equally required.
    assert_eq!(
        compression(
            OptionalObservation::absent(10),
            OptionalObservation::present(1_073_741_824, 10),
        )
        .compression_ratio(),
        None
    );

    // The MemoryMetrics accessor delegates to the same pure rule.
    let memory = MemoryMetrics::from_observations(
        MemoryScalarObservations::default(),
        MemoryOptionalObservations {
            compression: healthy,
            ..Default::default()
        },
    );
    assert_eq!(memory.current_compressed_swap_ratio(), Some(3.0));
}

#[test]
fn older_memory_payloads_default_the_zfs_and_mm_stat_facts_to_unknown() {
    // A payload written before these fields existed (no `zfs_arc_bytes`,
    // no mm_stat compression keys) must decode with the new facts unknown,
    // never fail, and never hydrate a fabricated zero.
    let memory = MemoryMetrics::from_observations(
        scalar_truth(1_000, 400, 10),
        MemoryOptionalObservations {
            composition: MemoryCompositionObservations {
                cached_bytes: OptionalObservation::present(100, 10),
                reclaimable_bytes: OptionalObservation::present(50, 10),
                zfs_arc_bytes: OptionalObservation::present(250, 10),
                ..Default::default()
            },
            compression: MemoryCompressionObservations {
                compressed_swap_used_bytes: OptionalObservation::present(700, 10),
                compressed_swap_original_bytes: OptionalObservation::present(2_100, 10),
                compressed_swap_compressed_bytes: OptionalObservation::present(700, 10),
                compressed_swap_memory_used_bytes: OptionalObservation::present(800, 10),
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let mut value = serde_json::to_value(&memory).expect("memory metrics serialize");
    let strip = |group: &mut serde_json::Value, keys: &[&str]| {
        for key in keys {
            group
                .as_object_mut()
                .expect("observation group serializes as an object")
                .remove(*key);
        }
    };
    strip(
        value
            .pointer_mut("/optional_observations/composition")
            .expect("composition group serializes"),
        &["zfs_arc_bytes"],
    );
    strip(
        value
            .pointer_mut("/optional_observations/compression")
            .expect("compression group serializes"),
        &[
            "compressed_swap_original_bytes",
            "compressed_swap_compressed_bytes",
            "compressed_swap_memory_used_bytes",
        ],
    );

    let decoded: MemoryMetrics =
        serde_json::from_value(value).expect("pre-ARC payload should deserialize");

    assert_eq!(decoded.current_zfs_arc_bytes(), None);
    assert_eq!(decoded.current_compressed_swap_original_bytes(), None);
    assert_eq!(decoded.current_compressed_swap_compressed_bytes(), None);
    assert_eq!(decoded.current_compressed_swap_ratio(), None);
    assert_eq!(
        decoded
            .optional_observations()
            .composition
            .zfs_arc_bytes
            .availability(),
        ScalarAvailability::Unknown
    );
    // Sibling facts from the same payload stay intact.
    assert_eq!(decoded.current_cached_bytes(), Some(100));
    assert_eq!(decoded.current_compressed_swap_used_bytes(), Some(700));
}

#[test]
fn windows_kernel_pool_observations_are_distinct_typed_facts() {
    let observed = MemoryMetrics::from_observations(
        scalar_truth(1_000, 400, 10),
        MemoryOptionalObservations {
            composition: MemoryCompositionObservations {
                paged_pool_bytes: OptionalObservation::present(640, 10),
                nonpaged_pool_bytes: OptionalObservation::present(128, 10),
                ..Default::default()
            },
            ..Default::default()
        },
    );
    assert_eq!(observed.current_paged_pool_bytes(), Some(640));
    assert_eq!(observed.current_nonpaged_pool_bytes(), Some(128));
    assert_eq!(
        observed.current_reclaimable_bytes(),
        None,
        "paged pool is not silently promoted to generic reclaimable memory"
    );
    assert_eq!(
        observed.current_inactive_bytes(),
        None,
        "non-paged pool is not silently promoted to generic inactive memory"
    );

    // A payload written before these fields existed keeps both facts unknown.
    let mut value = serde_json::to_value(&observed).expect("memory metrics serialize");
    let composition = value
        .pointer_mut("/optional_observations/composition")
        .expect("composition group serializes")
        .as_object_mut()
        .expect("composition group serializes as an object");
    composition.remove("paged_pool_bytes");
    composition.remove("nonpaged_pool_bytes");
    let decoded: MemoryMetrics =
        serde_json::from_value(value).expect("pre-pool payload should deserialize");
    assert_eq!(decoded.current_paged_pool_bytes(), None);
    assert_eq!(decoded.current_nonpaged_pool_bytes(), None);
    assert_eq!(
        decoded
            .optional_observations()
            .composition
            .paged_pool_bytes
            .availability(),
        ScalarAvailability::Unknown
    );
    assert_eq!(
        decoded
            .optional_observations()
            .composition
            .nonpaged_pool_bytes
            .availability(),
        ScalarAvailability::Unknown
    );
}

#[test]
fn shared_memory_mapping_classifier_recognizes_objects_and_deleted_suffixes() {
    use crate::core::metrics::{
        SharedMemoryMappingKind::{Memfd, Posix, Sysv},
        classify_shared_memory_mapping,
    };

    assert_eq!(
        classify_shared_memory_mapping("/dev/shm/metrics-ring"),
        Some((Posix, "metrics-ring"))
    );
    assert_eq!(
        classify_shared_memory_mapping("/dev/shm/metrics-ring (deleted)"),
        Some((Posix, "metrics-ring"))
    );
    assert_eq!(
        classify_shared_memory_mapping("/SYSV00001234 (deleted)"),
        Some((Sysv, "00001234"))
    );
    assert_eq!(
        classify_shared_memory_mapping("/memfd:telemetry-ring (deleted)"),
        Some((Memfd, "telemetry-ring"))
    );
    assert_eq!(
        classify_shared_memory_mapping("memfd:bare"),
        Some((Memfd, "bare"))
    );
    assert_eq!(classify_shared_memory_mapping("/dev/shm/sem.guard"), None);
    assert_eq!(classify_shared_memory_mapping("/dev/shm/nested/seg"), None);
    assert_eq!(classify_shared_memory_mapping("/dev/shm/"), None);
    assert_eq!(classify_shared_memory_mapping("/SYSV1234"), None);
    assert_eq!(classify_shared_memory_mapping("/SYSVzzzzzzzz"), None);
    assert_eq!(classify_shared_memory_mapping("/usr/lib/libc.so"), None);
    assert_eq!(classify_shared_memory_mapping("[heap]"), None);
}

#[test]
fn shared_memory_cross_audit_correlates_pids_and_orders_segments() {
    use crate::core::metrics::{
        SharedMemoryMappingKind::{Memfd, Posix, Sysv},
        SharedMemoryMappingReference, shared_memory_cross_audit,
    };

    let reference = |pid: u32,
                     kind: crate::core::metrics::SharedMemoryMappingKind,
                     name: &str,
                     inode: u64,
                     mapping_count: u64,
                     mapped_bytes: u64| SharedMemoryMappingReference {
        pid,
        kind,
        name: name.to_owned(),
        inode,
        mapping_count,
        mapped_bytes,
    };
    let audit = shared_memory_cross_audit(&[
        reference(4300, Memfd, "ring", 77, 1, 1_024),
        reference(4242, Memfd, "ring", 77, 2, 2_048),
        reference(4242, Posix, "metrics", 9, 1, 4_096),
        reference(4300, Posix, "metrics", 9, 2, 8_192),
        reference(4242, Sysv, "00001234", 327_681, 1, 16_384),
        reference(4300, Sysv, "00001234", 327_681, 1, 16_384),
        reference(5100, Posix, "large-single", 10, 1, 999_999),
        reference(0, Posix, "zero-pid", 11, 1, 1),
        reference(4242, Posix, "zero-count", 12, 0, 1),
    ]);

    assert_eq!(audit.truncated_count, 0);
    assert_eq!(audit.segments.len(), 4);
    assert_eq!(audit.cross_process_count(), 3);
    assert!(!audit.is_empty());
    assert_eq!(
        (audit.segments[0].kind, audit.segments[0].inode),
        (Sysv, 327_681)
    );
    assert_eq!(audit.segments[0].pids, [4242, 4300]);
    assert_eq!(audit.segments[0].mapping_count, 2);
    assert_eq!(audit.segments[0].mapped_bytes, 32_768);
    assert_eq!(
        (audit.segments[1].kind, audit.segments[1].inode),
        (Posix, 9)
    );
    assert_eq!(audit.segments[1].mapping_count, 3);
    assert_eq!(audit.segments[1].mapped_bytes, 12_288);
    assert_eq!(
        (audit.segments[2].kind, audit.segments[2].inode),
        (Memfd, 77)
    );
    assert_eq!(audit.segments[2].mapping_count, 3);
    assert_eq!(audit.segments[2].pids, [4242, 4300]);
    assert_eq!(audit.segments[3].pids, [5100]);
    assert!(
        !audit.segments[3].crosses_processes(),
        "a single-process mapping is carried but not counted as cross-process"
    );
    assert!(
        audit
            .segments
            .iter()
            .all(|segment| segment.name != "zero-pid" && segment.name != "zero-count"),
        "PID zero and zero-mapping references are ignored"
    );

    let split = shared_memory_cross_audit(&[
        reference(1, Posix, "same-name", 100, 1, 10),
        reference(2, Posix, "same-name", 101, 1, 10),
    ]);
    assert_eq!(
        split.segments.len(),
        2,
        "same display name with different inodes stays two objects"
    );
    assert!(split.segments.iter().all(|segment| segment.pids.len() == 1));
}

#[test]
fn shared_memory_cross_audit_bounds_segments_and_reports_truncation() {
    use crate::core::metrics::{
        MAX_SHARED_MEMORY_CROSS_AUDIT_SEGMENTS, SharedMemoryMappingKind::Memfd,
        SharedMemoryMappingReference, shared_memory_cross_audit,
    };

    let references: Vec<SharedMemoryMappingReference> = (0..MAX_SHARED_MEMORY_CROSS_AUDIT_SEGMENTS
        + 5)
        .map(|index| SharedMemoryMappingReference {
            pid: 4_000 + index as u32,
            kind: Memfd,
            name: format!("seg-{index:04}"),
            inode: 100 + index as u64,
            mapping_count: 1,
            mapped_bytes: 4_096,
        })
        .collect();
    let audit = shared_memory_cross_audit(&references);
    assert_eq!(audit.segments.len(), MAX_SHARED_MEMORY_CROSS_AUDIT_SEGMENTS);
    assert_eq!(audit.truncated_count, 5);
    assert_eq!(audit.segments[0].inode, 100);
    assert_eq!(audit.segments[0].name, "seg-0000");

    let empty = shared_memory_cross_audit(&[]);
    assert!(empty.is_empty());
    assert_eq!(empty.cross_process_count(), 0);
}

#[test]
fn shared_memory_security_audit_flags_world_access_in_order() {
    let sysv = [
        SysvShmSegment {
            id: 30,
            key: 0,
            perms: 0o666,
            size_bytes: 4096,
            creator_pid: None,
            last_pid: None,
            attached_count: 0,
        },
        SysvShmSegment {
            id: 10,
            key: 0,
            perms: 0o600,
            size_bytes: 4096,
            creator_pid: None,
            last_pid: None,
            attached_count: 0,
        },
        SysvShmSegment {
            id: 20,
            key: 0,
            perms: 0o640,
            size_bytes: 4096,
            creator_pid: None,
            last_pid: None,
            attached_count: 0,
        },
    ];
    let posix = [
        PosixShmSegment {
            name: "z-private".into(),
            perms: 0o600,
            size_bytes: 1024,
        },
        PosixShmSegment {
            name: "a-world-read".into(),
            perms: 0o644,
            size_bytes: 1024,
        },
        PosixShmSegment {
            name: "m-state-bits-ignored".into(),
            perms: 0o100_004,
            size_bytes: 1024,
        },
    ];
    let exposures = shared_memory_security_audit(&sysv, &posix);
    assert_eq!(exposures.len(), 3);
    assert_eq!(exposures[0].segment, SharedMemorySegmentId::Sysv(30));
    assert_eq!(exposures[0].perms, 0o666);
    assert!(exposures[0].world_readable && exposures[0].world_writable);
    assert_eq!(
        exposures[1].segment,
        SharedMemorySegmentId::Posix("a-world-read".into())
    );
    assert!(exposures[1].world_readable);
    assert!(!exposures[1].world_writable);
    assert_eq!(
        exposures[2].segment,
        SharedMemorySegmentId::Posix("m-state-bits-ignored".into())
    );
    assert_eq!(exposures[2].perms, 0o004);
    assert!(shared_memory_security_audit(&[], &[]).is_empty());
    assert!(
        shared_memory_security_audit(
            &[SysvShmSegment {
                id: 1,
                key: 0,
                perms: 0o600,
                size_bytes: 1,
                creator_pid: None,
                last_pid: None,
                attached_count: 0,
            }],
            &[PosixShmSegment {
                name: "private".into(),
                perms: 0o600,
                size_bytes: 1,
            }],
        )
        .is_empty(),
        "owner-only segments raise no exposure"
    );
}
