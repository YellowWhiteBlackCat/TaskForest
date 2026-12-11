//! Network system-telemetry domain collector.
//!
//! Owns `LinuxNetworkTelemetryCollector`, which holds adapter counters, rate
//! baselines, metadata, and per-device lifecycle for network interfaces only.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::Path;
use std::time::Instant;

use sysinfo::Networks;
use taskforest_core::core::metrics::ListeningSocket;
use taskforest_core::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionState, ConnectionTransport,
    DEFAULT_DEVICE_ABSENCE_RETENTION_MS, DeviceLifecycleRegistry, DeviceRefreshOutcome,
    FailureKind, NetworkMetrics, NetworkTelemetryObservation, ProviderId, SourceOutcome,
    SourceStatus,
};

use super::{
    LinuxSystemDomainCollector, ProviderStateTracker, SourceQuality, device_quality,
    lifecycle_snapshot, sysinfo_failure,
};
use crate::engine::collector::lifecycle::reconcile_discovered_devices;
use crate::engine::collector::network::{
    NetworkCollectionState, NetworkDomainSnapshot, collect_network_domain,
};
use crate::engine::process::telemetry::network::parse_socket_table;

type NetworkDomainCollector =
    fn(&Networks, &mut NetworkCollectionState, Instant, u64) -> NetworkDomainSnapshot;

/// Upper bound on the listening-socket inventory carried by one
/// observation; excess entries are dropped after deterministic sorting.
const MAX_LISTENING_SOCKETS: usize = 256;

/// Network-only collector owning adapter counters, rate baselines, metadata,
/// and lifecycle. It never refreshes CPU, memory, storage, SMART, or GPU state.
pub(crate) struct LinuxNetworkTelemetryCollector {
    /// `None` when sysinfo could not open its OS handles at construction.
    networks: Option<Networks>,
    construction_failure: Option<FailureKind>,
    state: NetworkCollectionState,
    lifecycles: DeviceLifecycleRegistry,
    provider_states: ProviderStateTracker,
    last_value: Option<(Vec<NetworkMetrics>, u64)>,
    last_listening: Vec<ListeningSocket>,
    collect_domain: NetworkDomainCollector,
}

impl LinuxNetworkTelemetryCollector {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::with_domain_collector(collect_network_domain)
    }

    fn with_domain_collector(collect_domain: NetworkDomainCollector) -> Self {
        let (networks, construction_failure) = match Networks::new() {
            Ok(networks) => (Some(networks), None),
            Err(error) => (None, Some(sysinfo_failure(&error))),
        };
        Self {
            networks,
            construction_failure,
            state: NetworkCollectionState::default(),
            lifecycles: DeviceLifecycleRegistry::new(DEFAULT_DEVICE_ABSENCE_RETENTION_MS),
            provider_states: ProviderStateTracker::default(),
            last_value: None,
            last_listening: Vec::new(),
            collect_domain,
        }
    }

    pub(crate) fn observe(&mut self, now: Instant, now_ms: u64) -> NetworkTelemetryObservation {
        <Self as LinuxSystemDomainCollector>::observe(self, now, now_ms)
    }
}

impl Default for LinuxNetworkTelemetryCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxSystemDomainCollector for LinuxNetworkTelemetryCollector {
    type Observation = NetworkTelemetryObservation;

    fn observe(&mut self, now: Instant, now_ms: u64) -> Self::Observation {
        let Some(networks) = self.networks.as_mut() else {
            let failure = self
                .construction_failure
                .unwrap_or(FailureKind::ProviderFault);
            return NetworkTelemetryObservation::unavailable(
                failure,
                vec![SourceStatus {
                    provider: ProviderId::borrowed(
                        crate::engine::collector::network::SYSINFO_COUNTER_PROVIDER,
                    ),
                    outcome: SourceOutcome::Unavailable(failure),
                    item_count: 0,
                }],
                Vec::new(),
                lifecycle_snapshot(&self.lifecycles),
            );
        };
        networks.refresh(true);
        let snapshot = (self.collect_domain)(networks, &mut self.state, now, now_ms);
        let discovery = snapshot.discovery().clone();
        let discovered_devices = snapshot.discovered_devices().to_vec();
        let refresh = DeviceRefreshOutcome::from_discovery_outcome(discovery.outcome);
        let mut metrics = snapshot.value;
        let lifecycle_delta = reconcile_discovered_devices(
            &mut self.lifecycles,
            &mut metrics,
            &discovered_devices,
            refresh,
            now_ms,
        );
        self.state.reset_absent(&lifecycle_delta.newly_absent);
        self.state.confirm_reappeared(&lifecycle_delta.reappeared);
        self.state.expire(&lifecycle_delta.expired);

        let mut sources = Vec::with_capacity(snapshot.enrichments.len().saturating_add(1));
        sources.push(discovery.clone());
        sources.extend(snapshot.enrichments);
        let provider_states = self.provider_states.observe(&sources, now_ms);
        let lifecycles = lifecycle_snapshot(&self.lifecycles);
        let quality = device_quality(discovery.outcome, !discovered_devices.is_empty(), &sources);
        let listening = collect_listening_sockets(Path::new("/proc"));
        match quality {
            SourceQuality::Current => {
                self.last_value = Some((metrics.clone(), now_ms));
                self.last_listening.clone_from(&listening);
                NetworkTelemetryObservation::current(
                    metrics,
                    now_ms,
                    sources,
                    provider_states,
                    lifecycles,
                )
                .with_listening_sockets(listening)
            }
            SourceQuality::Partial(failure) => {
                self.last_value = Some((metrics.clone(), now_ms));
                self.last_listening.clone_from(&listening);
                NetworkTelemetryObservation::partial(
                    metrics,
                    now_ms,
                    failure,
                    sources,
                    provider_states,
                    lifecycles,
                )
                .with_listening_sockets(listening)
            }
            SourceQuality::Unavailable(failure) => self.last_value.as_ref().map_or_else(
                || {
                    NetworkTelemetryObservation::unavailable(
                        failure,
                        sources.clone(),
                        provider_states.clone(),
                        lifecycles.clone(),
                    )
                    .with_listening_sockets(self.last_listening.clone())
                },
                |(last_value, last_success_ms)| {
                    NetworkTelemetryObservation::stale(
                        if metrics.is_empty() {
                            last_value.clone()
                        } else {
                            // Retained inventory rows carry the newest
                            // per-field stale/unavailable evidence. The outer
                            // domain is still stale, but diagnostics/export
                            // must not lose the exact field failure by
                            // replaying an older all-current payload.
                            metrics.clone()
                        },
                        *last_success_ms,
                        failure,
                        sources.clone(),
                        provider_states.clone(),
                        lifecycles.clone(),
                    )
                    .with_listening_sockets(self.last_listening.clone())
                },
            ),
        }
    }
}

/// Build the listening-socket inventory from one procfs root: TCP
/// listeners plus bound (unconnected, wildcard-remote) UDP sockets.
/// Owners are attributed by scanning `<pid>/fd` socket symlinks
/// against socket-table inodes; an inode with no visible owner (or a
/// pid whose fd directory is unreadable) keeps `pid: None` rather
/// than a guessed owner.
fn collect_listening_sockets(proc_root: &Path) -> Vec<ListeningSocket> {
    let mut listeners = Vec::new();
    for (file, transport, family) in [
        (
            "tcp",
            ConnectionTransport::Tcp,
            ConnectionAddressFamily::Ipv4,
        ),
        (
            "tcp6",
            ConnectionTransport::Tcp,
            ConnectionAddressFamily::Ipv6,
        ),
        (
            "udp",
            ConnectionTransport::Udp,
            ConnectionAddressFamily::Ipv4,
        ),
        (
            "udp6",
            ConnectionTransport::Udp,
            ConnectionAddressFamily::Ipv6,
        ),
    ] {
        let Ok(text) = std::fs::read_to_string(proc_root.join("net").join(file)) else {
            continue;
        };
        for connection in parse_socket_table(&text, transport, family) {
            let is_listener = match connection.transport {
                ConnectionTransport::Tcp => connection.state == ConnectionState::Listen,
                ConnectionTransport::Udp => {
                    connection.state == ConnectionState::Unconnected
                        && is_wildcard_endpoint(&connection.remote)
                }
                _ => false,
            };
            if is_listener {
                listeners.push(connection);
            }
        }
    }
    if listeners.is_empty() {
        return Vec::new();
    }
    let inodes: HashSet<u64> = listeners
        .iter()
        .filter_map(|connection| {
            connection
                .provider_key
                .as_ref()
                .and_then(|key| key.as_numeric())
        })
        .collect();
    let owners = socket_owners(proc_root, &inodes);
    let mut sockets: Vec<ListeningSocket> = listeners
        .into_iter()
        .map(|connection| {
            let owner = connection
                .provider_key
                .as_ref()
                .and_then(|key| key.as_numeric())
                .and_then(|inode| owners.get(&inode));
            ListeningSocket {
                transport: connection.transport,
                family: connection.family,
                local: connection.local,
                pid: owner.map(|(pid, _)| *pid),
                process_name: owner.map(|(_, name)| name.clone()),
            }
        })
        .collect();
    sockets.sort_by_key(|socket| {
        (
            listening_transport_order(&socket.transport),
            socket.local.as_socket_addr().map_or(0, |addr| addr.port()),
            socket.pid,
        )
    });
    sockets.truncate(MAX_LISTENING_SOCKETS);
    sockets
}

fn is_wildcard_endpoint(endpoint: &ConnectionEndpoint) -> bool {
    endpoint
        .as_socket_addr()
        .is_some_and(|addr| addr == SocketAddr::new(addr.ip(), 0) && addr.ip().is_unspecified())
}

fn listening_transport_order(transport: &ConnectionTransport) -> u8 {
    match transport {
        ConnectionTransport::Tcp => 0,
        ConnectionTransport::Udp => 1,
        _ => 2,
    }
}

/// Map socket inode → (pid, comm) for every process whose fd table is
/// readable under `proc_root`. Unreadable pid directories are skipped:
/// their sockets surface as unattributed instead of failing the scan.
fn socket_owners(proc_root: &Path, inodes: &HashSet<u64>) -> HashMap<u64, (u32, String)> {
    let mut owners = HashMap::new();
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return owners;
    };
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(fds) = std::fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        let mut owned: Vec<u64> = Vec::new();
        for fd in fds.flatten() {
            let Ok(target) = std::fs::read_link(fd.path()) else {
                continue;
            };
            let target = target.to_string_lossy();
            let Some(inode) = target
                .strip_prefix("socket:[")
                .and_then(|rest| rest.strip_suffix(']'))
                .and_then(|rest| rest.parse::<u64>().ok())
            else {
                continue;
            };
            if inodes.contains(&inode) {
                owned.push(inode);
            }
        }
        if owned.is_empty() {
            continue;
        }
        let comm = std::fs::read_to_string(entry.path().join("comm"))
            .map(|text| text.trim().to_owned())
            .ok()
            .filter(|name| !name.is_empty());
        let Some(comm) = comm else {
            continue;
        };
        for inode in owned {
            owners.entry(inode).or_insert_with(|| (pid, comm.clone()));
        }
    }
    owners
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_collector_domains_network_tests.rs"]
mod tests;
