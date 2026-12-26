use std::net::SocketAddr;

use crate::core::DeviceState;
use crate::core::identity::ProviderId;

use super::*;

#[test]
fn legacy_ipv4_connection_json_round_trips_without_wire_shape_changes() {
    let legacy = serde_json::json!({
        "protocol": "tcp",
        "local": "127.0.0.1:8080",
        "remote": "10.0.0.2:443",
        "state": "established",
        "provider_key": 42
    });

    let decoded: ProcessConnection =
        serde_json::from_value(legacy.clone()).expect("legacy IPv4 connection should decode");
    assert_eq!(decoded.transport, ConnectionTransport::Tcp);
    assert_eq!(decoded.family, ConnectionAddressFamily::Ipv4);
    assert_eq!(decoded.local.to_string(), "127.0.0.1:8080");

    let encoded =
        serde_json::to_value(decoded).expect("IPv4 connection should serialize compatibly");
    assert_eq!(encoded, legacy);
}

#[test]
fn legacy_ipv6_protocol_alias_splits_transport_from_family() {
    let legacy = serde_json::json!({
        "protocol": "udp6",
        "local": "[::1]:5353",
        "remote": "[::1]:53",
        "state": "unconnected",
        "provider_key": 43
    });

    let decoded: ProcessConnection =
        serde_json::from_value(legacy.clone()).expect("legacy IPv6 connection should decode");
    assert_eq!(decoded.transport, ConnectionTransport::Udp);
    assert_eq!(decoded.family, ConnectionAddressFamily::Ipv6);
    assert_eq!(serde_json::to_value(decoded).unwrap(), legacy);
}

#[test]
fn all_legacy_inet_protocol_names_remain_wire_compatible() {
    for (protocol, local, remote, transport, family) in [
        (
            "tcp",
            "127.0.0.1:80",
            "10.0.0.1:443",
            ConnectionTransport::Tcp,
            ConnectionAddressFamily::Ipv4,
        ),
        (
            "tcp6",
            "[::1]:80",
            "[2001:db8::1]:443",
            ConnectionTransport::Tcp,
            ConnectionAddressFamily::Ipv6,
        ),
        (
            "udp",
            "127.0.0.1:53",
            "10.0.0.1:53",
            ConnectionTransport::Udp,
            ConnectionAddressFamily::Ipv4,
        ),
        (
            "udp6",
            "[::1]:53",
            "[2001:db8::1]:53",
            ConnectionTransport::Udp,
            ConnectionAddressFamily::Ipv6,
        ),
    ] {
        let legacy = serde_json::json!({
            "protocol": protocol,
            "local": local,
            "remote": remote,
            "state": "unconnected",
            "provider_key": 99
        });
        let decoded: ProcessConnection =
            serde_json::from_value(legacy.clone()).expect("legacy INET connection");
        assert_eq!(decoded.transport, transport);
        assert_eq!(decoded.family, family);
        assert_eq!(serde_json::to_value(decoded).unwrap(), legacy);
    }
}

#[test]
fn local_and_opaque_endpoints_never_require_dummy_ip_addresses() {
    let local = ProcessConnection {
        transport: ConnectionTransport::Local,
        family: ConnectionAddressFamily::Local,
        local: ConnectionEndpoint::local("/run/taskmanager.sock"),
        remote: ConnectionEndpoint::Unspecified,
        state: ConnectionState::Listen,
        provider_key: Some(44.into()),
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    };
    let local_json = serde_json::to_value(&local).expect("local connection should serialize");
    assert_eq!(local_json["protocol"], "local");
    assert_eq!(local_json["family"], "local");
    assert_eq!(
        local_json["local"],
        serde_json::json!({"kind": "local", "path": "/run/taskmanager.sock"})
    );
    assert_eq!(
        local_json["remote"],
        serde_json::json!({"kind": "unspecified"})
    );
    assert!(!local_json.to_string().contains("0.0.0.0"));
    assert_eq!(
        serde_json::from_value::<ProcessConnection>(local_json).unwrap(),
        local
    );

    let opaque = ProcessConnection {
        transport: ConnectionTransport::Other("native-stream".into()),
        family: ConnectionAddressFamily::Other("native-family".into()),
        local: ConnectionEndpoint::opaque("namespace:channel-7"),
        remote: ConnectionEndpoint::Unspecified,
        state: ConnectionState::Unknown,
        provider_key: Some(ConnectionProviderKey::Composite(vec![
            "namespace".into(),
            "channel-7".into(),
        ])),
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    };
    let opaque_json = serde_json::to_value(&opaque).expect("opaque connection should serialize");
    assert_eq!(opaque_json["protocol"], "native-stream");
    assert_eq!(opaque_json["family"], "native-family");
    assert_eq!(
        opaque_json["provider_key"],
        serde_json::json!({"parts": ["namespace", "channel-7"]})
    );
    assert_eq!(
        serde_json::from_value::<ProcessConnection>(opaque_json).unwrap(),
        opaque
    );
}

#[test]
fn socket_address_conversion_and_display_preserve_ip_endpoint() {
    let address: SocketAddr = "[2001:db8::1]:443".parse().expect("fixture socket");
    let endpoint = ConnectionEndpoint::from(address);

    assert_eq!(endpoint.as_socket_addr(), Some(address));
    assert_eq!(endpoint.to_string(), "[2001:db8::1]:443");
}

#[test]
fn neutral_resource_group_api_preserves_legacy_snapshot_keys() {
    let groups = vec![ResourceGroupMembership {
        provider: ProviderId::borrowed("fixture.job-object"),
        native_hierarchy_id: Some(7),
        capabilities: vec!["memory".into(), "cpu".into()],
        native_locator: "job:fixture".into(),
    }];
    let snapshot = ProcessResourceSnapshot::from_observations(
        DeviceState::healthy(10),
        ProcessResourceObservations {
            resource_groups: ResourceObservation::current(groups, 10),
            memory_usage_bytes: ResourceObservation::current(64, 10),
            memory_limit: ResourceObservation::current(LimitValue::Value(128), 10),
            cpu_time_quota_micros: ResourceObservation::current(LimitValue::Value(20), 10),
            cpu_time_period_micros: ResourceObservation::current(100, 10),
            process_count: ResourceObservation::current(2, 10),
            process_limit: ResourceObservation::current(LimitValue::Value(4), 10),
            ..ProcessResourceObservations::default()
        },
        Vec::new(),
    );

    let value = serde_json::to_value(&snapshot).expect("resource snapshot should serialize");

    assert_eq!(value["groups"][0]["provider"], "fixture.job-object");
    assert_eq!(value["groups"][0]["path"], "job:fixture");
    assert_eq!(value["memory_current_bytes"], 64);
    assert_eq!(value["cpu_quota_us"]["value"], 20);
    assert_eq!(value["pids_current"], 2);
    assert!(value.get("resource_groups").is_none());

    let decoded: ProcessResourceSnapshot =
        serde_json::from_value(value).expect("legacy resource keys should decode");
    assert_eq!(
        decoded.current_resource_groups().unwrap()[0]
            .provider
            .as_str(),
        "fixture.job-object"
    );
    assert_eq!(
        decoded.current_resource_groups().unwrap()[0].capabilities,
        ["memory", "cpu"]
    );
    assert_eq!(decoded.current_memory_usage_bytes(), Some(64));
    assert_eq!(
        decoded.current_cpu_time_quota_micros(),
        Some(LimitValue::Value(20))
    );
    assert_eq!(decoded.current_process_count(), Some(2));
}

#[test]
fn thread_wait_kind_distinguishes_lock_io_run_queue_and_unknown_waits() {
    assert_eq!(
        ThreadWaitKind::from_observation(ThreadState::Sleep, Some("futex_wait_queue_me"), Some(0),),
        Some(ThreadWaitKind::KernelLock)
    );
    assert_eq!(
        ThreadWaitKind::from_observation(
            ThreadState::UninterruptibleSleep,
            Some("io_schedule"),
            Some(0),
        ),
        Some(ThreadWaitKind::UninterruptibleIo)
    );
    assert_eq!(
        ThreadWaitKind::from_observation(ThreadState::Running, None, Some(4_000_000)),
        Some(ThreadWaitKind::RunQueue)
    );
    assert_eq!(
        ThreadWaitKind::from_observation(ThreadState::Sleep, Some("poll_schedule"), Some(0)),
        Some(ThreadWaitKind::Other)
    );
    assert_eq!(
        ThreadWaitKind::from_observation(ThreadState::Running, None, None),
        None
    );
    assert_eq!(ThreadWaitKind::KernelLock.as_str(), "lock");
    assert_eq!(ThreadWaitKind::UninterruptibleIo.as_str(), "io");
}

#[test]
fn thread_pool_role_classifies_active_standby_and_unknown_honestly() {
    assert_eq!(
        classify_thread_pool_role(ThreadState::Running, None),
        ThreadPoolRole::Active,
        "a running thread is active even before a CPU rate is sampled"
    );
    assert_eq!(
        classify_thread_pool_role(ThreadState::Sleep, Some(0.0)),
        ThreadPoolRole::Standby,
        "a sleeping thread with a measured zero rate is standby"
    );
    assert_eq!(
        classify_thread_pool_role(ThreadState::Sleep, Some(12.5)),
        ThreadPoolRole::Active,
        "a sleeping thread with a positive rate is still an active worker"
    );
    assert_eq!(
        classify_thread_pool_role(ThreadState::Sleep, None),
        ThreadPoolRole::Unknown,
        "an unsampled sleeping thread is never guessed as standby"
    );
    assert_eq!(ThreadPoolRole::Active.as_str(), "active");
    assert_eq!(ThreadPoolRole::Standby.to_string(), "standby");

    let thread = |tid: u32, state: ThreadState, cpu_percent: Option<f32>| ProcessThreadInfo {
        tid,
        comm: format!("t{tid}"),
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
    let threads = ProcessThreads {
        state: DeviceState::healthy(10),
        threads: vec![
            thread(1, ThreadState::Running, None),
            thread(2, ThreadState::Sleep, Some(4.0)),
            thread(3, ThreadState::Sleep, Some(0.0)),
            thread(4, ThreadState::Sleep, None),
        ],
        tls: None,
        churn: None,
        wakeup_frequency: None,
    };
    let summary = threads.pool_summary();
    assert_eq!(
        summary,
        ThreadPoolSummary {
            active: 2,
            standby: 1,
            unknown: 1,
        }
    );
}

#[test]
fn capability_masks_decode_in_kernel_order_and_classify_risk() {
    let mask = (1_u64 << LinuxCapability::SysAdmin as u8)
        | (1_u64 << LinuxCapability::SysPtrace as u8)
        | (1_u64 << LinuxCapability::NetRaw as u8);
    let decoded = LinuxCapability::decode_mask(mask);
    assert_eq!(
        decoded,
        vec![
            LinuxCapability::NetRaw,
            LinuxCapability::SysPtrace,
            LinuxCapability::SysAdmin,
        ]
    );
    let capabilities = ProcessCapabilities::from_masks(
        DeviceState::healthy(10),
        Some(0),
        Some(mask),
        Some(mask),
        Some(mask),
        Some(0),
    );
    assert_eq!(capabilities.risk_level(), CapabilityRiskLevel::Critical);
    assert_eq!(
        capabilities
            .critical_effective_capabilities()
            .expect("effective mask"),
        vec![LinuxCapability::SysPtrace, LinuxCapability::SysAdmin]
    );
    assert_eq!(
        ProcessCapabilities::default().risk_level(),
        CapabilityRiskLevel::Unknown
    );
}

#[test]
fn privilege_escape_warning_requires_proven_isolation_capability_and_writable_root() {
    let capabilities = ProcessCapabilities::from_masks(
        DeviceState::healthy(10),
        Some(0),
        Some(1_u64 << LinuxCapability::SysAdmin as u8),
        Some(1_u64 << LinuxCapability::SysAdmin as u8),
        Some(1_u64 << LinuxCapability::SysAdmin as u8),
        Some(0),
    );
    let namespaces = LinuxNamespaceAudit::from_entries(
        DeviceState::healthy(10),
        vec![NamespaceAuditEntry {
            kind: LinuxNamespaceKind::Mount,
            status: NamespaceAuditStatus::Isolated {
                inode: 11,
                host_inode: 12,
            },
        }],
    );
    let isolation = ProcessIsolation {
        capabilities: Some(capabilities),
        namespaces: Some(namespaces),
        rootfs_read_only: Some(false),
        ..Default::default()
    };
    assert!(isolation.has_privilege_escape_risk());
    assert!(
        !ProcessIsolation {
            rootfs_read_only: Some(true),
            ..isolation
        }
        .has_privilege_escape_risk()
    );
}

#[test]
fn namespace_inode_parser_and_audit_order_are_deterministic() {
    assert_eq!(
        parse_namespace_inode("net:[4026531993]"),
        Some(4_026_531_993)
    );
    assert_eq!(parse_namespace_inode("mnt:[7]"), Some(7));
    assert_eq!(parse_namespace_inode("not-a-namespace"), None);
    let audit = LinuxNamespaceAudit::from_entries(
        DeviceState::healthy(10),
        vec![
            NamespaceAuditEntry {
                kind: LinuxNamespaceKind::Network,
                status: NamespaceAuditStatus::Isolated {
                    inode: 11,
                    host_inode: 12,
                },
            },
            NamespaceAuditEntry {
                kind: LinuxNamespaceKind::Pid,
                status: NamespaceAuditStatus::Host { inode: 13 },
            },
        ],
    );
    assert_eq!(audit.entries[0].kind, LinuxNamespaceKind::Pid);
    assert_eq!(audit.isolated_count(), 1);
    assert!(audit.is_container_like());
}

#[test]
fn mountinfo_root_parser_reads_only_the_slash_mount() {
    let text = "\
42 1 0:35 /@ / rw,noatime shared:1 - btrfs /dev/nvme0n1p6 rw\n\
40 42 0:9 / /dev rw,nosuid - devtmpfs devtmpfs rw\n";
    let entry = parse_mountinfo_root(text).expect("the / mount entry parses");
    assert_eq!(entry.fs_type, "btrfs");
    assert_eq!(entry.source, "/dev/nvme0n1p6");
    assert_eq!(entry.fs_root, "/@");
    assert_eq!(
        parse_mountinfo_root("1 0 0:1 / /proc rw - proc proc rw\n"),
        None,
        "a mountinfo without a / entry yields no root mount"
    );
    let overlay = "\
9 1 0:44 / / rw - overlay overlay rw\n";
    let entry = parse_mountinfo_root(overlay).expect("overlay root parses");
    assert_eq!(entry.fs_type, "overlay");
    assert_eq!(entry.fs_root, "/");
}

#[test]
fn mount_namespace_root_compares_namespace_inode_and_root_mount_against_host() {
    let host_mount = MountRootEntry {
        fs_type: "btrfs".into(),
        source: "/dev/nvme0n1p6".into(),
        fs_root: "/@".into(),
    };
    let container_mount = MountRootEntry {
        fs_type: "overlay".into(),
        source: "overlay".into(),
        fs_root: "/".into(),
    };
    let isolated = MountNamespaceRoot {
        state: DeviceState::healthy(10),
        root_path: Some("/".into()),
        namespace_inode: Some(2001),
        host_namespace_inode: Some(1001),
        root_mount: Some(container_mount.clone()),
        host_root_mount: Some(host_mount.clone()),
    };
    assert_eq!(isolated.is_namespace_isolated(), Some(true));
    assert_eq!(isolated.root_mount_diverges(), Some(true));
    assert_eq!(isolated.diverges_from_host(), Some(true));

    let same_namespace = MountNamespaceRoot {
        namespace_inode: Some(1001),
        root_mount: Some(container_mount.clone()),
        ..isolated.clone()
    };
    assert_eq!(same_namespace.is_namespace_isolated(), Some(false));
    assert_eq!(
        same_namespace.diverges_from_host(),
        Some(true),
        "a diverging root mount is still containerized in the host namespace"
    );

    let host = MountNamespaceRoot {
        namespace_inode: Some(1001),
        root_mount: Some(host_mount),
        ..isolated.clone()
    };
    assert_eq!(host.diverges_from_host(), Some(false));

    let unknown = MountNamespaceRoot::default();
    assert_eq!(unknown.is_namespace_isolated(), None);
    assert_eq!(unknown.root_mount_diverges(), None);
    assert_eq!(
        unknown.diverges_from_host(),
        None,
        "absent observations never default to host"
    );
}

/// The root mount comparison reads THREE independent fields — the
/// filesystem type, the source, and the exposed subtree. Each one alone must
/// be able to report a divergence: a container whose overlay happens to
/// share a source with the host is still a different root.
#[test]
fn mount_root_divergence_is_reported_for_each_differing_field() {
    let host = MountRootEntry {
        fs_type: "btrfs".into(),
        source: "/dev/nvme0n1p6".into(),
        fs_root: "/@".into(),
    };
    let base = MountNamespaceRoot {
        state: DeviceState::healthy(10),
        namespace_inode: Some(1001),
        host_namespace_inode: Some(1001),
        root_mount: Some(host.clone()),
        host_root_mount: Some(host.clone()),
        ..Default::default()
    };
    assert_eq!(
        base.root_mount_diverges(),
        Some(false),
        "an identical root mount does not diverge"
    );

    // Only the filesystem type differs.
    let different_type = MountNamespaceRoot {
        root_mount: Some(MountRootEntry {
            fs_type: "overlay".into(),
            ..host.clone()
        }),
        ..base.clone()
    };
    assert_eq!(different_type.root_mount_diverges(), Some(true));

    // Only the source differs.
    let different_source = MountNamespaceRoot {
        root_mount: Some(MountRootEntry {
            source: "overlay".into(),
            ..host.clone()
        }),
        ..base.clone()
    };
    assert_eq!(different_source.root_mount_diverges(), Some(true));

    // Only the exposed subtree differs.
    let different_root = MountNamespaceRoot {
        root_mount: Some(MountRootEntry {
            fs_root: "/".into(),
            ..host.clone()
        }),
        ..base.clone()
    };
    assert_eq!(different_root.root_mount_diverges(), Some(true));

    // A missing side has no answer at all — never a guessed divergence.
    let missing_process_mount = MountNamespaceRoot {
        root_mount: None,
        ..base.clone()
    };
    assert_eq!(missing_process_mount.root_mount_diverges(), None);
    let missing_host_mount = MountNamespaceRoot {
        host_root_mount: None,
        ..base
    };
    assert_eq!(missing_host_mount.root_mount_diverges(), None);
}

#[test]
fn cpu_affinity_list_parses_and_renders_ranges() {
    use crate::CpuAffinityList;
    let list = CpuAffinityList::parse("0-3,7,9-10").expect("range list parses");
    assert_eq!(list.cores, vec![0, 1, 2, 3, 7, 9, 10]);
    assert_eq!(list.range_text(), "0-3,7,9-10");

    let single = CpuAffinityList::parse("1").expect("single core parses");
    assert_eq!(single.cores, vec![1]);
    assert_eq!(single.range_text(), "1");

    let all = CpuAffinityList::parse("0-15").expect("all-core list parses");
    assert_eq!(all.cores.len(), 16);
    assert_eq!(all.range_text(), "0-15");

    assert_eq!(CpuAffinityList::parse("not-a-list"), None);
    assert_eq!(CpuAffinityList::parse(""), None);
    assert_eq!(
        CpuAffinityList::parse("5-2"),
        None,
        "a reversed range is malformed"
    );
    assert_eq!(
        CpuAffinityList::parse("0-15,0")
            .expect("overlapping list parses")
            .cores,
        vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        "duplicate cores are deduplicated, not duplicated"
    );
}

#[test]
fn writeback_pressure_classifies_dirty_backlog_against_resident_memory() {
    use crate::{MemoryRollup, WritebackPressure, writeback_pressure};

    let rollup = |rss: u64, private_dirty: u64, shared_dirty: u64| MemoryRollup {
        rss_bytes: Some(rss),
        private_dirty_bytes: Some(private_dirty),
        shared_dirty_bytes: Some(shared_dirty),
        ..MemoryRollup::default()
    };
    // 20 MiB dirty against 128 MiB RSS is below the 25% band.
    assert_eq!(
        writeback_pressure(&rollup(
            128 * 1024 * 1024,
            16 * 1024 * 1024,
            4 * 1024 * 1024
        )),
        Some(WritebackPressure::Normal)
    );
    // 32 MiB dirty against 128 MiB RSS sits exactly on the band.
    assert_eq!(
        writeback_pressure(&rollup(
            128 * 1024 * 1024,
            24 * 1024 * 1024,
            8 * 1024 * 1024
        )),
        Some(WritebackPressure::Elevated)
    );
    // A missing dirty counter yields no verdict rather than a default.
    assert_eq!(
        writeback_pressure(&MemoryRollup {
            rss_bytes: Some(128 * 1024 * 1024),
            ..MemoryRollup::default()
        }),
        None,
        "absent counters never default to a pressure verdict"
    );
    assert_eq!(WritebackPressure::Elevated.as_str(), "elevated");
    assert_eq!(WritebackPressure::Normal.as_str(), "normal");
}

#[test]
fn context_switch_trigger_census_categorizes_voluntary_and_preempted_switches() {
    use crate::{ThreadWaitKind, context_switch_trigger_census};
    let thread = |tid: u32,
                  wait_kind: Option<ThreadWaitKind>,
                  voluntary: Option<u64>,
                  involuntary: Option<u64>| ProcessThreadInfo {
        tid,
        comm: format!("t{tid}"),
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
    };
    let census = context_switch_trigger_census(&[
        thread(1, Some(ThreadWaitKind::KernelLock), Some(1_234), Some(56)),
        thread(
            2,
            Some(ThreadWaitKind::UninterruptibleIo),
            Some(12),
            Some(0),
        ),
        thread(3, None, None, None),
    ])
    .expect("observed triggers yield a census");
    assert_eq!(census.voluntary_total, 1_246);
    assert_eq!(census.involuntary_total, 56);
    assert_eq!(census.lock_waits, 1);
    assert_eq!(census.io_sleeps, 1);
    assert_eq!(
        census.preempted, 1,
        "only a thread with involuntary > 0 is preempted"
    );
    assert_eq!(
        context_switch_trigger_census(&[thread(3, None, None, None)]),
        None,
        "an inventory with no observed trigger yields no census"
    );
}

#[test]
fn futex_syscall_parser_reads_wait_parameters_only() {
    use crate::{FutexWaitParameters, parse_futex_syscall};
    // x86_64 futex syscall (202): uaddr, op (FUTEX_WAIT_BITSET|PRIVATE|CLOCK_REALTIME), val.
    let wait = parse_futex_syscall(
        "202 0x7fd13eefe700 0x189 0x0 0x0 0x0 0xffffffff 0x7fd13eefe5f8 0x7fd13f8b45c2",
        202,
    )
    .expect("futex wait parses");
    assert_eq!(wait.uaddr, 0x7fd1_3eef_e700);
    assert_eq!(wait.op, 0x189);
    assert_eq!(wait.value, 0);
    assert!(wait.is_wait());
    assert!(wait.is_private());
    assert!(wait.is_clock_realtime());

    let wake = "202 0x7fd13eefe700 0x1 0x1 0x0 0x0 0x0 0x7fd13eefe5f8 0x7fd13f8b45c2";
    assert_eq!(
        parse_futex_syscall(wake, 202),
        None,
        "a FUTEX_WAKE is not a wait and yields no wait parameters"
    );
    assert_eq!(
        parse_futex_syscall("202 0x1 0x80 0x2 0x0 0x0 0x0 0x0 0x0", 202),
        Some(FutexWaitParameters {
            uaddr: 1,
            op: 0x80,
            value: 2,
        })
    );
    assert_eq!(
        parse_futex_syscall("running", 202),
        None,
        "a running thread has no blocked syscall arguments"
    );
    assert_eq!(
        parse_futex_syscall("0 0x7fd13eefe700 0x189 0x0 0x0 0x0 0x0 0x0 0x0", 202),
        None,
        "a non-futex syscall number is not misread as a futex wait"
    );
}

#[test]
fn futex_contention_groups_waiters_by_shared_address() {
    use crate::{FutexWaitParameters, futex_contention_groups};
    let thread = |tid: u32, futex_wait: Option<FutexWaitParameters>| ProcessThreadInfo {
        tid,
        comm: format!("t{tid}"),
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
        futex_wait,
    };
    let wait = |uaddr: u64| FutexWaitParameters {
        uaddr,
        op: 0x189,
        value: 2,
    };
    let groups = futex_contention_groups(&[
        thread(30, Some(wait(0x2000))),
        thread(10, Some(wait(0x1000))),
        thread(20, Some(wait(0x1000))),
        thread(40, None),
    ]);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].uaddr, 0x1000);
    assert_eq!(groups[0].tids, vec![10, 20]);
    assert_eq!(groups[1].uaddr, 0x2000);
    assert_eq!(groups[1].tids, vec![30]);
    assert!(futex_contention_groups(&[thread(1, None)]).is_empty());
}

#[test]
fn thread_cpu_slices_are_normalized_over_the_sampled_rates() {
    use crate::thread_cpu_slices;
    let thread = |tid: u32, cpu_percent: Option<f32>| ProcessThreadInfo {
        tid,
        comm: format!("t{tid}"),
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
    assert!(
        thread_cpu_slices(&[thread(1, None), thread(2, None)]).is_empty(),
        "no sampled rates yield no slices"
    );
    let slices = thread_cpu_slices(&[
        thread(1, Some(18.5)),
        thread(2, Some(72.0)),
        thread(3, Some(0.0)),
        thread(4, None),
    ]);
    assert_eq!(slices.len(), 3);
    assert_eq!(slices[0].tid, 1);
    assert!((slices[0].share_percent - 20.441_988).abs() < 0.01);
    assert!((slices[1].share_percent - 79.558_011).abs() < 0.01);
    assert_eq!(slices[2].share_percent, 0.0);
    assert!(
        thread_cpu_slices(&[thread(1, Some(0.0)), thread(2, Some(0.0))])
            .iter()
            .all(|slice| slice.share_percent == 0.0),
        "an all-zero sampled total yields real zero slices"
    );
    let churn = crate::ThreadChurn {
        spawned: 2,
        exited: 1,
    };
    assert_eq!(churn.total(), 3);
}

#[test]
fn code_injection_indicators_flag_wx_and_anonymous_exec_regions() {
    use crate::{CodeInjectionIndicatorKind, MemoryRegion, code_injection_indicators};
    let region =
        |start: u64, readable: bool, writable: bool, executable: bool, pathname: Option<&str>| {
            MemoryRegion {
                start,
                end: start + 0x1000,
                readable,
                writable,
                executable,
                shared: false,
                file_offset: 0,
                inode: 0,
                pathname: pathname.map(ToOwned::to_owned),
            }
        };
    assert!(
        code_injection_indicators(&[]).is_empty(),
        "an empty map yields no indicators"
    );
    let clean = [
        region(0x1000, true, false, true, Some("/opt/app/bin")),
        region(0x2000, true, false, true, Some("[vdso]")),
        region(0x3000, true, true, false, Some("[heap]")),
        region(0x4000, true, false, false, None),
    ];
    assert!(
        code_injection_indicators(&clean).is_empty(),
        "named code, [vdso], heap, and non-executable anonymous regions are clean"
    );
    let indicators = code_injection_indicators(&[
        region(0x9000, true, false, true, None),
        region(0x5000, true, true, true, Some("/tmp/payload.so")),
        region(0x7000, true, true, true, None),
    ]);
    assert_eq!(indicators.len(), 3);
    assert_eq!(indicators[0].start, 0x5000);
    assert_eq!(
        indicators[0].kind,
        CodeInjectionIndicatorKind::WritableExecutable
    );
    assert_eq!(indicators[1].start, 0x7000);
    assert_eq!(
        indicators[1].kind,
        CodeInjectionIndicatorKind::WritableExecutable,
        "a W+X anonymous region yields the W+X indicator once, not a duplicate"
    );
    assert_eq!(indicators[2].start, 0x9000);
    assert_eq!(
        indicators[2].kind,
        CodeInjectionIndicatorKind::AnonymousExecutable
    );
}

#[test]
fn application_protocol_inference_uses_only_unambiguous_ports() {
    use crate::{
        ApplicationProtocol, ConnectionAddressFamily, ConnectionEndpoint, ConnectionState,
        ConnectionTransport, ProcessConnection, application_protocol_census,
        infer_application_protocol,
    };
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
        infer_application_protocol(&connection(ConnectionTransport::Tcp, 80)),
        Some(ApplicationProtocol::Http)
    );
    assert_eq!(
        infer_application_protocol(&connection(ConnectionTransport::Tcp, 443)),
        Some(ApplicationProtocol::Https)
    );
    assert_eq!(
        infer_application_protocol(&connection(ConnectionTransport::Tcp, 22)),
        Some(ApplicationProtocol::Ssh)
    );
    assert_eq!(
        infer_application_protocol(&connection(ConnectionTransport::Tcp, 6379)),
        Some(ApplicationProtocol::Redis)
    );
    assert_eq!(
        infer_application_protocol(&connection(ConnectionTransport::Tcp, 53)),
        Some(ApplicationProtocol::Dns)
    );
    assert_eq!(
        infer_application_protocol(&connection(ConnectionTransport::Udp, 53)),
        Some(ApplicationProtocol::Dns)
    );
    assert_eq!(
        infer_application_protocol(&connection(ConnectionTransport::Udp, 443)),
        None,
        "UDP 443 is not inferred without socket-characteristic evidence"
    );
    assert_eq!(
        infer_application_protocol(&connection(ConnectionTransport::Tcp, 8080)),
        None,
        "an unknown port is never guessed"
    );
    let local = ProcessConnection {
        transport: ConnectionTransport::Local,
        family: ConnectionAddressFamily::Local,
        local: ConnectionEndpoint::local("/run/taskmanager.sock"),
        remote: ConnectionEndpoint::Unspecified,
        state: ConnectionState::Listen,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    };
    assert_eq!(infer_application_protocol(&local), None);
    let census = application_protocol_census(&[
        connection(ConnectionTransport::Tcp, 443),
        connection(ConnectionTransport::Tcp, 80),
        connection(ConnectionTransport::Tcp, 80),
        connection(ConnectionTransport::Udp, 53),
        connection(ConnectionTransport::Tcp, 9000),
        local,
    ]);
    assert_eq!(census.len(), 3);
    assert_eq!(census[0].protocol, ApplicationProtocol::Http);
    assert_eq!(census[0].connections, 2);
    assert_eq!(census[1].protocol, ApplicationProtocol::Https);
    assert_eq!(census[1].connections, 1);
    assert_eq!(census[2].protocol, ApplicationProtocol::Dns);
    assert_eq!(census[2].connections, 1);
    assert_eq!(ApplicationProtocol::Https.label(), "HTTPS");
}

#[test]
fn privilege_anomalies_flag_critical_effective_and_permitted_bits() {
    use crate::{
        CapabilityRiskLevel, LinuxCapability, PrivilegeAnomalyKind, ProcessCapabilities,
        privilege_anomalies,
    };
    let caps = ProcessCapabilities::from_masks(
        DeviceState::healthy(1),
        Some(0),
        Some((1 << 10) | (1 << 12) | (1 << 21)),
        Some((1 << 10) | (1 << 21)),
        Some((1 << 10) | (1 << 12) | (1 << 21)),
        Some(0),
    );
    assert_eq!(caps.risk_level(), CapabilityRiskLevel::Critical);
    let anomalies = privilege_anomalies(&caps);
    assert_eq!(anomalies.len(), 2);
    assert_eq!(anomalies[0].capability, LinuxCapability::NetAdmin);
    assert_eq!(anomalies[0].kind, PrivilegeAnomalyKind::CriticalPermitted);
    assert_eq!(anomalies[1].capability, LinuxCapability::SysAdmin);
    assert_eq!(anomalies[1].kind, PrivilegeAnomalyKind::CriticalEffective);
    let clean = ProcessCapabilities::from_masks(
        DeviceState::healthy(1),
        Some(0),
        Some(1 << 10),
        Some(1 << 10),
        Some(1 << 10),
        Some(0),
    );
    assert!(privilege_anomalies(&clean).is_empty());
    let unknown = ProcessCapabilities::from_masks(
        DeviceState::healthy(1),
        Some(0),
        Some(1 << 21),
        None,
        Some(1 << 21),
        Some(0),
    );
    assert!(!anomalies.is_empty());
    assert!(privilege_anomalies(&unknown).is_empty());
}
