// test-intent: behavior
//! Facet summary sections rendered over the shared fixture insights snapshot.

use super::Session;
use super::census_tests::{demo_properties_text, seed_demo_insights};
use taskforest_core::core::process_telemetry::{TracingCapabilityGate, TracingLane};
use taskmanager_application::i18n::{self, Language, with_language};

#[test]
fn open_files_facet_renders_device_node_classes() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("fd 12 [device:gpu] → /dev/dri/card0"),
            "the GPU device node renders its typed class:\n{text}"
        );
        assert!(
            text.contains("fd 13 [device:acceleration] → /dev/dri/renderD128"),
            "the hardware-acceleration device node renders its typed class:\n{text}"
        );
        assert!(
            text.contains("fd 14 [device:virtualization] → /dev/kvm"),
            "the virtualization device node renders its typed class:\n{text}"
        );
    })
}

#[test]
fn open_files_facet_renders_kernel_event_notifiers() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Kernel event notifiers · 3"),
            "the facet renders the observed notifier count:\n{text}"
        );
        assert!(
            text.contains("fd 15 [eventfd] · count 7"),
            "the eventfd counter is rendered from typed fdinfo facts:\n{text}"
        );
        assert!(
            text.contains("fd 16 [signalfd] · signal mask 0x1"),
            "the signalfd mask is rendered from typed fdinfo facts:\n{text}"
        );
        assert!(
            text.contains("fd 17 [timerfd] · timer clock 1"),
            "the timerfd clock is rendered from typed fdinfo facts:\n{text}"
        );
    })
}

#[test]
fn isolation_facet_renders_privilege_anomalies() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains(
                "Privilege anomalies: CAP_NET_ADMIN (permitted) · CAP_SYS_ADMIN (effective)"
            ),
            "the isolation facet flags critical capability escalations:\n{text}"
        );
    })
}

#[test]
fn isolation_facet_renders_compiler_hardening() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Hardening: PIE Yes · NX stack Yes · RELRO full · stack canary Yes"),
            "the isolation facet renders ELF compiler hardening mitigations:\n{text}"
        );
    })
}

#[test]
fn isolation_facet_renders_mount_root_boundary() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains(
                "Mount root: root path / · root mount overlay / (overlay) · host root mount btrfs /@ (/dev/nvme0n1p6) · diverges from host"
            ),
            "the mount root boundary renders from typed procfs facts:\n{text}"
        );
    })
}

#[test]
fn isolation_facet_renders_tracing_capability_gate() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |snapshot| {
            snapshot.isolation.tracing_gate = Some(TracingCapabilityGate {
                bpf: TracingLane::Restricted,
                perf_event_open: TracingLane::Restricted,
                ptrace: TracingLane::Restricted,
            });
        });
        let text = demo_properties_text(&session);
        assert!(
            text.contains(
                "Tracing gate: bpf Restricted · perf events Restricted · ptrace Restricted"
            ),
            "the isolation facet renders the per-lane tracing capability gate:\n{text}"
        );
    })
}

#[test]
fn open_files_facet_renders_uds_peer_association() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |snapshot| {
            snapshot.open_files.uds_peer_links =
                vec![taskforest_core::core::process_telemetry::UdsPeerLink {
                    local_fd: 32,
                    local_inode: 48_061,
                    local_endpoint: None,
                    peer_inode: Some(62_049),
                    peer_endpoint: Some("/run/user/1000/bus".into()),
                    peer_pid: Some(2_008),
                    peer_comm: Some("dbus-broker".into()),
                }];
        });
        let text = demo_properties_text(&session);
        assert!(
            text.contains("UDS peers · 1"),
            "the open-files facet reports the resolved Unix-socket peer association:\n{text}"
        );
        assert!(
            text.contains(
                "fd 32 socket:[48061] → /run/user/1000/bus · pid 2008 (dbus-broker) · inode 48061"
            ),
            "the UDS row pairs the local socket fd with its peer endpoint and partner process:\n{text}"
        );
    })
}

#[test]
fn open_files_facet_renders_pipe_peer_pid_lookup() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |snapshot| {
            snapshot.open_files.entries.push(
                taskforest_core::core::process_telemetry::OpenFileEntry {
                    fd: 19,
                    kind: taskforest_core::core::process_telemetry::OpenFileKind::Pipe,
                    target: Some("pipe:[525252]".into()),
                    deleted: false,
                    seals: None,
                },
            );
            snapshot.open_files.pipe_peer_links =
                vec![taskforest_core::core::process_telemetry::PipePeerLink {
                    inode: 525_252,
                    local_fd: 19,
                    local_role: taskforest_core::core::process_telemetry::PipeEndpointRole::Write,
                    peer_pid: 4301,
                    peer_fd: 5,
                    peer_role: taskforest_core::core::process_telemetry::PipeEndpointRole::Read,
                }];
        });
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Pipe peers · 1"),
            "the open-files facet reports the resolved cross-process pipe link:\n{text}"
        );
        assert!(
            text.contains("fd 19 [write] → pid 4301 fd 5 [read] · inode 525252"),
            "the pipe row links the local writer fd to the peer reader pid and fd:\n{text}"
        );
    })
}

#[test]
fn open_files_facet_renders_pipe_communication_graph() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |snapshot| {
            snapshot.open_files.pipe_peer_links = vec![
                taskforest_core::core::process_telemetry::PipePeerLink {
                    inode: 525_252,
                    local_fd: 19,
                    local_role: taskforest_core::core::process_telemetry::PipeEndpointRole::Write,
                    peer_pid: 4301,
                    peer_fd: 5,
                    peer_role: taskforest_core::core::process_telemetry::PipeEndpointRole::Read,
                },
                taskforest_core::core::process_telemetry::PipePeerLink {
                    inode: 636_363,
                    local_fd: 20,
                    local_role: taskforest_core::core::process_telemetry::PipeEndpointRole::Read,
                    peer_pid: 4402,
                    peer_fd: 9,
                    peer_role: taskforest_core::core::process_telemetry::PipeEndpointRole::Write,
                },
            ];
        });
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Pipe graph: 2 edges · 3 processes"),
            "the open-files facet summarizes the directed pipe graph:\n{text}"
        );
        assert!(
            text.contains("pid 4201 fd 19 [write] → pid 4301 fd 5 [read] · inode 525252"),
            "the local writer maps directly to its peer reader:\n{text}"
        );
        assert!(
            text.contains("pid 4402 fd 9 [write] → pid 4201 fd 20 [read] · inode 636363"),
            "a peer writer maps directly to the local reader:\n{text}"
        );
    })
}

#[test]
fn open_files_facet_renders_epoll_subscriptions() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Epoll subscriptions · 2"),
            "the facet renders the observed subscription count:\n{text}"
        );
        assert!(
            text.contains(
                "epoll 18 ← 3 watched · interest mask 0x5 · read · write · userdata 4242"
            ),
            "the read/write interest and userdata render from typed fdinfo facts:\n{text}"
        );
        assert!(
            text.contains("epoll 18 ← 7 watched · interest mask 0x4 · write"),
            "a write-only watch omits the read interest it did not request:\n{text}"
        );
    })
}

#[test]
fn threads_facet_renders_pool_worker_summary() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Pool workers: active 2 · standby 1 · unknown 0"),
            "the threads facet renders the active/standby/unknown worker census:\n{text}"
        );
    })
}

#[test]
fn threads_facet_renders_scheduling_nice_and_affinity() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Nice 0 · CPUs 0-7"),
            "the thread row renders its nice priority and CPU affinity list:\n{text}"
        );
        assert!(
            text.contains("Nice -5 · CPUs 0,2,4-5"),
            "a sparse affinity list renders as the kernel range spelling:\n{text}"
        );
        assert!(
            text.contains("4244  pool-idle  S  3.2s  0.0%"),
            "a thread with no affinity still renders its row without a fabricated set:\n{text}"
        );
        assert!(
            !text.contains("Nice 10 · CPUs"),
            "a thread with no affinity does not claim a CPU set:\n{text}"
        );
    })
}

#[test]
fn threads_facet_renders_context_switch_triggers() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains(
                "Context switch triggers: voluntary 1323 · involuntary 56 · lock waits 1 · preempted 1"
            ),
            "the threads facet renders the voluntary/involuntary trigger census:\n{text}"
        );
        assert!(
            !text.contains("I/O sleeps"),
            "an unobserved I/O-sleep class is omitted rather than rendered as zero:\n{text}"
        );
    })
}

#[test]
fn threads_facet_renders_futex_contention() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Futex contention: waiting 1 · uaddr 0x7f5c0a32e400 [waiters 4244]"),
            "the threads facet renders the futex waiters grouped by shared address:\n{text}"
        );
    })
}

#[test]
fn threads_facet_renders_cpu_slices() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("CPU slices: 4242 20.4% · 4243 79.6% · 4244 0.0%"),
            "the threads facet renders normalized per-thread CPU slices:\n{text}"
        );
    })
}

#[test]
fn threads_facet_renders_tls_static_block_sizing() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("TLS: static block 96 B · initialized 64 B · align 16 B"),
            "the threads facet renders the executable's PT_TLS static block sizing:\n{text}"
        );
    })
}

#[test]
fn threads_facet_renders_thread_churn() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Thread churn: spawned 1 · exited 1"),
            "the threads facet renders frame-to-frame thread churn:\n{text}"
        );
    })
}

#[test]
fn network_facet_renders_application_protocol_inference() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Application protocols: HTTPS 1 · DNS 1"),
            "the network facet infers protocols from unambiguous destination ports:\n{text}"
        );
    })
}

#[test]
fn network_facet_renders_orphan_socket_leaks() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains(
                "Socket leak audit: 1 half-closed · 1 orphan listener (UDP 0.0.0.0:5353)"
            ),
            "the network facet flags close-wait leaks and ownerless listeners:\n{text}"
        );
    })
}

#[test]
fn memory_maps_facet_renders_allocator_inference() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Allocator layout: system brk · arena regions 1 · fragmentation 0.0%"),
            "the memory-map facet infers heap topology from VMA layout signatures:\n{text}"
        );
    })
}

#[test]
fn memory_maps_facet_renders_code_injection_indicators() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Code injection indicators: 1 · 0x7f0000000000-0x7f0000200000 rwx"),
            "the memory-map facet flags W+X mappings derived from region permissions:\n{text}"
        );
    })
}

#[test]
fn memory_maps_facet_renders_writeback_pressure() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Writeback pressure"),
            "the facet renders the writeback-pressure section header:\n{text}"
        );
        assert!(
            text.contains(&format!(
                "{} {} · {} {}",
                i18n::t("proc_insights.dirty"),
                "32.0 MiB",
                i18n::t("proc_insights.writeback"),
                i18n::t("proc_insights.writeback_elevated")
            )),
            "the accumulated dirty bytes and elevated verdict render from typed rollup facts:\n{text}"
        );
    })
}

#[test]
fn threads_facet_renders_wakeup_frequency_and_active_timers() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Wakeups: 11.0/s · active timers 2"),
            "the threads facet renders per-process wakeup frequency and active POSIX timers:\n{text}"
        );
    })
}

#[test]
fn threads_facet_renders_energy_impact_score() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Energy impact: 66.7 / 100 · CPU 90.5% · GPU 38% · Wakeups 11.0/s"),
            "the threads facet renders the relative energy-impact score and observed components:\n{text}"
        );
    })
}

#[test]
fn network_facet_renders_socket_connection_audit_feed() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Connection audit: opened 1 · state changes 1 · closed 1 · active 4"),
            "the network facet summarizes socket lifecycle deltas:\n{text}"
        );
        assert!(
            text.contains("- TCP 127.0.0.1:51843 → 10.20.0.9:443 · was ESTABLISHED"),
            "a vanished socket renders a close event with its prior state:\n{text}"
        );
        assert!(
            text.contains("+ LOCAL /run/taskmanager.sock → — · LISTEN"),
            "a newly observed listener renders an open event with its endpoint:\n{text}"
        );
        assert!(
            text.contains("~ TCP 127.0.0.1:51842 → 10.20.0.8:443 · ESTABLISHED → CLOSE_WAIT"),
            "a protocol state transition renders both states:\n{text}"
        );
    })
}

#[test]
fn network_facet_renders_malicious_connection_detection() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |snapshot| {
            snapshot.network.connections.clear();
            snapshot.network.connections.push(
                taskforest_core::core::process_telemetry::ProcessConnection {
                    transport: taskforest_core::core::process_telemetry::ConnectionTransport::Tcp,
                    family: taskforest_core::core::process_telemetry::ConnectionAddressFamily::Ipv4,
                    local: std::net::SocketAddr::from(([127, 0, 0, 1], 51_844)).into(),
                    remote: std::net::SocketAddr::from(([10, 20, 0, 9], 4444)).into(),
                    state: taskforest_core::core::process_telemetry::ConnectionState::Established,
                    provider_key: Some(424_246.into()),
                    rtt_ms: Some(8.2),
                    send_queue_bytes: Some(0),
                    recv_queue_bytes: Some(0),
                },
            );
        });
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Connection threats: 1 · suspicious ports 1 · unspecified endpoints 0"),
            "the network facet summarizes the suspicious outbound port heuristic:\n{text}"
        );
    })
}

#[test]
fn threads_facet_renders_mutex_contention_profiler() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains(
                "Mutex contention: 0x7f5c0a32e400 30.0 s sampled · longest 30.0 s · 1 waiting"
            ),
            "the threads facet ranks sampled futex wait durations by address:\n{text}"
        );
    })
}

#[test]
fn memory_maps_facet_renders_read_only_string_probe() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::{
        MemorySignatureKind, MemorySignatureMatch, MemoryStringMatch, MemoryStringProbe,
    };

    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |snapshot| {
            snapshot.memory_maps.string_probe = Some(MemoryStringProbe {
                state: DeviceState::healthy(42_000),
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
            });
        });
        let text = demo_properties_text(&session);
        assert!(
            text.contains("Memory probe · 2 regions · 6.0 KiB · 2 signatures · 2 strings"),
            "the memory-maps facet summarizes the bounded read-only probe receipt:\n{text}"
        );
        assert!(
            text.contains("0x5550000000 · signature elf"),
            "the ELF signature match renders at its observed address:\n{text}"
        );
        assert!(
            text.contains("0x5550000100 · string \"taskforest\""),
            "printable strings render at their observed addresses:\n{text}"
        );
    });
}

#[test]
fn memory_maps_facet_renders_vma_snapshot_diff() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_demo_insights(&mut session, |_| {});
        let text = demo_properties_text(&session);
        assert!(
            text.contains("VMA snapshot diff: +1 · ~1 · -1"),
            "the memory-maps facet compares the previous and current VMA snapshots:\n{text}"
        );
        assert!(
            text.contains("+ 0x7f0000000000-0x7f0000200000 rwxs /dev/shm/taskforest-demo"),
            "the newly mapped shared segment is highlighted:\n{text}"
        );
        assert!(
            text.contains("~ 0x5550000000-0x5550021000 rwxp → r-xp /opt/app/telemetry-main"),
            "the permission mutation shows both permission sides:\n{text}"
        );
        assert!(
            text.contains("- 0x7f0000a00000-0x7f0000b00000 r--p /usr/lib/liblegacy.so"),
            "the released segment is highlighted:\n{text}"
        );
    })
}
