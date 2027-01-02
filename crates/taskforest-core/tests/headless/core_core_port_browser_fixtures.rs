//! Shared deterministic fixtures for the port/connection browser tests.

use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use crate::core::device_state::{DeviceState, DeviceStatus};
use crate::core::metrics::ListeningSocket;
use crate::core::process::container::{ContainerMetadata, ContainerRuntime};
use crate::core::process::identity::ProcessLiveKey;
use crate::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionState, ConnectionTransport,
    ProcessConnection, ProcessIdentity, ProcessNetworkSnapshot,
};
use crate::core::target::ServiceId;

use super::{
    DisconnectAudit, HostListenerInventory, PortBrowserSnapshot, ProcessSocketInventory,
    SocketServiceAttribution, TcpConnectionTuple, TcpDisconnectRequest, TcpDisconnectTarget,
};

pub(super) fn identity(pid: u32, start_token: u64) -> ProcessIdentity {
    ProcessIdentity { pid, start_token }
}

pub(super) fn live_key(pid: u32, start_token: u64) -> ProcessLiveKey {
    ProcessLiveKey::new(pid, start_token).expect("test identity is valid")
}

pub(super) fn healthy_network(
    now_ms: u64,
    connections: Vec<ProcessConnection>,
) -> ProcessNetworkSnapshot {
    ProcessNetworkSnapshot {
        state: DeviceState::healthy(now_ms),
        connections,
        ..ProcessNetworkSnapshot::default()
    }
}

pub(super) fn failed_network(
    status: DeviceStatus,
    last_success_ms: Option<u64>,
) -> ProcessNetworkSnapshot {
    ProcessNetworkSnapshot {
        state: DeviceState {
            status,
            last_success_ms,
        },
        ..ProcessNetworkSnapshot::default()
    }
}

pub(super) fn connection(
    transport: ConnectionTransport,
    family: ConnectionAddressFamily,
    local: ConnectionEndpoint,
    remote: ConnectionEndpoint,
    state: ConnectionState,
) -> ProcessConnection {
    ProcessConnection {
        transport,
        family,
        local,
        remote,
        state,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    }
}

pub(super) fn tcp_v4(
    local: ([u8; 4], u16),
    remote: ([u8; 4], u16),
    state: ConnectionState,
) -> ProcessConnection {
    connection(
        ConnectionTransport::Tcp,
        ConnectionAddressFamily::Ipv4,
        SocketAddr::from((local.0, local.1)).into(),
        SocketAddr::from((remote.0, remote.1)).into(),
        state,
    )
}

pub(super) fn tcp_v6(
    local: (Ipv6Addr, u16),
    remote: (Ipv6Addr, u16),
    state: ConnectionState,
) -> ProcessConnection {
    connection(
        ConnectionTransport::Tcp,
        ConnectionAddressFamily::Ipv6,
        SocketAddr::new(IpAddr::V6(local.0), local.1).into(),
        SocketAddr::new(IpAddr::V6(remote.0), remote.1).into(),
        state,
    )
}

pub(super) fn listener_v4(transport: ConnectionTransport, port: u16) -> ProcessConnection {
    connection(
        transport,
        ConnectionAddressFamily::Ipv4,
        SocketAddr::from(([0, 0, 0, 0], port)).into(),
        ConnectionEndpoint::Unspecified,
        ConnectionState::Listen,
    )
}

pub(super) fn process_inventory(
    pid: u32,
    start_token: u64,
    process_name: Option<&str>,
    connections: Vec<ProcessConnection>,
) -> ProcessSocketInventory {
    ProcessSocketInventory {
        identity: identity(pid, start_token),
        process_name: process_name.map(str::to_owned),
        service: None,
        container: None,
        network: healthy_network(1_000, connections),
    }
}

pub(super) fn sample_snapshot() -> PortBrowserSnapshot {
    let mut web_outbound = tcp_v4(
        ([127, 0, 0, 1], 49_152),
        ([198, 51, 100, 10], 443),
        ConnectionState::Established,
    );
    web_outbound.send_queue_bytes = Some(120);
    web_outbound.recv_queue_bytes = Some(64);

    let web = ProcessSocketInventory {
        identity: identity(100, 1_000),
        process_name: Some("web-server".into()),
        service: Some(SocketServiceAttribution::named(
            ServiceId::from("nginx.service"),
            "nginx",
        )),
        container: Some(
            ContainerMetadata::new(ContainerRuntime::Docker, "abc123").with_name("web-frontend"),
        ),
        network: healthy_network(
            1_000,
            vec![
                listener_v4(ConnectionTransport::Tcp, 8_080),
                web_outbound,
                listener_v4(ConnectionTransport::Udp, 53),
            ],
        ),
    };

    let db = ProcessSocketInventory {
        identity: identity(200, 2_000),
        process_name: Some("db".into()),
        service: Some(SocketServiceAttribution::named(
            ServiceId::from("postgresql.service"),
            "postgresql",
        )),
        container: Some(
            ContainerMetadata::new(ContainerRuntime::Podman, "db-container").with_name("db"),
        ),
        network: healthy_network(
            1_000,
            vec![
                tcp_v4(
                    ([127, 0, 0, 1], 5_432),
                    ([127, 0, 0, 1], 50_000),
                    ConnectionState::Established,
                ),
                tcp_v6(
                    (Ipv6Addr::LOCALHOST, 8_080),
                    (Ipv6Addr::UNSPECIFIED, 0),
                    ConnectionState::Listen,
                ),
                tcp_v6(
                    ("2001:db8::1".parse().expect("ipv6 literal"), 40_000),
                    ("2001:db8::2".parse().expect("ipv6 literal"), 443),
                    ConnectionState::Established,
                ),
                connection(
                    ConnectionTransport::Local,
                    ConnectionAddressFamily::Local,
                    ConnectionEndpoint::local("/run/app.sock"),
                    ConnectionEndpoint::Unspecified,
                    ConnectionState::Listen,
                ),
            ],
        ),
    };

    let host_listeners = HostListenerInventory {
        state: DeviceState::healthy(1_000),
        listeners: vec![
            ListeningSocket {
                transport: ConnectionTransport::Tcp,
                family: ConnectionAddressFamily::Ipv4,
                local: SocketAddr::from(([0, 0, 0, 0], 8_080)).into(),
                pid: Some(100),
                process_name: Some("host-web".into()),
            },
            ListeningSocket {
                transport: ConnectionTransport::Udp,
                family: ConnectionAddressFamily::Ipv4,
                local: SocketAddr::from(([0, 0, 0, 0], 5_353)).into(),
                pid: Some(300),
                process_name: Some("mdns".into()),
            },
            ListeningSocket {
                transport: ConnectionTransport::Tcp,
                family: ConnectionAddressFamily::Ipv4,
                local: SocketAddr::from(([127, 0, 0, 1], 9_090)).into(),
                pid: None,
                process_name: None,
            },
        ],
    };

    PortBrowserSnapshot {
        observed_at_ms: Some(1_000),
        processes: vec![web, db],
        host_listeners: Some(host_listeners),
    }
}

pub(super) fn disconnect_fixture() -> (PortBrowserSnapshot, ProcessLiveKey, TcpConnectionTuple) {
    let key = live_key(100, 1_000);
    let local: SocketAddr = "10.0.0.2:45678".parse().expect("valid local socket");
    let remote: SocketAddr = "198.51.100.10:443".parse().expect("valid remote socket");
    let row = ProcessConnection {
        transport: ConnectionTransport::Tcp,
        family: ConnectionAddressFamily::Ipv4,
        local: local.into(),
        remote: remote.into(),
        state: ConnectionState::Established,
        provider_key: Some("provider-1".into()),
        rtt_ms: Some(12.5),
        send_queue_bytes: Some(120),
        recv_queue_bytes: Some(64),
    };
    let snapshot = PortBrowserSnapshot {
        observed_at_ms: Some(5_000),
        processes: vec![ProcessSocketInventory {
            identity: identity(100, 1_000),
            process_name: Some("web".into()),
            service: None,
            container: None,
            network: healthy_network(5_000, vec![row]),
        }],
        host_listeners: None,
    };
    (snapshot, key, TcpConnectionTuple::new(local, remote))
}

pub(super) fn audit() -> DisconnectAudit {
    DisconnectAudit {
        request_id: "req-1".into(),
        requested_by: "operator".into(),
        requested_at_ms: 5_001,
        reason: Some("stuck connection".into()),
    }
}

pub(super) fn request(key: ProcessLiveKey, tuple: TcpConnectionTuple) -> TcpDisconnectRequest {
    TcpDisconnectRequest::confirmed(TcpDisconnectTarget::new(key, tuple), audit())
}

pub(super) fn other_owner_row(tuple: TcpConnectionTuple) -> ProcessConnection {
    ProcessConnection {
        transport: ConnectionTransport::Tcp,
        family: if tuple.local.is_ipv4() {
            ConnectionAddressFamily::Ipv4
        } else {
            ConnectionAddressFamily::Ipv6
        },
        local: tuple.local.into(),
        remote: tuple.remote.into(),
        state: ConnectionState::Established,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    }
}
