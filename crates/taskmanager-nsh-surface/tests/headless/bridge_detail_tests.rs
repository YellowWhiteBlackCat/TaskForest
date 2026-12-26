//! Performance detail-page tests split from the main bridge test file
//! by the line guard.

use super::Session;

#[path = "bridge_disk_detail_tests.rs"]
mod disk_detail_tests;

#[test]
fn memory_detail_renders_sysv_shared_memory_segments() {
    use taskmanager_application::i18n::{Language, t, with_language};

    // The host locale owns the copy; the segment rows are spelled by the
    // English catalog, so the test pins it instead of following the
    // machine.
    with_language(Language::En, || {
        let mut session = Session::demo();
        session.select_device("memory");
        let detail = session.view_model().perf_detail.expect("memory detail");
        let row = |label: &str| {
            detail
                .stats
                .iter()
                .find(|row| row.label() == label)
                .and_then(|row| row.value().map(ToOwned::to_owned))
        };
        assert_eq!(
            row(t("mem.shm_segments")).as_deref(),
            Some("2"),
            "segment header carries the fixture inventory count"
        );
        assert!(
            row("shm 327681")
                .is_some_and(|value| value.contains("2 attached") && value.contains("4242 pid")),
            "creator-attached segment renders size, attachments, owner pid: {:?}",
            row("shm 327681")
        );
        assert!(
            row("shm 327682").is_some_and(|value| value.contains("7777 pid")),
            "ownerless-creator segment falls back to last-operator pid: {:?}",
            row("shm 327682")
        );
    })
}

#[test]
fn memory_detail_renders_posix_segments_and_shared_memory_security_audit() {
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let mut session = Session::demo();
        session.select_device("memory");
        let detail = session.view_model().perf_detail.expect("memory detail");
        let row = |label: &str| {
            detail
                .stats
                .iter()
                .find(|row| row.label() == label)
                .and_then(|row| row.value().map(ToOwned::to_owned))
        };
        assert_eq!(
            row(t("mem.posix_shm_segments")).as_deref(),
            Some("2"),
            "POSIX inventory header carries the fixture count"
        );
        assert!(
            row("posix shm metrics-ring")
                .is_some_and(|value| value.contains("2.0 MiB") && value.contains("666")),
            "POSIX object renders its size and mode: {:?}",
            row("posix shm metrics-ring")
        );
        assert!(
            row("posix shm private-cache")
                .is_some_and(|value| value.contains("512.0 KiB") && value.contains("600")),
            "private POSIX object renders its size and mode: {:?}",
            row("posix shm private-cache")
        );
        assert_eq!(
            row(t("mem.shm_audit")),
            Some(format!("2 {}", t("mem.shm_exposed"))),
            "the audit header counts world-accessible segments"
        );
        assert_eq!(
            row("sysv 327682"),
            Some(format!("644 {}", t("mem.shm_world_read"))),
            "the SysV segment renders its mode and world-read flag"
        );
        assert_eq!(
            row("posix metrics-ring"),
            Some(format!(
                "666 {}, {}",
                t("mem.shm_world_read"),
                t("mem.shm_world_write")
            )),
            "the POSIX object renders independent world read/write flags"
        );
    })
}

#[test]
fn memory_detail_renders_orphan_ipc_reclamation() {
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let mut session = Session::demo();
        session.select_device("memory");
        let detail = session.view_model().perf_detail.expect("memory detail");
        let row = |label: &str| {
            detail
                .stats
                .iter()
                .find(|row| row.label() == label)
                .and_then(|row| row.value().map(ToOwned::to_owned))
        };
        assert_eq!(
            row(t("mem.orphan_ipc")).as_deref(),
            Some("2 candidates · 1.0 MiB reclaimable"),
            "orphan IPC summary counts reclaimable candidates and bytes"
        );
        assert_eq!(
            row("sysv shm 327682").as_deref(),
            Some("key 0 · 1.0 MiB · unattached"),
            "unattached System V segment renders its key, size, and reason"
        );
        assert_eq!(
            row("posix sem telemetry-lock").as_deref(),
            Some("zero consumers"),
            "zero-consumer POSIX semaphore renders its reason"
        );
    })
}

#[test]
fn memory_detail_renders_shared_memory_cross_process_audit() {
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let mut session = Session::demo();
        session.select_device("memory");
        let detail = session.view_model().perf_detail.expect("memory detail");
        let cross: Vec<(String, Option<String>)> = detail
            .stats
            .iter()
            .skip_while(|row| row.label() != t("mem.shm_cross_audit"))
            .take(9)
            .map(|row| (row.label().to_owned(), row.value().map(ToOwned::to_owned)))
            .collect();
        assert_eq!(cross.len(), 9, "header plus two compact rows per segment");
        assert_eq!(
            cross[0],
            (
                t("mem.shm_cross_audit").to_owned(),
                Some("3 cross-process · 4 segments".to_owned()),
            ),
            "the cross audit header counts multi-PID segments over the carried total"
        );
        assert_eq!(
            cross[1],
            (
                "memfd ref telemetry-ring".to_owned(),
                Some("12.0 MiB".to_owned())
            ),
            "memfd mappings identify the shared object and its mapped size"
        );
        assert_eq!(
            cross[2],
            (
                t("mem.shm_cross_pids").to_owned(),
                Some("4242,4300,5100 · mappings 4".to_owned()),
            ),
            "memfd mappings correlate across three observed PIDs"
        );
        assert_eq!(
            cross[3],
            ("sysv ref 327681".to_owned(), Some("8.0 MiB".to_owned()),),
            "the SysV mapped inode resolves to the kernel segment id"
        );
        assert_eq!(
            cross[4],
            (
                t("mem.shm_cross_pids").to_owned(),
                Some("4242,7777 · mappings 2".to_owned()),
            ),
            "the SysV segment carries both observed PIDs"
        );
        assert_eq!(
            cross[5],
            (
                "posix ref metrics-ring".to_owned(),
                Some("4.0 MiB".to_owned()),
            ),
            "POSIX mappings identify the shared object"
        );
        assert_eq!(
            cross[6],
            (
                t("mem.shm_cross_pids").to_owned(),
                Some("4242,4300 · mappings 2".to_owned()),
            ),
            "POSIX mappings correlate across process boundaries"
        );
        assert_eq!(
            cross[7],
            (
                "posix ref private-cache".to_owned(),
                Some("512.0 KiB".to_owned()),
            ),
            "a single-process mapping remains visible without inflating the cross count"
        );
        assert_eq!(
            cross[8],
            (
                t("mem.shm_cross_pids").to_owned(),
                Some("4242 · mappings 1".to_owned()),
            ),
            "the single-process mapping keeps its observed PID"
        );
    });
}

#[test]
fn memory_detail_renders_oom_imminent_warning_from_typed_facts() {
    use taskforest_core::core::ScalarObservation;
    use taskforest_core::core::metrics::{MemoryMetrics, MemoryScalarObservations};
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::edit_snapshot;

    let mut session = Session::demo();
    session.select_device("memory");
    let row_of = |session: &Session, label: &str| {
        session
            .view_model()
            .perf_detail
            .expect("memory detail")
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert!(
        row_of(&session, t("mem.oom_risk")).is_none(),
        "healthy demo memory carries no OOM verdict row"
    );

    let stressed = |available: u64, direct_scan: u64, swap_in: u64| {
        move |snapshot: &mut Option<taskforest_core::core::metrics::SystemSnapshot>| {
            let snapshot = snapshot.as_mut().expect("demo snapshot");
            snapshot.memory = MemoryMetrics::from_observations(
                MemoryScalarObservations {
                    total_bytes: ScalarObservation::available(1000, 100),
                    available_bytes: ScalarObservation::available(available, 100),
                    direct_scan_pages_per_sec: ScalarObservation::available(direct_scan, 100),
                    swap_in_bytes_per_sec: ScalarObservation::available(swap_in, 100),
                    ..Default::default()
                },
                snapshot.memory.optional_observations().clone(),
            );
        }
    };
    edit_snapshot(&mut session.shell, stressed(40, 500, 100));
    assert_eq!(
        row_of(&session, t("mem.oom_risk")).as_deref(),
        Some(t("mem.oom_warning")),
        "scarce memory with scanning and swap-in renders the warning verdict"
    );
    edit_snapshot(&mut session.shell, stressed(80, 500, 0));
    assert_eq!(
        row_of(&session, t("mem.oom_risk")).as_deref(),
        Some(t("mem.oom_watch")),
        "scanning alone inside the watch ratio renders the watch verdict"
    );
}

#[test]
fn memory_detail_renders_dirty_and_writeback_quantities() {
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    session.select_device("memory");
    let detail = session.view_model().perf_detail.expect("memory detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert!(
        row(t("mem.dirty")).is_some_and(|value| value.contains("96")),
        "fixture dirty quantity renders on the memory page: {:?}",
        row(t("mem.dirty"))
    );
    assert!(
        row(t("mem.writeback")).is_some_and(|value| value.contains("12")),
        "fixture writeback quantity renders on the memory page: {:?}",
        row(t("mem.writeback"))
    );
}

#[test]
fn memory_detail_renders_windows_kernel_pool_quantities() {
    use taskforest_core::core::metrics::{
        MemoryCompositionObservations, MemoryMetrics, MemoryOptionalObservations,
        OptionalObservation,
    };
    use taskforest_core::core::units::UnitPreferences;
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    session.select_device("memory");
    let detail = session.view_model().perf_detail.expect("memory detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert!(
        row(t("mem.paged_pool")).is_some_and(|value| value.contains("640")),
        "fixture paged pool renders on the memory page: {:?}",
        row(t("mem.paged_pool"))
    );
    assert!(
        row(t("mem.nonpaged_pool")).is_some_and(|value| value.contains("128")),
        "fixture non-paged pool renders on the memory page: {:?}",
        row(t("mem.nonpaged_pool"))
    );

    let empty = crate::bridge::perf::memory::memory_detail(
        &MemoryMetrics::default(),
        UnitPreferences::default(),
        crate::bridge::perf::memory::MemoryDetailInventories {
            sysv_shm: &[],
            posix_shm: &[],
            fd_pool: None,
            msg_queues: &taskforest_core::core::metrics::MessageQueueInventory::default(),
            semaphores: &taskforest_core::core::metrics::SemaphoreInventory::default(),
            file_locks: &[],
            shared_memory_cross_audit: &Default::default(),
        },
    );
    assert!(
        empty.stats.iter().all(|row| {
            row.label() != t("mem.paged_pool") && row.label() != t("mem.nonpaged_pool")
        }),
        "unavailable pool observations render no fabricated rows"
    );

    let observed = MemoryMetrics::from_observations(
        Default::default(),
        MemoryOptionalObservations {
            composition: MemoryCompositionObservations {
                paged_pool_bytes: OptionalObservation::present(768 * 1024 * 1024, 10),
                nonpaged_pool_bytes: OptionalObservation::present(96 * 1024 * 1024, 10),
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let detail = crate::bridge::perf::memory::memory_detail(
        &observed,
        UnitPreferences::default(),
        crate::bridge::perf::memory::MemoryDetailInventories {
            sysv_shm: &[],
            posix_shm: &[],
            fd_pool: None,
            msg_queues: &taskforest_core::core::metrics::MessageQueueInventory::default(),
            semaphores: &taskforest_core::core::metrics::SemaphoreInventory::default(),
            file_locks: &[],
            shared_memory_cross_audit: &Default::default(),
        },
    );
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert!(
        row(t("mem.paged_pool")).is_some_and(|value| value.contains("768")),
        "observed paged pool follows the typed value: {:?}",
        row(t("mem.paged_pool"))
    );
    assert!(
        row(t("mem.nonpaged_pool")).is_some_and(|value| value.contains("96")),
        "observed non-paged pool follows the typed value: {:?}",
        row(t("mem.nonpaged_pool"))
    );
}

#[test]
fn cpu_detail_renders_governor_and_energy_preference() {
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::edit_snapshot;

    let mut session = Session::demo();
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        snapshot.cpu.performance_policy.active_policy = Some("powersave".to_owned());
        snapshot.cpu.performance_policy.energy_preference = Some("balance_power".to_owned());
    });
    session.select_device("cpu");
    let detail = session.view_model().perf_detail.expect("cpu detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("cpu.cpufreq_governor")).as_deref(),
        Some("powersave"),
        "active scaling governor renders from the performance policy"
    );
    assert_eq!(
        row(t("cpu.power_preference")).as_deref(),
        Some("balance_power"),
        "active energy-versus-performance preference renders beside it"
    );
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        snapshot.cpu.performance_policy.boost_enabled = Some(true);
        snapshot.cpu.performance_policy.boost_max_frequency_mhz = Some(5200);
    });
    let detail = session.view_model().perf_detail.expect("cpu detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("cpu.boost")).as_deref(),
        Some(t("common.enabled")),
        "boost policy state renders from the collected fact"
    );
    assert_eq!(
        row(t("cpu.boost_max")).as_deref(),
        Some("5200 MHz"),
        "maximum boost frequency renders beside the state"
    );
}

#[test]
fn cpu_detail_renders_socket_numa_core_thread_topology() {
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    session.select_device("cpu");
    let detail = session.view_model().perf_detail.expect("cpu detail");
    let topology = detail
        .stats
        .iter()
        .find(|row| row.label() == t("cpu.topology"))
        .and_then(|row| row.value().map(ToOwned::to_owned))
        .expect("topology row renders from fixture packages");
    assert!(
        topology.contains("S0") && topology.contains("N0"),
        "socket and NUMA legs of the topology render: {topology}"
    );
    assert!(
        topology.contains('C') && topology.contains('T'),
        "core and thread counts render: {topology}"
    );
}

#[test]
fn network_rolling_bandwidth_curves_carry_distinct_rx_and_tx_series() {
    let mut session = Session::demo();
    let net_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("network:"))
        .expect("demo network")
        .key
        .clone();
    session.select_device(&net_key);
    let model = session.view_model();
    assert!(
        model.net_rx_series.len() > 1 && model.net_tx_series.len() > 1,
        "rolling Rx/Tx curves carry timed samples: rx={} tx={}",
        model.net_rx_series.len(),
        model.net_tx_series.len()
    );
    assert_ne!(
        model.net_rx_series, model.net_tx_series,
        "receiving and transmitting curves stay distinguishable"
    );
}

#[test]
fn cpu_detail_renders_softirq_saturation_rows() {
    use taskmanager_application::i18n::t;

    let session = Session::demo();
    let detail = session.view_model().perf_detail.expect("cpu detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("cpu.softirqs")).as_deref(),
        Some(format!("{} 2150000", t("cpu.softirq_total")).as_str()),
        "the softirq row reports the cumulative observed total"
    );
    assert_eq!(
        row(t("cpu.softirq_busiest")).as_deref(),
        Some("CPU2 1530000 (71.2%)"),
        "the busiest logical CPU row names the concentrated CPU and its share"
    );
    assert_eq!(
        row(t("cpu.softirq_top_vector")).as_deref(),
        Some(format!("NET_RX 74.7% · {}", t("cpu.softirq_concentrated")).as_str()),
        "the top vector row names NET_RX, its share, and the concentrated verdict"
    );
}

#[test]
fn memory_detail_renders_message_queue_inventory() {
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    session.select_device("memory");
    let detail = session.view_model().perf_detail.expect("memory detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("mem.msg_queues")).as_deref(),
        Some("3"),
        "header carries the total SysV plus POSIX queue count"
    );
    assert!(
        row("msg 917504").is_some_and(|value| value.starts_with("2 ·")),
        "SysV queue depth renders beside its byte occupancy: {:?}",
        row("msg 917504")
    );
    assert_eq!(
        row("telemetry-events").as_deref(),
        Some(t("mem.msg_posix")),
        "POSIX queue enumerates by name"
    );
    assert_eq!(
        row(t("mem.msg_max_queues")).as_deref(),
        Some("32000"),
        "kernel queue ceiling renders from the limits fact"
    );
    use taskmanager_shell::fixture::edit_snapshot;
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        snapshot.memory = taskforest_core::core::metrics::MemoryMetrics::from_observations(
            taskforest_core::core::metrics::MemoryScalarObservations {
                compaction_stall_per_sec: taskforest_core::core::ScalarObservation::available(
                    3, 100,
                ),
                thp_fault_alloc_per_sec: taskforest_core::core::ScalarObservation::available(
                    41, 100,
                ),
                ..Default::default()
            },
            snapshot.memory.optional_observations().clone(),
        );
    });
    let detail = session.view_model().perf_detail.expect("memory detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("mem.compaction_stall")).as_deref(),
        Some("3"),
        "compaction stall rate renders from the typed scalar"
    );
    assert_eq!(
        row(t("mem.thp_fault_alloc")).as_deref(),
        Some("41"),
        "THP fault allocation rate renders beside it"
    );
    assert_eq!(
        row(t("mem.semaphores")).as_deref(),
        Some("2"),
        "semaphore header carries SysV plus POSIX totals"
    );
    assert_eq!(
        row("sem 917504").as_deref(),
        Some("3"),
        "SysV set semaphore count renders beside its id"
    );
    assert_eq!(
        row("telemetry-lock").as_deref(),
        Some(t("mem.msg_posix")),
        "POSIX semaphore enumerates by name"
    );
    assert_eq!(
        row(t("mem.file_locks")).as_deref(),
        Some("2"),
        "file-lock header carries the active lock count"
    );
    assert!(
        row("POSIX 4242").is_some_and(|value| value.contains("WRITE") && value.ends_with("0..EOF")),
        "active POSIX lock renders owner, mode, and open range: {:?}",
        row("POSIX 4242")
    );
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        snapshot.fd_pool = Some(taskforest_core::core::metrics::FdPoolReadout {
            allocated: 950_000,
            unused: 0,
            max: 1_048_576,
        });
    });
    let detail = session.view_model().perf_detail.expect("memory detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("mem.ipc_saturation")).as_deref(),
        Some(t("mem.ipc_saturated")),
        "FD occupancy past ninety percent renders the saturated verdict"
    );
}

#[test]
fn memory_detail_renders_global_fd_pool_occupancy() {
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    session.select_device("memory");
    let detail = session.view_model().perf_detail.expect("memory detail");
    let row = detail
        .stats
        .iter()
        .find(|row| row.label() == t("mem.fd_pool"))
        .and_then(|row| row.value().map(ToOwned::to_owned))
        .expect("fd pool row renders from the fixture readout");
    assert!(
        row.starts_with("18432 / 1048576"),
        "allocated against kernel maximum renders verbatim: {row}"
    );
    assert!(
        row.contains('%'),
        "saturation percent renders beside the counts: {row}"
    );
}

#[test]
fn gpu_detail_renders_temperature_power_clock_engines_and_firmware() {
    use taskforest_core::core::ScalarObservation;
    use taskforest_core::core::metrics::{GpuEngine, GpuEngineKind, GpuScalarObservations};
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::edit_snapshot;

    let mut session = Session::demo();
    let gpu_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("gpu:"))
        .expect("demo gpu")
        .key
        .clone();
    session.select_device(&gpu_key);
    let detail = session.view_model().perf_detail.expect("gpu detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("common.temperature")).as_deref(),
        Some("48 °C"),
        "observed die temperature renders from the fixture scalar"
    );
    assert_eq!(
        row(t("common.clock")).as_deref(),
        Some("900 MHz"),
        "observed core clock renders from the fixture scalar"
    );
    assert_eq!(
        row(t("gpu.vbios_version")).as_deref(),
        Some("101.0.0.0"),
        "VBIOS version renders from the fixture identity"
    );
    assert!(
        row(t("gpu.opengl_version")).is_some_and(|value| value.contains("4.6")),
        "OpenGL runtime version renders: {:?}",
        row(t("gpu.opengl_version"))
    );

    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        let gpu = &mut snapshot.gpu[0];
        gpu.apply_scalar_observations(GpuScalarObservations {
            utilization_pct: ScalarObservation::available(18.0, 1_785_292_800_000),
            idle_residency_pct: ScalarObservation::available(78.0, 1_785_292_800_000),
            temperature_c: ScalarObservation::available(48.0, 1_785_292_800_000),
            frequency_mhz: ScalarObservation::available(900, 1_785_292_800_000),
            power_w: ScalarObservation::available(18.8, 1_785_292_800_000),
            ..Default::default()
        });
        gpu.engines = vec![
            GpuEngine {
                name: "Render".into(),
                kind: GpuEngineKind::Render,
                usage_pct: 18.0,
            },
            GpuEngine {
                name: "VideoDecode".into(),
                kind: GpuEngineKind::VideoDecode,
                usage_pct: 7.0,
            },
        ];
    });
    let detail = session.view_model().perf_detail.expect("gpu detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("common.power")).as_deref(),
        Some("18.8 W"),
        "observed power draw renders once the provider reports it"
    );
    assert!(
        row("Render").is_some_and(|value| value.contains("18%")),
        "per-engine utilization renders the render engine: {:?}",
        row("Render")
    );
    assert!(
        row("VideoDecode").is_some_and(|value| value.contains("7%")),
        "codec decode engine utilization renders: {:?}",
        row("VideoDecode")
    );
}

#[test]
fn gpu_detail_renders_client_process_inventory() {
    use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    let gpu_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("gpu:"))
        .expect("demo gpu")
        .key
        .clone();
    session.select_device(&gpu_key);
    let detail = session.view_model().perf_detail.expect("gpu detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("gpu.clients")).as_deref(),
        Some("2"),
        "client header carries the fixture inventory count"
    );
    let expected_memory = UnitPreferences::default().format_quantity(
        256 * 1024 * 1024,
        QuantityFamily::Memory,
        false,
    );
    assert_eq!(
        row("4242 telemetry-main").as_deref(),
        Some(format!("/dev/dri/renderD128 · {expected_memory}").as_str()),
        "attributed client renders device and resident memory"
    );
    assert!(
        row("7777 other-daemon").is_some_and(|value| value.starts_with("/dev/dri/renderD128 · ")),
        "unattributed client still renders its device context: {:?}",
        row("7777 other-daemon")
    );
}

#[test]
fn events_surface_renders_process_lifecycle_trace() {
    use crate::bridge::lifecycle_trace_text;
    use taskforest_core::core::process::ProcessItem;
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = Session::demo();
    let baseline = session
        .shell
        .projection()
        .processes
        .clone()
        .expect("demo processes seed the baseline inventory");
    let mut next = (*baseline).clone();
    let vanished_pid = next.pop().expect("baseline has rows").pid;
    next[0].name = format!("{}-exec", next[0].name);
    next.push(ProcessItem::new(9999, "trace-new-worker"));

    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Processes(Some(next)),
    );
    session.open_alert_events();
    let doc = session
        .view_model()
        .event_center
        .expect("events bar projects a document");
    let rows = doc
        .trace
        .iter()
        .map(lifecycle_trace_text)
        .collect::<Vec<_>>();
    assert!(
        doc.alerts
            .iter()
            .all(|row| !row.target.contains("trace-new-worker"))
    );
    let joined = rows.join("\n");
    assert!(
        rows.iter().any(
            |row| row.starts_with(&format!("{} · 9999 · trace-new-worker", t("trace.started")))
        ),
        "new pid renders a started trace row:\n{joined}"
    );
    assert!(
        rows.iter()
            .any(|row| row.starts_with(&format!("{} · {vanished_pid} ·", t("trace.exited")))),
        "vanished pid renders an exited trace row:\n{joined}"
    );
    assert!(
        rows.iter().any(|row| row.contains(&format!(
            "{} · {} · {}-exec",
            t("trace.exec"),
            baseline[0].pid,
            baseline[0].name
        ))),
        "renamed pid under the same identity renders an exec trace row:\n{joined}"
    );
}

#[test]
fn gpu_detail_renders_kernel_reset_readouts() {
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    let gpu_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("gpu:"))
        .expect("demo gpu")
        .key
        .clone();
    session.select_device(&gpu_key);
    let detail = session.view_model().perf_detail.expect("gpu detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("gpu.resets")).as_deref(),
        Some("2"),
        "reset header carries the fixture readout count"
    );
    assert_eq!(
        row("card0 reset_count").as_deref(),
        Some("2"),
        "kernel reset counter renders verbatim"
    );
    assert_eq!(row("card0 gpu_reset_count").as_deref(), Some("2"));
}

#[test]
fn gpu_detail_renders_pcie_link_readouts() {
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    let gpu_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("gpu:"))
        .expect("demo gpu")
        .key
        .clone();
    session.select_device(&gpu_key);
    let detail = session.view_model().perf_detail.expect("gpu detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("gpu.links")).as_deref(),
        Some("2"),
        "link header carries the fixture readout count"
    );
    assert_eq!(
        row("card0").as_deref(),
        Some("16.0 GT/s PCIe · x16"),
        "kernel link speed and width render verbatim"
    );
    assert!(
        row("card1").is_some_and(|value| value.ends_with("· x8")),
        "width-only readout renders with the shared dash for speed: {:?}",
        row("card1")
    );
}

#[test]
fn gpu_detail_flags_pcie_link_below_maximum() {
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    let gpu_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("gpu:"))
        .expect("demo gpu")
        .key
        .clone();
    session.select_device(&gpu_key);
    let detail = session.view_model().perf_detail.expect("gpu detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    let max_label = |device: &str| format!("{device} · {}", t("gpu.link_max"));
    let degraded_label = |device: &str| format!("{device} · {}", t("gpu.link_degraded"));
    assert_eq!(
        row(&max_label("card0")).as_deref(),
        Some("16.0 GT/s PCIe · x16"),
        "device maximum renders beside the negotiated link"
    );
    assert!(
        row(&degraded_label("card0")).is_none(),
        "negotiated link at maximum is not flagged"
    );
    assert!(
        row(&degraded_label("card1")).is_some_and(|value| value.ends_with("· x8")),
        "width below the device maximum is flagged degraded: {:?}",
        row(&degraded_label("card1"))
    );
}
