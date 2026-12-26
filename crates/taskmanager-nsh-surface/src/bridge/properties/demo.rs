//! The existing owner sample, plus a cross-page open-files example for --demo.

use super::Session;
use taskforest_core::core::DeviceState;
use taskforest_core::core::metrics::ScalarObservation;
use taskforest_core::core::process::{
    FrozenProcessIdentity, ProcessIoPriority, ProcessMetadataObservation,
};
use taskforest_core::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionState, ConnectionTransport, MemoryRegion,
    MemorySignatureKind, MemorySignatureMatch, MemoryStringMatch, MemoryStringProbe, OpenFileEntry,
    OpenFileKind, PipeEndpointRole, PipePeerLink, ProcessConnection, ProcessMemoryMaps,
    TracingCapabilityGate, TracingLane, UdsPeerLink,
};
use taskmanager_application::ProcessInsightFacetState;
use taskmanager_shell::ShellApp;
use taskmanager_shell::fixture::health::{seed_shell_health, seed_shell_storage_pools};
use taskmanager_shell::fixture::process_insights::{
    process_insights_projection_from_snapshot, process_insights_snapshot,
};
use taskmanager_shell::fixture::{
    ProjectionSeedFact, edit_processes, edit_snapshot, seed_projection_fact,
};

impl Session {
    /// Lower the demo CPU package's NUMA hit ratio so the CPU detail page
    /// surfaces the remote-memory thrashing warning.
    pub fn seed_demo_numa_thrashing(&mut self) {
        if !self.demo {
            return;
        }
        edit_snapshot(&mut self.shell, |snapshot| {
            if let Some(snapshot) = snapshot {
                for package in &mut snapshot.cpu.packages {
                    package.numa_node_ids = vec![0, 1];
                    package.numa_hit_ratio_pct = Some(82.5);
                }
            }
        });
    }

    /// Show one observed Linux I/O scheduling class in the demo properties.
    pub fn seed_demo_io_priority(&mut self) {
        if !self.demo {
            return;
        }
        edit_processes(&mut self.shell, |rows| {
            if let Some(item) = rows.iter_mut().flatten().find(|item| item.pid == 4201) {
                let mut scalars = *item.scalar_observations();
                scalars.io_priority =
                    ScalarObservation::available(ProcessIoPriority::BEST_EFFORT.packed(), 1);
                item.apply_scalar_observations(scalars);
            }
        });
    }

    /// Exercise the real command comparison in an isolated demo window.
    pub fn seed_demo_command_mismatch(&mut self) {
        if !self.demo {
            return;
        }
        let pid = 4201;
        edit_processes(&mut self.shell, |rows| {
            if let Some(item) = rows.iter_mut().flatten().find(|item| item.pid == pid) {
                item.cmdline = "systemd --user".into();
                let mut metadata = item.metadata_observations().clone();
                metadata.executable_path =
                    ProcessMetadataObservation::available("/demo/worker".into(), 1);
                item.apply_metadata_observations(metadata);
            }
        });
    }

    /// Install the deterministic storage-health fixture with a synthetic
    /// prior sample so the demo health view renders a real countdown row.
    pub fn seed_demo_storage_depletion(&mut self) {
        if !self.demo {
            return;
        }
        seed_shell_health(&mut self.shell);
    }

    /// Install the deterministic storage-pool topology fixture on the health
    /// page for the RAID/LVM/ZFS/Btrfs pool capture.
    pub fn seed_demo_storage_pools(&mut self) {
        if !self.demo {
            return;
        }
        seed_shell_storage_pools(&mut self.shell);
    }

    /// Add two cross-process anonymous pipe links to the open-files facet
    /// without changing the shared 205-row open-files fixture total.
    pub fn seed_demo_pipe_peers(&mut self) {
        if !self.demo || self.platform.is_some() {
            return;
        }
        let Some(mut projection) = self.shell.projection().process_insights.clone() else {
            return;
        };
        let ProcessInsightFacetState::Current(files) = &mut projection.open_files else {
            return;
        };
        if files.pipe_peer_links.is_empty() {
            files.entries.push(OpenFileEntry {
                fd: 19,
                kind: OpenFileKind::Pipe,
                target: Some("pipe:[525252]".into()),
                deleted: false,
                seals: None,
            });
            files.entries.push(OpenFileEntry {
                fd: 20,
                kind: OpenFileKind::Pipe,
                target: Some("pipe:[636363]".into()),
                deleted: false,
                seals: None,
            });
            files.pipe_peer_links = vec![
                PipePeerLink {
                    inode: 525_252,
                    local_fd: 19,
                    local_role: PipeEndpointRole::Write,
                    peer_pid: 4301,
                    peer_fd: 5,
                    peer_role: PipeEndpointRole::Read,
                },
                PipePeerLink {
                    inode: 636_363,
                    local_fd: 20,
                    local_role: PipeEndpointRole::Read,
                    peer_pid: 4402,
                    peer_fd: 9,
                    peer_role: PipeEndpointRole::Write,
                },
            ];
        }
        seed_projection_fact(
            &mut self.shell,
            ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
        );
    }

    /// Add two Unix-domain socket peer associations to the open-files facet
    /// for the UDS peer-association capture scenario.
    pub fn seed_demo_uds_peers(&mut self) {
        if !self.demo || self.platform.is_some() {
            return;
        }
        let Some(mut projection) = self.shell.projection().process_insights.clone() else {
            return;
        };
        let ProcessInsightFacetState::Current(files) = &mut projection.open_files else {
            return;
        };
        if files.uds_peer_links.is_empty() {
            if !files.entries.iter().any(|entry| entry.fd == 21) {
                files.entries.push(OpenFileEntry {
                    fd: 21,
                    kind: OpenFileKind::Socket,
                    target: Some("socket:[424242]".into()),
                    deleted: false,
                    seals: None,
                });
                files.entries.push(OpenFileEntry {
                    fd: 22,
                    kind: OpenFileKind::Socket,
                    target: Some("socket:[424243]".into()),
                    deleted: false,
                    seals: None,
                });
            }
            files.uds_peer_links = vec![
                UdsPeerLink {
                    local_fd: 21,
                    local_inode: 424_242,
                    local_endpoint: None,
                    peer_inode: Some(525_252),
                    peer_endpoint: Some("/run/taskforest/ipc.sock".into()),
                    peer_pid: Some(4301),
                    peer_comm: Some("taskforest-ipc".into()),
                },
                UdsPeerLink {
                    local_fd: 22,
                    local_inode: 424_243,
                    local_endpoint: Some("/run/taskforest/ui.sock".into()),
                    peer_inode: Some(636_363),
                    peer_endpoint: None,
                    peer_pid: Some(4402),
                    peer_comm: Some("ui-bridge".into()),
                },
            ];
        }
        seed_projection_fact(
            &mut self.shell,
            ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
        );
    }
    /// Add a bounded read-only memory string/signature probe receipt to the
    /// memory-maps facet for the memory-probe capture scenario.
    pub fn seed_demo_memory_probe(&mut self) {
        if !self.demo || self.platform.is_some() {
            return;
        }
        let Some(mut projection) = self.shell.projection().process_insights.clone() else {
            return;
        };
        let ProcessInsightFacetState::Current(maps) = &mut projection.memory_maps else {
            return;
        };
        if maps.string_probe.is_none() {
            let now_ms = maps.state.last_success_ms.unwrap_or(0);
            maps.string_probe = Some(MemoryStringProbe {
                state: DeviceState::healthy(now_ms),
                scanned_regions: 2,
                scanned_bytes: 6_144,
                truncated: false,
                strings: vec![
                    MemoryStringMatch {
                        address: 0x55_5000_0100,
                        value: "taskforest-telemetry".into(),
                    },
                    MemoryStringMatch {
                        address: 0x55_5000_0200,
                        value: "/opt/app/telemetry-main".into(),
                    },
                    MemoryStringMatch {
                        address: 0x7f00_0000_0400,
                        value: "shared-ring-buffer".into(),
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
        }
        seed_projection_fact(
            &mut self.shell,
            ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
        );
    }
}

pub(super) fn seed(shell: &mut ShellApp, target: FrozenProcessIdentity) {
    let mut source = process_insights_snapshot();
    let start = source.open_files.entries.len() as u32 + 1;
    source.open_files.entries.extend((start..=205).map(|index| {
        OpenFileEntry::new(
            index + 32,
            OpenFileKind::File,
            Some(format!("/demo/taskforest/file-{index:04}.log")),
            false,
        )
    }));
    let current_maps = source.memory_maps.clone();
    source.isolation.tracing_gate = Some(TracingCapabilityGate {
        bpf: TracingLane::Restricted,
        perf_event_open: TracingLane::Restricted,
        ptrace: TracingLane::Restricted,
    });
    source.network.connections.push(ProcessConnection {
        transport: ConnectionTransport::Tcp,
        family: ConnectionAddressFamily::Ipv4,
        local: std::net::SocketAddr::from(([127, 0, 0, 1], 51_844)).into(),
        remote: std::net::SocketAddr::from(([10, 20, 0, 9], 4444)).into(),
        state: ConnectionState::Established,
        provider_key: Some(424_246.into()),
        rtt_ms: Some(8.2),
        send_queue_bytes: Some(0),
        recv_queue_bytes: Some(0),
    });
    let Some(now_ms) = current_maps.state.last_success_ms else {
        return;
    };
    let previous_at_ms = now_ms.saturating_sub(30_000);
    let mut previous_regions = current_maps.regions.clone();
    if let Some(mapped) = previous_regions.first_mut() {
        mapped.writable = true;
    }
    previous_regions
        .retain(|region| region.pathname.as_deref() != Some("/dev/shm/taskforest-demo"));
    previous_regions.push(MemoryRegion {
        start: 0x7f00_00a0_0000,
        end: 0x7f00_00b0_0000,
        readable: true,
        writable: false,
        executable: false,
        shared: false,
        file_offset: 0,
        inode: 881,
        pathname: Some("/usr/lib/liblegacy.so".into()),
    });
    let baseline_snapshot = ProcessMemoryMaps {
        state: DeviceState::healthy(previous_at_ms),
        regions: previous_regions,
        truncated_count: current_maps.truncated_count,
        rollup: current_maps.rollup,
        string_probe: current_maps.string_probe.clone(),
    };
    let mut previous_source = source.clone();
    previous_source.memory_maps = baseline_snapshot;
    previous_source.threads.state = DeviceState::healthy(previous_at_ms);
    let mut previous_connections = source.network.connections.clone();
    if let Some(first) = previous_connections.first_mut() {
        first.state = ConnectionState::Established;
    }
    previous_connections.retain(|connection| connection.transport != ConnectionTransport::Local);
    previous_connections.push(ProcessConnection {
        transport: ConnectionTransport::Tcp,
        family: ConnectionAddressFamily::Ipv4,
        local: std::net::SocketAddr::from(([127, 0, 0, 1], 51_843)).into(),
        remote: std::net::SocketAddr::from(([10, 20, 0, 9], 443)).into(),
        state: ConnectionState::Established,
        provider_key: Some(424_244.into()),
        rtt_ms: Some(15.0),
        send_queue_bytes: Some(0),
        recv_queue_bytes: Some(0),
    });
    previous_source.network.state = DeviceState::healthy(previous_at_ms);
    previous_source.network.connections = previous_connections;
    let baseline = process_insights_projection_from_snapshot(target.clone(), previous_source);
    seed_projection_fact(
        shell,
        ProjectionSeedFact::ProcessInsights(Box::new(baseline)),
    );
    let projection = process_insights_projection_from_snapshot(target, source);
    seed_projection_fact(
        shell,
        ProjectionSeedFact::ProcessInsights(Box::new(projection)),
    );
}
