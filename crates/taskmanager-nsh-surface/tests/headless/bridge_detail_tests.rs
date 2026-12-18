//! Performance detail-page tests split from the main bridge test file
//! by the line guard.

use super::Session;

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
fn disk_detail_renders_trim_discard_capability() {
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    let disk_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .expect("demo disk")
        .key
        .clone();
    session.select_device(&disk_key);
    let detail = session.view_model().perf_detail.expect("disk detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("disk.discard")).as_deref(),
        Some(t("disk.discard_supported")),
        "NVMe discard capability renders as supported"
    );
    assert!(
        row(t("disk.discard_granularity")).is_some_and(|value| value.contains("512")),
        "discard granularity renders beside the verdict: {:?}",
        row(t("disk.discard_granularity"))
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
