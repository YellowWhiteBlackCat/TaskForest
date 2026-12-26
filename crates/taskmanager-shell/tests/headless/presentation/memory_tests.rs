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

#[test]
fn memory_rollup_summary_renders_observed_counters_and_omits_absent() {
    let rollup = taskforest_core::MemoryRollup {
        rss_bytes: Some(10 * 1024 * 1024),
        pss_bytes: Some(5 * 1024 * 1024),
        shared_clean_bytes: Some(1024 * 1024),
        shared_dirty_bytes: Some(512 * 1024),
        private_clean_bytes: None,
        private_dirty_bytes: None,
        referenced_bytes: None,
        anonymous_bytes: Some(2 * 1024 * 1024),
        anon_huge_pages_bytes: Some(512 * 1024),
        swap_bytes: Some(256 * 1024),
        locked_bytes: Some(0),
    };
    let summary = memory_rollup_summary(&rollup).expect("observed rollup renders");
    let expect = |key: &'static str, bytes: u64| {
        format!("{} {}", i18n::t(key), crate::presentation::bytes(bytes))
    };
    assert!(summary.contains(&expect("proc_insights.rollup_rss", 10 * 1024 * 1024)));
    assert!(summary.contains(&expect("proc.pss", 5 * 1024 * 1024)));
    assert!(summary.contains(&expect("proc.shared", 1024 * 1024 + 512 * 1024)));
    assert!(
        !summary.contains(i18n::t("proc_insights.rollup_private")),
        "absent private counters are omitted, never fabricated as zero: {summary}"
    );
    assert!(summary.contains(&expect("proc_insights.rollup_anon", 2 * 1024 * 1024)));
    assert!(summary.contains(&expect("proc_insights.rollup_huge", 512 * 1024)));
    assert!(summary.contains(&expect("mem.swap", 256 * 1024)));
    assert!(summary.contains(&expect("proc_insights.rollup_locked", 0)));
    assert_eq!(
        memory_rollup_summary(&taskforest_core::MemoryRollup::default()),
        None,
        "an empty rollup yields no summary line"
    );
}

#[test]
fn writeback_pressure_summary_renders_dirty_accumulation_and_verdict() {
    let rollup = taskforest_core::MemoryRollup {
        rss_bytes: Some(128 * 1024 * 1024),
        shared_dirty_bytes: Some(8 * 1024 * 1024),
        private_dirty_bytes: Some(24 * 1024 * 1024),
        ..taskforest_core::MemoryRollup::default()
    };
    let summary = writeback_pressure_summary(&rollup).expect("observed rollup renders");
    assert!(
        summary.contains(&format!(
            "{} {}",
            i18n::t("proc_insights.dirty"),
            crate::presentation::bytes(32 * 1024 * 1024)
        )),
        "the accumulated dirty bytes render: {summary}"
    );
    assert!(
        summary.contains(i18n::t("proc_insights.writeback_elevated")),
        "the elevated verdict renders: {summary}"
    );

    let normal = taskforest_core::MemoryRollup {
        rss_bytes: Some(128 * 1024 * 1024),
        shared_dirty_bytes: Some(4 * 1024 * 1024),
        private_dirty_bytes: Some(16 * 1024 * 1024),
        ..taskforest_core::MemoryRollup::default()
    };
    let summary = writeback_pressure_summary(&normal).expect("observed rollup renders");
    assert!(
        summary.contains(i18n::t("proc_insights.writeback_normal")),
        "a sub-band backlog renders the normal verdict: {summary}"
    );

    assert_eq!(
        writeback_pressure_summary(&taskforest_core::MemoryRollup::default()),
        None,
        "an empty rollup yields no pressure line"
    );
    assert_eq!(
        writeback_pressure_summary(&taskforest_core::MemoryRollup {
            rss_bytes: Some(100 * 1024 * 1024),
            ..taskforest_core::MemoryRollup::default()
        }),
        None,
        "absent dirty counters yield no verdict, never a default"
    );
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
fn allocator_inference_summary_renders_signatures_and_dispersion() {
    use taskforest_core::MemoryRegion;
    use taskmanager_application::i18n::t;

    let region =
        |start: u64, end: u64, writable: bool, executable: bool, pathname: Option<&str>| {
            MemoryRegion {
                start,
                end,
                readable: true,
                writable,
                executable,
                shared: false,
                file_offset: 0,
                inode: 0,
                pathname: pathname.map(ToOwned::to_owned),
            }
        };
    assert_eq!(
        allocator_inference_summary(&[region(0x1000, 0x2000, false, true, Some("/bin/app"))]),
        None,
        "no heap signature yields no inference line"
    );
    let brk = [region(0x2000, 0x20_2000, true, false, Some("[heap]"))];
    let summary = allocator_inference_summary(&brk).expect("brk heap infers");
    assert_eq!(
        summary,
        format!(
            "{}: {} · {} 1 · {} 0.0%",
            t("proc_insights.allocator_inference"),
            t("proc_insights.allocator_system_brk"),
            t("proc_insights.allocator_arenas"),
            t("proc_insights.allocator_fragmentation"),
        )
    );
    let jemalloc = [
        region(
            0x1000,
            0x2000,
            false,
            true,
            Some("/usr/lib/libjemalloc.so.2"),
        ),
        region(0x10_0000, 0x40_0000, true, false, None),
        region(0x60_0000, 0x70_0000, true, false, None),
    ];
    let summary = allocator_inference_summary(&jemalloc).expect("mapped runtime infers");
    assert_eq!(
        summary,
        format!(
            "{}: jemalloc · {} 2 · {} 25.0%",
            t("proc_insights.allocator_inference"),
            t("proc_insights.allocator_arenas"),
            t("proc_insights.allocator_fragmentation"),
        )
    );
}

#[test]
fn shared_memory_security_summary_lists_exposed_segments_only() {
    use taskforest_core::core::metrics::{PosixShmSegment, SysvShmSegment};
    use taskmanager_application::i18n::t;

    assert_eq!(
        shared_memory_security_summary(&[], &[]),
        None,
        "uncollected inventories yield no audit line"
    );
    let sysv = [SysvShmSegment {
        id: 327_682,
        key: 0,
        perms: 0o644,
        size_bytes: 1024,
        creator_pid: None,
        last_pid: None,
        attached_count: 0,
    }];
    let posix = [
        PosixShmSegment {
            name: "private".into(),
            perms: 0o600,
            size_bytes: 1024,
        },
        PosixShmSegment {
            name: "metrics-ring".into(),
            perms: 0o666,
            size_bytes: 1024,
        },
    ];
    assert_eq!(
        shared_memory_security_summary(&sysv, &posix).as_deref(),
        Some(format!("2 {}", t("mem.shm_exposed")).as_str())
    );
    assert_eq!(
        shared_memory_exposure_rows(&sysv, &posix),
        vec![
            (
                "sysv 327682".to_owned(),
                format!("644 {}", t("mem.shm_world_read"))
            ),
            (
                "posix metrics-ring".to_owned(),
                format!(
                    "666 {}, {}",
                    t("mem.shm_world_read"),
                    t("mem.shm_world_write")
                )
            ),
        ]
    );
    let private_only = [PosixShmSegment {
        name: "private".into(),
        perms: 0o600,
        size_bytes: 1024,
    }];
    assert_eq!(
        shared_memory_security_summary(&[], &private_only).as_deref(),
        Some(t("mem.shm_none_exposed")),
        "a collected clean inventory reports that result"
    );
    assert!(shared_memory_exposure_rows(&sysv, &[private_only[0].clone()]).len() == 1);
}

#[test]
fn shared_memory_cross_audit_summary_and_rows_keep_reference_order_and_bounds() {
    use taskforest_core::core::metrics::{
        SharedMemoryCrossAudit, SharedMemoryCrossReference, SharedMemoryMappingKind, SysvShmSegment,
    };
    use taskmanager_application::i18n::t;

    let empty = SharedMemoryCrossAudit::default();
    assert_eq!(shared_memory_cross_audit_summary(&empty), None);
    assert!(shared_memory_cross_audit_rows(&empty, &[]).is_empty());

    let audit = SharedMemoryCrossAudit {
        segments: vec![
            SharedMemoryCrossReference {
                kind: SharedMemoryMappingKind::Sysv,
                name: "00001234".into(),
                inode: 327_681,
                pids: vec![4242, 4300],
                mapping_count: 2,
                mapped_bytes: 8 * 1024 * 1024,
            },
            SharedMemoryCrossReference {
                kind: SharedMemoryMappingKind::Memfd,
                name: String::new(),
                inode: 640_778,
                pids: vec![10, 20, 30, 40, 50],
                mapping_count: 5,
                mapped_bytes: 12 * 1024 * 1024,
            },
        ],
        truncated_count: 2,
    };
    let sysv = [SysvShmSegment {
        id: 327_681,
        key: 0x1234,
        perms: 0o600,
        size_bytes: 4 * 1024 * 1024,
        creator_pid: Some(4242),
        last_pid: Some(4242),
        attached_count: 2,
    }];
    assert_eq!(
        shared_memory_cross_audit_summary(&audit),
        Some(format!(
            "2 {} · 2 {} · +2",
            t("mem.shm_cross_cross_process"),
            t("mem.shm_cross_segments")
        ))
    );
    let rows = shared_memory_cross_audit_rows(&audit, &sysv);
    assert_eq!(rows.len(), 4);
    assert_eq!(
        rows[0],
        (
            format!("{} {} 327681", t("mem.shm_cross_sysv"), t("mem.shm_ref")),
            crate::presentation::bytes(8 * 1024 * 1024),
        ),
        "System V inode correlates to the kernel segment id"
    );
    assert_eq!(
        rows[1],
        (
            t("mem.shm_cross_pids").to_owned(),
            format!("4242,4300 · {} 2", t("mem.shm_cross_mappings"))
        ),
        "the PID row keeps both references and the mapping count"
    );
    assert_eq!(
        rows[2],
        (
            format!("{} {} #640778", t("mem.shm_cross_memfd"), t("mem.shm_ref")),
            crate::presentation::bytes(12 * 1024 * 1024),
        ),
        "empty memfd names fall back to the inode"
    );
    assert_eq!(
        rows[3],
        (
            t("mem.shm_cross_pids").to_owned(),
            format!("10,20,30,40 +1 · {} 5", t("mem.shm_cross_mappings"))
        ),
        "long PID lists are bounded with an explicit remainder count"
    );
}

#[test]
fn code_injection_summary_lists_flagged_regions_only() {
    use taskforest_core::MemoryRegion;
    use taskmanager_application::i18n::t;

    let region =
        |start: u64, writable: bool, executable: bool, pathname: Option<&str>| MemoryRegion {
            start,
            end: start + 0x2000,
            readable: true,
            writable,
            executable,
            shared: false,
            file_offset: 0,
            inode: 0,
            pathname: pathname.map(ToOwned::to_owned),
        };
    assert_eq!(
        code_injection_summary(&[
            region(0x1000, false, true, Some("/bin/app")),
            region(0x3000, true, false, None)
        ]),
        None,
        "a clean map raises no warning line"
    );
    let summary = code_injection_summary(&[
        region(0x5000, true, true, None),
        region(0x9000, false, true, None),
    ])
    .expect("flagged regions render");
    assert_eq!(
        summary,
        format!(
            "{}: 2 · 0x5000-0x7000 {} · 0x9000-0xb000 {}",
            t("proc_insights.code_injection"),
            t("proc_insights.injection_rwx"),
            t("proc_insights.injection_anon_exec"),
        )
    );
}

#[test]
fn memory_probe_summary_and_rows_render_bounded_matches() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::{
        MemorySignatureKind, MemorySignatureMatch, MemoryStringMatch, MemoryStringProbe,
    };
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let probe = MemoryStringProbe {
            state: DeviceState::healthy(1_000),
            scanned_regions: 2,
            scanned_bytes: 6_144,
            truncated: false,
            strings: vec![
                MemoryStringMatch {
                    address: 0x55_5000_0100,
                    value: "taskforest".into(),
                },
                MemoryStringMatch {
                    address: 0x55_5000_0200,
                    value: "config.toml".into(),
                },
            ],
            signatures: vec![
                MemorySignatureMatch {
                    address: 0x55_5000_0000,
                    kind: MemorySignatureKind::Elf,
                },
                MemorySignatureMatch {
                    address: 0x7f00_0000_0000,
                    kind: MemorySignatureKind::Script,
                },
            ],
        };
        assert_eq!(
            memory_probe_summary(&probe),
            format!(
                "{} · 2 {} · {} · 2 {} · 2 {}",
                t("proc_insights.memory_probe"),
                t("proc_insights.memory_probe_regions"),
                crate::presentation::bytes(6_144),
                t("proc_insights.memory_probe_signatures"),
                t("proc_insights.memory_probe_strings"),
            )
        );
        assert_eq!(
            memory_probe_rows(&probe),
            vec![
                format!(
                    "0x5550000000 · {} elf",
                    t("proc_insights.memory_probe_signature")
                ),
                format!(
                    "0x7f0000000000 · {} script",
                    t("proc_insights.memory_probe_signature")
                ),
                format!(
                    "0x5550000100 · {} \"taskforest\"",
                    t("proc_insights.memory_probe_string")
                ),
                format!(
                    "0x5550000200 · {} \"config.toml\"",
                    t("proc_insights.memory_probe_string")
                ),
            ]
        );
        let truncated = MemoryStringProbe {
            truncated: true,
            ..probe.clone()
        };
        assert!(
            memory_probe_summary(&truncated)
                .ends_with(&format!(" · {}", t("proc_insights.memory_probe_truncated")))
        );
    });
}

#[test]
fn memory_probe_summary_keeps_unavailable_states_typed() {
    use taskforest_core::core::device_state::{DeviceState, DeviceStatus};
    use taskforest_core::core::process_telemetry::MemoryStringProbe;
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        for (status, key) in [
            (
                DeviceStatus::PermissionDenied,
                "proc_insights.permission_denied",
            ),
            (DeviceStatus::Stale, "proc_insights.process_unavailable"),
            (
                DeviceStatus::Unsupported,
                "proc_insights.unsupported_provider",
            ),
        ] {
            let probe = MemoryStringProbe {
                state: DeviceState {
                    status,
                    last_success_ms: None,
                },
                ..MemoryStringProbe::default()
            };
            assert_eq!(
                memory_probe_summary(&probe),
                format!("{}: {}", t("proc_insights.memory_probe"), t(key))
            );
            assert!(memory_probe_rows(&probe).is_empty());
        }
    });
}

#[test]
fn memory_probe_rows_bound_display_and_report_hidden_matches() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::{
        MemorySignatureKind, MemorySignatureMatch, MemoryStringMatch, MemoryStringProbe,
    };
    use taskmanager_application::i18n::{Language, more_rows_label, with_language};

    with_language(Language::En, || {
        let probe = MemoryStringProbe {
            state: DeviceState::healthy(1_000),
            scanned_regions: 1,
            scanned_bytes: 1_024,
            truncated: false,
            strings: (0..MAX_DISPLAYED_MEMORY_PROBE_STRINGS + 2)
                .map(|index| MemoryStringMatch {
                    address: 0x1000 + index as u64,
                    value: format!("string-{index}"),
                })
                .collect(),
            signatures: (0..MAX_DISPLAYED_MEMORY_PROBE_SIGNATURES + 2)
                .map(|index| MemorySignatureMatch {
                    address: 0x2000 + index as u64,
                    kind: MemorySignatureKind::Elf,
                })
                .collect(),
        };
        let rows = memory_probe_rows(&probe);
        assert_eq!(
            rows.len(),
            MAX_DISPLAYED_MEMORY_PROBE_SIGNATURES + MAX_DISPLAYED_MEMORY_PROBE_STRINGS + 1
        );
        assert_eq!(
            rows[MAX_DISPLAYED_MEMORY_PROBE_SIGNATURES + MAX_DISPLAYED_MEMORY_PROBE_STRINGS],
            more_rows_label(4)
        );
    });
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
