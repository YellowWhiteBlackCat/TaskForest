use super::*;
use taskforest_core::LimitValue;
use taskforest_core::core::process_telemetry::ThreadWaitKind;
use taskforest_core::core::process_telemetry::{ProcessThreadInfo, ThreadState};

#[test]
fn format_open_files_saturation_variants() {
    assert_eq!(
        format_open_files_saturation(
            42,
            Some(LimitValue::Value(1024)),
            Some(LimitValue::Value(4096)),
            "∞",
        ),
        Some("42 / 1024 (4%) [max 4096]".to_string())
    );
    assert_eq!(
        format_open_files_saturation(
            512,
            Some(LimitValue::Value(1024)),
            Some(LimitValue::Value(1024)),
            "∞",
        ),
        Some("512 / 1024 (50%)".to_string())
    );
    assert_eq!(
        format_open_files_saturation(
            10,
            Some(LimitValue::Value(100)),
            Some(LimitValue::Unlimited),
            "Unlimited",
        ),
        Some("10 / 100 (10%) [max Unlimited]".to_string())
    );
    assert_eq!(
        format_open_files_saturation(
            10,
            Some(LimitValue::Unlimited),
            Some(LimitValue::Unlimited),
            "∞",
        ),
        Some("10 / ∞".to_string())
    );
    assert_eq!(format_open_files_saturation(10, None, None, "∞"), None);
}

#[test]
fn uninterruptible_ratio_uses_the_observed_inventory_and_keeps_real_zero() {
    let process = |pid: u32, name: &str, status: &str| {
        let mut process = ProcessItem::new(pid, name);
        process.status = status.to_owned();
        process
    };
    let processes = vec![
        process(1, "blocked-a", "D"),
        process(2, "sleeping", "S"),
        process(3, "running", "R"),
        process(4, "blocked-b", "D"),
    ];
    assert_eq!(uninterruptible_process_count(Some(&processes)), Some(2));
    assert_eq!(uninterruptible_process_ratio(Some(&processes)), Some(50.0));
    assert_eq!(
        uninterruptible_process_summary(Some(&processes)),
        Some(format!("{} 2 · 50.0%", t("proc.d_state")))
    );

    let healthy = vec![process(5, "sleeping", "S")];
    assert_eq!(uninterruptible_process_ratio(Some(&healthy)), Some(0.0));
    assert_eq!(
        uninterruptible_process_summary(Some(&healthy)),
        Some(format!("{} 0 · 0.0%", t("proc.d_state")))
    );
    assert_eq!(uninterruptible_process_ratio(Some(&[])), None);
    assert_eq!(uninterruptible_process_summary(None), None);
}

#[test]
fn zombie_thread_summary_counts_only_zombie_threads() {
    let thread = |tid: u32, state: ThreadState| ProcessThreadInfo {
        tid,
        comm: "worker".into(),
        state,
        cpu_time_secs: None,
        cpu_percent: None,
        wchan: None,
        run_queue_wait_ns: None,
        wait_kind: None,
        voluntary_context_switches: None,
        involuntary_context_switches: None,
        nice: None,
        cpu_affinity: None,
        futex_wait: None,
    };
    assert_eq!(zombie_thread_summary(&[]), None, "empty fleet, no verdict");
    assert_eq!(
        zombie_thread_summary(&[
            thread(1, ThreadState::Sleep),
            thread(2, ThreadState::Stopped),
            thread(3, ThreadState::Dead),
        ]),
        None,
        "measured zero zombies yields no leak line"
    );
    assert_eq!(
        zombie_thread_summary(&[
            thread(1, ThreadState::Zombie),
            thread(2, ThreadState::Sleep),
            thread(3, ThreadState::Zombie),
        ])
        .as_deref(),
        Some(format!("{}: 2", t("proc_insights.zombie_threads")).as_str())
    );
}

#[test]
fn off_cpu_blocking_summary_breaks_down_by_wait_kind() {
    let thread = |tid: u32, wait_kind: Option<ThreadWaitKind>, ns: Option<u64>| ProcessThreadInfo {
        tid,
        comm: "worker".into(),
        state: ThreadState::Sleep,
        cpu_time_secs: None,
        cpu_percent: None,
        wchan: None,
        run_queue_wait_ns: ns,
        wait_kind,
        voluntary_context_switches: None,
        involuntary_context_switches: None,
        nice: None,
        cpu_affinity: None,
        futex_wait: None,
    };
    assert_eq!(
        off_cpu_blocking_summary(&[thread(1, None, None)]),
        None,
        "unclassified waits yield no breakdown"
    );
    assert_eq!(
        off_cpu_blocking_summary(&[
            thread(1, Some(ThreadWaitKind::RunQueue), Some(2_500_000)),
            thread(2, Some(ThreadWaitKind::KernelLock), None),
            thread(3, Some(ThreadWaitKind::RunQueue), Some(1_500_000)),
        ])
        .as_deref(),
        Some(format!("{}: runq 2 · 4.0ms · lock 1", t("proc_insights.off_cpu")).as_str()),
        "runqueue waits sum their sampled durations; unsampled lock waits count only"
    );
}

#[test]
fn thread_pool_worker_summary_counts_active_standby_and_unknown() {
    let thread = |tid: u32, state: ThreadState, cpu_percent: Option<f32>| ProcessThreadInfo {
        tid,
        comm: "worker".into(),
        state,
        cpu_time_secs: None,
        cpu_percent,
        wchan: None,
        run_queue_wait_ns: None,
        wait_kind: None,
        voluntary_context_switches: None,
        involuntary_context_switches: None,
        nice: None,
        cpu_affinity: None,
        futex_wait: None,
    };
    assert_eq!(
        thread_pool_worker_summary(&[]),
        None,
        "empty inventory yields no pool verdict"
    );
    assert_eq!(
        thread_pool_worker_summary(&[thread(1, ThreadState::Sleep, None)]),
        None,
        "a fully-unsampled inventory yields no pool verdict"
    );
    assert_eq!(
        thread_pool_worker_summary(&[
            thread(1, ThreadState::Running, None),
            thread(2, ThreadState::Sleep, Some(4.0)),
            thread(3, ThreadState::Sleep, Some(0.0)),
            thread(4, ThreadState::Sleep, None),
        ])
        .as_deref(),
        Some(
            format!(
                "{}: active 2 · standby 1 · unknown 1",
                t("proc_insights.pool_workers")
            )
            .as_str()
        )
    );
}

#[test]
fn context_switch_triggers_summary_renders_voluntary_preempted_and_wait_classes() {
    let thread = |tid: u32,
                  wait_kind: Option<ThreadWaitKind>,
                  voluntary: Option<u64>,
                  involuntary: Option<u64>|
     -> ProcessThreadInfo {
        ProcessThreadInfo {
            tid,
            comm: "worker".into(),
            state: ThreadState::Sleep,
            cpu_time_secs: None,
            cpu_percent: None,
            wchan: None,
            run_queue_wait_ns: None,
            wait_kind,
            voluntary_context_switches: voluntary,
            involuntary_context_switches: involuntary,
            nice: None,
            cpu_affinity: None,
            futex_wait: None,
        }
    };
    assert_eq!(
        context_switch_triggers_summary(&[thread(1, None, None, None)]),
        None,
        "an inventory with no observed trigger yields no line"
    );
    let summary = context_switch_triggers_summary(&[
        thread(1, Some(ThreadWaitKind::KernelLock), Some(1_234), Some(56)),
        thread(
            2,
            Some(ThreadWaitKind::UninterruptibleIo),
            Some(12),
            Some(0),
        ),
        thread(3, None, Some(7), None),
    ])
    .expect("observed triggers render");
    assert_eq!(
        summary,
        format!(
            "{}: {} 1253 · {} 56 · {} 1 · {} 1 · {} 1",
            t("proc_insights.cs_triggers"),
            t("proc_insights.cs_voluntary"),
            t("proc_insights.cs_involuntary"),
            t("proc_insights.cs_lock_waits"),
            t("proc_insights.cs_io_sleeps"),
            t("proc_insights.cs_preempted"),
        )
    );
}

#[test]
fn futex_contention_summary_groups_waiters_by_shared_address() {
    use taskforest_core::core::process_telemetry::FutexWaitParameters;
    let thread = |tid: u32, uaddr: Option<u64>| ProcessThreadInfo {
        tid,
        comm: "worker".into(),
        state: ThreadState::Sleep,
        cpu_time_secs: None,
        cpu_percent: None,
        wchan: Some("futex_wait".into()),
        run_queue_wait_ns: None,
        wait_kind: Some(ThreadWaitKind::KernelLock),
        voluntary_context_switches: None,
        involuntary_context_switches: None,
        nice: None,
        cpu_affinity: None,
        futex_wait: uaddr.map(|uaddr| FutexWaitParameters {
            uaddr,
            op: 0x189,
            value: 2,
        }),
    };
    assert_eq!(
        futex_contention_summary(&[thread(1, None), thread(2, None)]),
        None,
        "no observed futex wait yields no line"
    );
    let summary = futex_contention_summary(&[
        thread(10, Some(0x1000)),
        thread(20, Some(0x1000)),
        thread(30, Some(0x2000)),
        thread(40, None),
    ])
    .expect("waiters render");
    assert_eq!(
        summary,
        format!(
            "{}: {} 3 · {} 0x1000 [{} 10,20] · {} 0x2000 [{} 30]",
            t("proc_insights.futex_contention"),
            t("proc_insights.futex_waiting"),
            t("proc_insights.futex_uaddr"),
            t("proc_insights.futex_waiters"),
            t("proc_insights.futex_uaddr"),
            t("proc_insights.futex_waiters"),
        )
    );
}

#[test]
fn thread_cpu_slice_summary_normalizes_sampled_rates() {
    let thread = |tid: u32, cpu_percent: Option<f32>| ProcessThreadInfo {
        tid,
        comm: "worker".into(),
        state: ThreadState::Sleep,
        cpu_time_secs: None,
        cpu_percent,
        wchan: None,
        run_queue_wait_ns: None,
        wait_kind: None,
        voluntary_context_switches: None,
        involuntary_context_switches: None,
        nice: None,
        cpu_affinity: None,
        futex_wait: None,
    };
    assert_eq!(
        thread_cpu_slice_summary(&[thread(1, None), thread(2, None)]),
        None,
        "no sampled rate yields no slice line"
    );
    let summary = thread_cpu_slice_summary(&[
        thread(1, Some(18.5)),
        thread(2, Some(72.0)),
        thread(3, Some(0.0)),
        thread(4, None),
    ])
    .expect("sampled rates render");
    assert_eq!(
        summary,
        format!(
            "{}: 1 20.4% · 2 79.6% · 3 0.0%",
            t("proc_insights.cpu_slices")
        )
    );
}

#[test]
fn thread_local_storage_summary_renders_static_block_sizing() {
    use taskforest_core::core::process_telemetry::ThreadLocalStorageSizing;
    assert_eq!(
        thread_local_storage_summary(&ThreadLocalStorageSizing::default()),
        None,
        "an empty sizing yields no line"
    );
    let summary = thread_local_storage_summary(&ThreadLocalStorageSizing {
        static_block_bytes: Some(96),
        initialized_bytes: Some(64),
        align_bytes: Some(16),
    })
    .expect("sizing renders");
    assert_eq!(
        summary,
        format!(
            "{}: {} 96 B · {} 64 B · {} 16 B",
            t("proc_insights.tls"),
            t("proc_insights.tls_static_block"),
            t("proc_insights.tls_initialized"),
            t("proc_insights.tls_align"),
        )
    );
    let partial = thread_local_storage_summary(&ThreadLocalStorageSizing {
        static_block_bytes: Some(25),
        ..ThreadLocalStorageSizing::default()
    })
    .expect("partial sizing renders");
    assert_eq!(
        partial,
        format!(
            "{}: {} 25 B",
            t("proc_insights.tls"),
            t("proc_insights.tls_static_block"),
        ),
        "absent sizing counters are omitted rather than fabricated"
    );
}

#[test]
fn privilege_anomaly_summary_lists_critical_effective_and_permitted_caps() {
    use crate::presentation::privilege_anomaly_summary;
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::ProcessCapabilities;
    use taskmanager_application::i18n::t;

    let caps = ProcessCapabilities::from_masks(
        DeviceState::healthy(1),
        Some(0),
        Some((1 << 10) | (1 << 12) | (1 << 21)),
        Some((1 << 10) | (1 << 21)),
        Some((1 << 10) | (1 << 12) | (1 << 21)),
        Some(0),
    );
    assert_eq!(
        privilege_anomaly_summary(&caps).as_deref(),
        Some(
            format!(
                "CAP_NET_ADMIN ({}) · CAP_SYS_ADMIN ({})",
                t("proc_insights.anomaly_permitted"),
                t("proc_insights.anomaly_effective"),
            )
            .as_str()
        )
    );
    let clean = ProcessCapabilities::from_masks(
        DeviceState::healthy(1),
        Some(0),
        Some(1 << 10),
        Some(1 << 10),
        Some(1 << 10),
        Some(0),
    );
    assert_eq!(
        privilege_anomaly_summary(&clean),
        None,
        "non-critical capabilities raise no anomaly line"
    );
}

#[test]
fn application_protocol_summary_lists_inferred_protocol_counts() {
    use crate::presentation::application_protocol_summary;
    use taskforest_core::core::process_telemetry::{
        ConnectionAddressFamily, ConnectionEndpoint, ConnectionState, ConnectionTransport,
        ProcessConnection,
    };
    use taskmanager_application::i18n::t;

    let connection = |transport: ConnectionTransport, remote_port: u16| ProcessConnection {
        transport,
        family: ConnectionAddressFamily::Ipv4,
        local: std::net::SocketAddr::from(([127, 0, 0, 1], 40_000)).into(),
        remote: std::net::SocketAddr::from(([10, 20, 0, 8], remote_port)).into(),
        state: ConnectionState::Established,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    };
    assert_eq!(
        application_protocol_summary(&[connection(ConnectionTransport::Tcp, 9000)]),
        None,
        "connections without an unambiguous mapping raise no line"
    );
    let summary = application_protocol_summary(&[
        connection(ConnectionTransport::Tcp, 443),
        connection(ConnectionTransport::Udp, 53),
        connection(ConnectionTransport::Tcp, 443),
        ProcessConnection {
            transport: ConnectionTransport::Local,
            family: ConnectionAddressFamily::Local,
            local: ConnectionEndpoint::local("/run/taskmanager.sock"),
            remote: ConnectionEndpoint::Unspecified,
            state: ConnectionState::Listen,
            provider_key: None,
            rtt_ms: None,
            send_queue_bytes: None,
            recv_queue_bytes: None,
        },
    ])
    .expect("inferred protocols render");
    assert_eq!(
        summary,
        format!("{}: HTTPS 2 · DNS 1", t("proc_insights.protocol_inference"))
    );
}

#[test]
fn orphan_socket_leak_summary_renders_half_closed_and_ownerless_listeners() {
    use crate::presentation::orphan_socket_leak_summary;
    use taskforest_core::core::metrics::ListeningSocket;
    use taskforest_core::core::process_telemetry::{
        ConnectionAddressFamily, ConnectionState, ConnectionTransport, ProcessConnection,
    };
    use taskmanager_application::i18n::t;

    let close_wait = ProcessConnection {
        transport: ConnectionTransport::Tcp,
        family: ConnectionAddressFamily::Ipv4,
        local: std::net::SocketAddr::from(([127, 0, 0, 1], 40_000)).into(),
        remote: std::net::SocketAddr::from(([10, 20, 0, 8], 443)).into(),
        state: ConnectionState::CloseWait,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    };
    let listener = |transport: ConnectionTransport, port: u16, pid: Option<u32>| ListeningSocket {
        transport,
        family: ConnectionAddressFamily::Ipv4,
        local: std::net::SocketAddr::from(([0, 0, 0, 0], port)).into(),
        pid,
        process_name: pid.map(|_| "daemon".to_owned()),
    };
    assert_eq!(
        orphan_socket_leak_summary(&[], &[listener(ConnectionTransport::Tcp, 8080, Some(4242))]),
        None,
        "owned listeners and no close-wait state raise no leak line"
    );
    let summary = orphan_socket_leak_summary(
        &[close_wait],
        &[
            listener(ConnectionTransport::Tcp, 8080, Some(4242)),
            listener(ConnectionTransport::Udp, 5353, None),
        ],
    )
    .expect("close-wait connection and ownerless listener render");
    assert_eq!(
        summary,
        format!(
            "{}: 1 {} · 1 {} (UDP 0.0.0.0:5353)",
            t("proc_insights.socket_leak_audit"),
            t("proc_insights.half_closed"),
            t("proc_insights.orphan_listener"),
        )
    );
    let plural = orphan_socket_leak_summary(
        &[],
        &[
            listener(ConnectionTransport::Udp, 5353, None),
            listener(ConnectionTransport::Tcp, 8080, None),
        ],
    )
    .expect("multiple ownerless listeners render");
    assert_eq!(
        plural,
        format!(
            "{}: 2 {} (UDP 0.0.0.0:5353, TCP 0.0.0.0:8080)",
            t("proc_insights.socket_leak_audit"),
            t("proc_insights.orphan_listeners"),
        )
    );
}

#[test]
fn thread_churn_summary_renders_only_real_churn() {
    use taskforest_core::core::process_telemetry::ThreadChurn;
    assert_eq!(
        thread_churn_summary(&ThreadChurn {
            spawned: 0,
            exited: 0
        }),
        None,
        "stable frames raise no churn warning"
    );
    let summary = thread_churn_summary(&ThreadChurn {
        spawned: 1,
        exited: 2,
    })
    .expect("churn renders");
    assert_eq!(
        summary,
        format!(
            "{}: {} 1 · {} 2",
            t("proc_insights.thread_churn"),
            t("proc_insights.spawned"),
            t("proc_insights.exited"),
        )
    );
}

#[test]
fn handle_leak_trend_shares_the_memory_trend_classifier() {
    let rising: Vec<f32> = (0..60).map(|index| (128 + index) as f32).collect();
    assert_eq!(
        handle_leak_trend_summary(&rising).as_deref(),
        Some(t("proc_insights.handle_trend_growing"))
    );
    let flat = vec![64.0; 60];
    assert_eq!(
        handle_leak_trend_summary(&flat).as_deref(),
        Some(t("proc_insights.handle_trend_stable"))
    );
    let falling: Vec<f32> = (0..60).map(|index| (256 - index) as f32).collect();
    assert_eq!(
        handle_leak_trend_summary(&falling).as_deref(),
        Some(t("proc_insights.handle_trend_shrinking"))
    );
    assert_eq!(
        handle_leak_trend_summary(&[128.0, 129.0]),
        None,
        "fewer than six samples yield no verdict"
    );
    assert_eq!(
        handle_leak_trend_summary(&[0.0; 60]),
        None,
        "a zero-based history has no relative trend"
    );
}

#[test]
fn memory_leak_trend_summary_classifies_long_term_direction() {
    use taskmanager_application::i18n::t;

    let rising: Vec<f32> = (0..60).map(|index| (256 + index) as f32 * 1024.0).collect();
    assert_eq!(
        memory_leak_trend_summary(&rising),
        Some(t("proc_insights.memory_trend_growing").to_owned())
    );
    let falling: Vec<f32> = (0..60).map(|index| (316 - index) as f32 * 1024.0).collect();
    assert_eq!(
        memory_leak_trend_summary(&falling),
        Some(t("proc_insights.memory_trend_shrinking").to_owned())
    );
    let flat = vec![1024.0; 60];
    assert_eq!(
        memory_leak_trend_summary(&flat),
        Some(t("proc_insights.memory_trend_stable").to_owned())
    );
    assert_eq!(memory_leak_trend_summary(&[1.0, 2.0, 3.0]), None);
    assert_eq!(memory_leak_trend_summary(&[]), None);
    let mut sparse = rising.clone();
    sparse[0] = f32::NAN;
    assert_eq!(
        memory_leak_trend_summary(&sparse),
        Some(t("proc_insights.memory_trend_growing").to_owned()),
        "non-finite samples are excluded, never classified"
    );
}

#[test]
fn memfd_seal_names_decode_known_bits_and_keep_unknown_hex() {
    assert_eq!(memfd_seal_names(0), "");
    assert_eq!(memfd_seal_names(0x1), "F_SEAL_WRITE");
    assert_eq!(
        memfd_seal_names(0x7),
        "F_SEAL_WRITE+F_SEAL_SHRINK+F_SEAL_GROW"
    );
    assert_eq!(
        memfd_seal_names(0xf),
        "F_SEAL_WRITE+F_SEAL_SHRINK+F_SEAL_GROW+F_SEAL_SEAL"
    );
    assert_eq!(
        memfd_seal_names(0x10),
        "0x10",
        "unknown bits stay visible as hex"
    );
}

#[test]
fn kernel_event_notifier_summary_renders_observed_fdinfo_fields() {
    use taskforest_core::core::process_telemetry::{KernelEventNotifier, KernelNotifierKind};
    assert_eq!(
        kernel_event_notifier_summary(&[]),
        None,
        "empty notifier inventory yields no section"
    );
    let summary = kernel_event_notifier_summary(&[
        KernelEventNotifier {
            fd: 15,
            kind: KernelNotifierKind::Eventfd,
            eventfd_count: Some(7),
            eventfd_semaphore: Some(false),
            signal_mask: None,
            timer_clock_id: None,
        },
        KernelEventNotifier {
            fd: 16,
            kind: KernelNotifierKind::Signalfd,
            eventfd_count: None,
            eventfd_semaphore: None,
            signal_mask: Some(1),
            timer_clock_id: None,
        },
        KernelEventNotifier {
            fd: 17,
            kind: KernelNotifierKind::Timerfd,
            eventfd_count: None,
            eventfd_semaphore: None,
            signal_mask: None,
            timer_clock_id: Some(1),
        },
    ])
    .expect("notifier inventory renders");
    assert!(summary.contains(&format!("{} · 3", t("proc_insights.kernel_notifiers"))));
    assert!(summary.contains(&format!(
        "fd 15 [eventfd] · {} 7",
        t("proc_insights.notifier_count")
    )));
    assert!(summary.contains(&format!(
        "fd 16 [signalfd] · {} 0x1",
        t("proc_insights.notifier_signal_mask")
    )));
    assert!(summary.contains(&format!(
        "fd 17 [timerfd] · {} 1",
        t("proc_insights.notifier_timer_clock")
    )));
    assert!(
        !summary.contains(t("proc_insights.notifier_semaphore")),
        "a non-semaphore eventfd does not claim semaphore mode: {summary}"
    );
}

#[test]
fn epoll_subscription_summary_renders_observed_watch_fields() {
    use taskforest_core::core::process_telemetry::EpollSubscription;
    assert_eq!(
        epoll_subscription_summary(&[]),
        None,
        "empty subscription inventory yields no section"
    );
    let summary = epoll_subscription_summary(&[
        EpollSubscription {
            epoll_fd: 18,
            watched_fd: 3,
            events: 0x005,
            data: Some(4242),
        },
        EpollSubscription {
            epoll_fd: 18,
            watched_fd: 7,
            events: 0x004,
            data: None,
        },
    ])
    .expect("subscription inventory renders");
    assert!(summary.contains(&format!("{} · 2", t("proc_insights.epoll_subscriptions"))));
    assert!(summary.contains(&format!(
        "epoll 18 ← 3 {} · {} 0x5 · {} · {} · {} 4242",
        t("proc_insights.watched"),
        t("proc_insights.interest_mask"),
        t("proc_insights.read_interest"),
        t("proc_insights.write_interest"),
        t("proc_insights.watch_userdata"),
    )));
    let second = summary
        .lines()
        .nth(2)
        .expect("the second line is the write-only watch");
    assert_eq!(
        second,
        format!(
            "epoll 18 ← 7 {} · {} 0x4 · {}",
            t("proc_insights.watched"),
            t("proc_insights.interest_mask"),
            t("proc_insights.write_interest"),
        )
    );
}

#[test]
fn open_file_row_renders_decoded_memfd_seals() {
    let mut open = taskforest_core::core::process_telemetry::OpenFileEntry {
        fd: 11,
        kind: taskforest_core::core::process_telemetry::OpenFileKind::File,
        target: Some("/memfd:telemetry (deleted)".into()),
        deleted: true,
        seals: Some(0x5),
    };
    let row = format_open_file_row(&open, "unreadable");
    assert!(
        row.contains("F_SEAL_WRITE+F_SEAL_GROW"),
        "seal names decode onto the open-file row: {row}"
    );
    open.seals = Some(0);
    let row = format_open_file_row(&open, "unreadable");
    assert!(
        row.contains(&format!(
            "{} {}",
            t("proc_insights.seals"),
            t("proc_insights.seals_none")
        )),
        "a zero mask renders the honest none marker: {row}"
    );
}

#[test]
fn open_file_row_renders_device_node_class() {
    let gpu = taskforest_core::core::process_telemetry::OpenFileEntry {
        fd: 12,
        kind: taskforest_core::core::process_telemetry::OpenFileKind::Device,
        target: Some("/dev/dri/card0".into()),
        deleted: false,
        seals: None,
    };
    assert_eq!(
        format_open_file_row(&gpu, "unreadable"),
        "fd 12 [device:gpu] → /dev/dri/card0"
    );
    let accelerator = taskforest_core::core::process_telemetry::OpenFileEntry {
        fd: 13,
        kind: taskforest_core::core::process_telemetry::OpenFileKind::Device,
        target: Some("/dev/dri/renderD128".into()),
        deleted: false,
        seals: None,
    };
    assert_eq!(
        format_open_file_row(&accelerator, "unreadable"),
        "fd 13 [device:acceleration] → /dev/dri/renderD128"
    );
    let virtualization = taskforest_core::core::process_telemetry::OpenFileEntry {
        fd: 14,
        kind: taskforest_core::core::process_telemetry::OpenFileKind::Device,
        target: Some("/dev/kvm".into()),
        deleted: false,
        seals: None,
    };
    assert_eq!(
        format_open_file_row(&virtualization, "unreadable"),
        "fd 14 [device:virtualization] → /dev/kvm"
    );
    // A device node without a readable target keeps the plain device class.
    let unreadable = taskforest_core::core::process_telemetry::OpenFileEntry {
        fd: 15,
        kind: taskforest_core::core::process_telemetry::OpenFileKind::Device,
        target: None,
        deleted: false,
        seals: None,
    };
    assert_eq!(
        format_open_file_row(&unreadable, "unreadable"),
        "fd 15 [device] → unreadable"
    );
}

#[test]
fn process_resource_rows_render_cgroup_memory_high_beside_hard_and_cpu_limits() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::{
        ProcessResourceObservations, ProcessResourceSnapshot,
    };
    use taskforest_core::{ProviderId, ResourceGroupMembership, ResourceObservation};

    let snapshot = ProcessResourceSnapshot::from_observations(
        DeviceState::healthy(10),
        ProcessResourceObservations {
            resource_groups: ResourceObservation::current(
                vec![ResourceGroupMembership {
                    provider: ProviderId::borrowed("linux.cgroup"),
                    native_hierarchy_id: Some(0),
                    capabilities: Vec::new(),
                    native_locator: "/system.slice/telemetry.scope".into(),
                }],
                10,
            ),
            memory_usage_bytes: ResourceObservation::current(384 * 1024 * 1024, 10),
            memory_limit: ResourceObservation::current(LimitValue::Value(1024 * 1024 * 1024), 10),
            memory_high_limit: ResourceObservation::current(
                LimitValue::Value(768 * 1024 * 1024),
                10,
            ),
            cpu_time_quota_micros: ResourceObservation::current(LimitValue::Value(150_000), 10),
            cpu_time_period_micros: ResourceObservation::current(100_000, 10),
            process_count: ResourceObservation::current(7, 10),
            process_limit: ResourceObservation::current(LimitValue::Value(64), 10),
            ..ProcessResourceObservations::default()
        },
        Vec::new(),
    );
    let rows = process_resource_rows(&snapshot);
    let value = |key: &'static str| {
        rows.iter()
            .find(|(label, _)| label == t(key))
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(
        value("proc_insights.memory_high"),
        Some(crate::presentation::bytes(768 * 1024 * 1024).as_str()),
        "the soft memory ceiling renders as its own owner-formatted row"
    );
    assert!(
        value("common.memory")
            .is_some_and(|row| row.contains(&crate::presentation::bytes(1024 * 1024 * 1024))),
        "the hard memory ceiling stays visible beside it"
    );
    assert_eq!(
        value("proc_insights.cpu_quota"),
        Some("CPU 150%"),
        "the CPU quota remains the shared owner percentage"
    );
    assert_eq!(
        value("proc_insights.pids"),
        Some(format!("7 / 64 {} (11%)", t("proc_insights.pids")).as_str())
    );
    assert_eq!(
        value("proc_insights.resource_group"),
        Some("/system.slice/telemetry.scope")
    );
}
