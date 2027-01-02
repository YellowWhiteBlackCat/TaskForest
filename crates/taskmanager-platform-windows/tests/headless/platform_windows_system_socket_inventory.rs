//! Behavior tests for the Windows system-wide socket-inventory mapping.

use super::*;
use taskforest_core::{PortQuery, PortQueryAvailability, SocketInventoryScanBounds};
use taskmanager_windows_api::{
    WindowsProcessConnection, WindowsTcpState, WindowsTransportProtocol,
};

fn connection(
    pid: u32,
    protocol: WindowsTransportProtocol,
    local: &str,
    remote: Option<&str>,
    state: WindowsTcpState,
) -> WindowsProcessConnection {
    WindowsProcessConnection {
        pid,
        protocol,
        local_addr: local.parse().expect("valid local address"),
        remote_addr: remote.map(|address| address.parse().expect("valid remote address")),
        state,
    }
}

fn facts(
    entries: &[(u32, Option<&str>, Option<u64>)],
) -> BTreeMap<u32, (Option<String>, Option<u64>)> {
    entries
        .iter()
        .map(|(pid, name, token)| (*pid, (name.map(str::to_owned), *token)))
        .collect()
}

#[test]
fn windows_socket_inventory_maps_process_rows_host_listeners_and_queries() {
    let connections = vec![
        connection(
            100,
            WindowsTransportProtocol::Tcp,
            "0.0.0.0:8080",
            None,
            WindowsTcpState::Listen,
        ),
        connection(
            100,
            WindowsTransportProtocol::Tcp,
            "127.0.0.1:40000",
            Some("198.51.100.10:443"),
            WindowsTcpState::Established,
        ),
        connection(
            100,
            WindowsTransportProtocol::Udp,
            "0.0.0.0:5353",
            None,
            WindowsTcpState::Unknown,
        ),
        connection(
            200,
            WindowsTransportProtocol::Udp,
            "127.0.0.1:53",
            None,
            WindowsTcpState::Unknown,
        ),
    ];
    let process_facts = facts(&[
        (100, Some("web"), Some(7_000)),
        (200, Some("worker"), Some(8_000)),
        (999, Some("idle-protected"), None),
    ]);
    let snapshot = build_windows_socket_inventory(
        &connections,
        &process_facts,
        SocketInventoryScanBounds::default(),
        1_000,
        false,
    );

    assert_eq!(snapshot.observed_at_ms, Some(1_000));
    assert_eq!(snapshot.processes.len(), 2);
    assert_eq!(snapshot.processes[0].identity.pid, 100);
    assert_eq!(snapshot.processes[0].identity.start_token, 7_000);
    assert_eq!(snapshot.processes[0].process_name.as_deref(), Some("web"));
    assert_eq!(snapshot.processes[0].network.connections.len(), 3);
    assert_eq!(
        snapshot.processes[0].network.connections[1].transport,
        ConnectionTransport::Tcp
    );
    assert_eq!(
        snapshot.processes[0].network.connections[1].state,
        taskforest_core::ConnectionState::Established
    );
    assert_eq!(
        snapshot.processes[0].network.connections[2].state,
        taskforest_core::ConnectionState::Unconnected
    );

    let host = snapshot.host_listeners.as_ref().expect("host inventory");
    assert_eq!(host.state.status, DeviceStatus::Healthy);
    assert_eq!(host.listeners.len(), 1);
    assert_eq!(host.listeners[0].pid, Some(100));
    assert_eq!(host.listeners[0].process_name.as_deref(), Some("web"));

    let all = snapshot.query(&PortQuery::new());
    assert_eq!(all.availability, PortQueryAvailability::Complete);
    let listening = snapshot.lookup_by_port(8_080, 16);
    assert_eq!(listening.rows.len(), 1);
    assert_eq!(listening.rows[0].owner.pid(), Some(100));
    assert!(listening.rows[0].owner.is_exact());
    let established = snapshot.lookup_by_port(443, 16);
    assert_eq!(established.rows.len(), 1);
    assert!(established.rows[0].owner.is_exact());
    let by_address = snapshot.query(&PortQuery {
        address: Some(taskforest_core::PortAddressQuery::Ip(
            "127.0.0.1".parse().expect("ip"),
        )),
        ..PortQuery::default()
    });
    assert_eq!(by_address.rows.len(), 2);
}

#[test]
fn windows_socket_inventory_bounds_and_timeout_never_claim_complete() {
    let connections = vec![
        connection(
            100,
            WindowsTransportProtocol::Tcp,
            "0.0.0.0:8080",
            None,
            WindowsTcpState::Listen,
        ),
        connection(
            100,
            WindowsTransportProtocol::Tcp,
            "127.0.0.1:40000",
            Some("198.51.100.10:443"),
            WindowsTcpState::Established,
        ),
        connection(
            200,
            WindowsTransportProtocol::Tcp,
            "0.0.0.0:9090",
            None,
            WindowsTcpState::Listen,
        ),
    ];
    let process_facts = facts(&[
        (100, Some("web"), Some(7_000)),
        (200, Some("worker"), Some(8_000)),
    ]);

    let bounded = build_windows_socket_inventory(
        &connections,
        &process_facts,
        SocketInventoryScanBounds {
            max_processes: 1,
            max_sockets: 10,
            timeout_ms: 2_000,
        },
        2_000,
        false,
    );
    assert_eq!(bounded.processes.len(), 1);
    let host = bounded.host_listeners.as_ref().expect("host inventory");
    assert_ne!(host.state.status, DeviceStatus::Healthy);
    let result = bounded.lookup_by_port(9_090, 16);
    assert_eq!(result.availability, PortQueryAvailability::Partial);
    assert!(!result.is_confirmed_no_match());

    let socket_bounded = build_windows_socket_inventory(
        &connections,
        &process_facts,
        SocketInventoryScanBounds {
            max_processes: 2,
            max_sockets: 1,
            timeout_ms: 2_000,
        },
        2_500,
        false,
    );
    assert_eq!(socket_bounded.processes.len(), 2);
    assert_ne!(
        socket_bounded.processes[0].network.state.status,
        DeviceStatus::Healthy
    );
    let host = socket_bounded
        .host_listeners
        .as_ref()
        .expect("host inventory");
    assert_ne!(host.state.status, DeviceStatus::Healthy);
    assert!(host.listeners.is_empty());
    assert_ne!(
        socket_bounded.query(&PortQuery::new()).availability,
        PortQueryAvailability::Complete
    );

    let timed_out = build_windows_socket_inventory(
        &connections,
        &process_facts,
        SocketInventoryScanBounds::default(),
        3_000,
        true,
    );
    let host = timed_out.host_listeners.as_ref().expect("host inventory");
    assert_ne!(host.state.status, DeviceStatus::Healthy);
    assert_eq!(
        timed_out.lookup_by_port(8_080, 16).availability,
        PortQueryAvailability::Partial
    );
}

#[cfg(not(windows))]
#[test]
fn windows_socket_inventory_provider_is_typed_unsupported_off_windows() {
    let mut provider = WinSocketInventoryProvider;
    let error = provider
        .scan(&SocketInventoryScanBounds::default(), 1_000)
        .expect_err("the native IP Helper table is Windows-only");
    assert_eq!(error, ProviderFailure::Unsupported);
}

#[test]
fn windows_socket_inventory_keeps_missing_metadata_pid_only() {
    let connections = vec![connection(
        300,
        WindowsTransportProtocol::Tcp,
        "127.0.0.1:41000",
        Some("198.51.100.20:8443"),
        WindowsTcpState::Established,
    )];
    let snapshot = build_windows_socket_inventory(
        &connections,
        &BTreeMap::new(),
        SocketInventoryScanBounds::default(),
        4_000,
        false,
    );
    assert_eq!(snapshot.processes.len(), 1);
    assert_eq!(snapshot.processes[0].identity.start_token, 0);
    assert!(snapshot.processes[0].process_name.is_none());
    let result = snapshot.lookup_by_port(8443, 16);
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0].owner.pid(), Some(300));
    assert!(!result.rows[0].owner.is_exact());
    assert_eq!(result.availability, PortQueryAvailability::Partial);
    assert_eq!(result.failures.len(), 1);
}
