//! Windows system-wide socket-inventory provider (DIAG-0904).
//!
//! Reuses the bounded IP Helper TCP/UDP owner table and maps rows into the
//! shared port-browser snapshot. Process identity comes from the same native
//! creation-time token used by process control; missing metadata stays
//! PidOnly, never an invented exact identity. The scan is read-only and never
//! closes a socket, signals a process, or spawns a shell.

#[cfg(any(windows, test))]
use std::collections::BTreeMap;
use taskforest_contract::ProviderFailure;
#[cfg(any(windows, test))]
use taskforest_core::core::metrics::ListeningSocket;
#[cfg(any(windows, test))]
use taskforest_core::{
    ConnectionAddressFamily, ConnectionTransport, DeviceState, DeviceStatus, FailureKind,
    HostListenerInventory, ProcessIdentity, ProcessNetworkSnapshot, ProcessSocketInventory,
};
use taskforest_core::{PortBrowserSnapshot, SocketInventoryScanBounds};
use taskmanager_platform_provider::SocketInventoryProvider;
#[cfg(any(windows, test))]
use taskmanager_windows_api::{
    WindowsProcessConnection, WindowsTcpState, WindowsTransportProtocol,
};
#[cfg(windows)]
use taskmanager_windows_api::{process_creation_time_100ns, query_process_network_connections};

#[cfg(any(windows, test))]
use super::super::process::target_observation::map_windows_process_connection;

/// Windows system-wide socket-inventory provider.
pub struct WinSocketInventoryProvider;

#[cfg(windows)]
impl SocketInventoryProvider for WinSocketInventoryProvider {
    fn scan(
        &mut self,
        bounds: &SocketInventoryScanBounds,
        observed_at_ms: u64,
    ) -> Result<PortBrowserSnapshot, ProviderFailure> {
        use std::time::{Duration, Instant};

        let bounds = bounds.hardened();
        let started = Instant::now();
        let connections = query_process_network_connections().map_err(map_windows_api_failure)?;
        let mut timed_out = started.elapsed() >= Duration::from_millis(bounds.timeout_ms);
        let Some(mut system) = sysinfo::System::new().ok() else {
            return Err(ProviderFailure::TemporarilyUnavailable);
        };
        system.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        timed_out |= started.elapsed() >= Duration::from_millis(bounds.timeout_ms);
        let process_facts: BTreeMap<u32, (Option<String>, Option<u64>)> = system
            .processes()
            .iter()
            .map(|(pid, process)| {
                let pid = pid.as_u32();
                (
                    pid,
                    (
                        Some(process.name().to_string_lossy().into_owned()),
                        process_creation_time_100ns(pid).ok(),
                    ),
                )
            })
            .collect();
        Ok(build_windows_socket_inventory(
            &connections,
            &process_facts,
            bounds,
            observed_at_ms,
            timed_out,
        ))
    }
}

#[cfg(not(windows))]
impl SocketInventoryProvider for WinSocketInventoryProvider {
    fn scan(
        &mut self,
        bounds: &SocketInventoryScanBounds,
        observed_at_ms: u64,
    ) -> Result<PortBrowserSnapshot, ProviderFailure> {
        let _ = (bounds, observed_at_ms);
        Err(ProviderFailure::Unsupported)
    }
}

#[cfg(windows)]
use super::super::process::target_observation::map_windows_api_failure;

/// Fold one bounded Windows connection table plus process metadata into the
/// shared snapshot. Pure and host-independent so Linux CI proves the mapping
/// without calling Windows APIs.
#[cfg(any(windows, test))]
pub(crate) fn build_windows_socket_inventory(
    connections: &[WindowsProcessConnection],
    process_facts: &BTreeMap<u32, (Option<String>, Option<u64>)>,
    bounds: SocketInventoryScanBounds,
    observed_at_ms: u64,
    timed_out: bool,
) -> PortBrowserSnapshot {
    let bounds = bounds.hardened();
    let mut by_pid: BTreeMap<u32, Vec<&WindowsProcessConnection>> = BTreeMap::new();
    for connection in connections {
        by_pid.entry(connection.pid).or_default().push(connection);
    }
    for rows in by_pid.values_mut() {
        rows.sort_by_key(|connection| connection_sort_key(connection));
    }

    // The IP Helper table is host-wide, so only socket-owning PIDs become
    // process sources; idle processes without sockets cannot turn a complete
    // host scan into a noisy partial failure.
    let all_pids: Vec<u32> = by_pid.keys().copied().collect();
    let keep = all_pids.len().min(bounds.max_processes);
    let mut truncated = all_pids.len() > keep || timed_out;
    let mut processes = Vec::with_capacity(keep);
    let mut retained_sockets = 0_usize;

    for pid in all_pids.into_iter().take(keep) {
        let (process_name, start_token) = process_facts
            .get(&pid)
            .map(|(name, token)| (name.clone(), token.unwrap_or(0)))
            .unwrap_or((None, 0));
        let raw = by_pid.get(&pid).map_or(&[][..], Vec::as_slice);
        let remaining = bounds.max_sockets.saturating_sub(retained_sockets);
        let mut process_truncated = false;
        let kept = if raw.len() > remaining {
            process_truncated = true;
            truncated = true;
            &raw[..remaining]
        } else {
            raw
        };
        let mapped: Vec<_> = kept
            .iter()
            .map(|connection| map_windows_process_connection(connection))
            .collect();
        retained_sockets = retained_sockets.saturating_add(mapped.len());
        let state = if process_truncated {
            DeviceState::default().transition(DeviceStatus::Stale, observed_at_ms)
        } else {
            DeviceState::healthy(observed_at_ms)
        };
        processes.push(ProcessSocketInventory {
            identity: ProcessIdentity { pid, start_token },
            process_name,
            service: None,
            container: None,
            network: ProcessNetworkSnapshot {
                state,
                connections: mapped,
                rx_bytes_per_sec: None,
                tx_bytes_per_sec: None,
                traffic_state: DeviceState::default()
                    .transition(DeviceStatus::Unsupported, observed_at_ms),
                traffic_failure: Some(FailureKind::Unsupported),
                traffic_provider: None,
                connection_counters: None,
            },
        });
    }

    let mut host_status = if truncated {
        DeviceStatus::Stale
    } else {
        DeviceStatus::Healthy
    };
    let mut listeners: Vec<ListeningSocket> = connections
        .iter()
        .filter(|connection| {
            connection.protocol == WindowsTransportProtocol::Tcp
                && connection.state == WindowsTcpState::Listen
        })
        .map(|connection| ListeningSocket {
            transport: ConnectionTransport::Tcp,
            family: match connection.local_addr {
                std::net::SocketAddr::V4(_) => ConnectionAddressFamily::Ipv4,
                std::net::SocketAddr::V6(_) => ConnectionAddressFamily::Ipv6,
            },
            local: connection.local_addr.into(),
            pid: (connection.pid > 0).then_some(connection.pid),
            process_name: process_facts
                .get(&connection.pid)
                .and_then(|(name, _)| name.clone()),
        })
        .collect();
    listeners.sort_by_key(listener_sort_key);
    let remaining = bounds.max_sockets.saturating_sub(retained_sockets);
    if listeners.len() > remaining {
        listeners.truncate(remaining);
        host_status = DeviceStatus::Stale;
    }

    PortBrowserSnapshot {
        observed_at_ms: Some(observed_at_ms),
        processes,
        host_listeners: Some(HostListenerInventory {
            state: DeviceState::default().transition(host_status, observed_at_ms),
            listeners,
        }),
    }
}

#[cfg(any(windows, test))]
fn connection_sort_key(connection: &WindowsProcessConnection) -> (u8, u8, String, String, u8) {
    let transport = match connection.protocol {
        WindowsTransportProtocol::Tcp => 0,
        WindowsTransportProtocol::Udp => 1,
    };
    let family = match connection.local_addr {
        std::net::SocketAddr::V4(_) => 0,
        std::net::SocketAddr::V6(_) => 1,
    };
    let state = match connection.state {
        WindowsTcpState::Closed => 0,
        WindowsTcpState::Listen => 1,
        WindowsTcpState::SynSent => 2,
        WindowsTcpState::SynReceived => 3,
        WindowsTcpState::Established => 4,
        WindowsTcpState::FinWait1 => 5,
        WindowsTcpState::FinWait2 => 6,
        WindowsTcpState::CloseWait => 7,
        WindowsTcpState::Closing => 8,
        WindowsTcpState::LastAck => 9,
        WindowsTcpState::TimeWait => 10,
        WindowsTcpState::DeleteTcb => 11,
        WindowsTcpState::Unknown => 12,
    };
    (
        transport,
        family,
        connection.local_addr.to_string(),
        connection
            .remote_addr
            .map_or_else(String::new, |address| address.to_string()),
        state,
    )
}

#[cfg(any(windows, test))]
fn listener_sort_key(socket: &ListeningSocket) -> (u8, u16, Option<u32>) {
    let transport = match socket.transport {
        ConnectionTransport::Tcp => 0,
        ConnectionTransport::Udp => 1,
        _ => 2,
    };
    let port = socket
        .local
        .as_socket_addr()
        .map_or(0, |address| address.port());
    (transport, port, socket.pid)
}

#[cfg(test)]
#[path = "../../../tests/headless/platform_windows_system_socket_inventory.rs"]
mod tests;
