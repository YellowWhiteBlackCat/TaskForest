use super::*;
use crate::core::process_telemetry::{ConnectionState, ProcessConnection};
use std::net::SocketAddr;

fn connection(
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

#[test]
fn audit_flagss_suspicious_outbound_ports_and_unspecified_remote_endpoints() {
    let connections = vec![
        connection(
            ConnectionTransport::Tcp,
            ConnectionAddressFamily::Ipv4,
            SocketAddr::from(([127, 0, 0, 1], 51_842)).into(),
            SocketAddr::from(([10, 20, 0, 8], 443)).into(),
            ConnectionState::Established,
        ),
        connection(
            ConnectionTransport::Tcp,
            ConnectionAddressFamily::Ipv4,
            SocketAddr::from(([127, 0, 0, 1], 51_843)).into(),
            SocketAddr::from(([10, 20, 0, 8], 4444)).into(),
            ConnectionState::Established,
        ),
        connection(
            ConnectionTransport::Udp,
            ConnectionAddressFamily::Ipv4,
            SocketAddr::from(([127, 0, 0, 1], 53_535)).into(),
            ConnectionEndpoint::Unspecified,
            ConnectionState::Unconnected,
        ),
    ];
    let findings = malicious_connection_audit(&connections);
    assert_eq!(findings.len(), 2);
    let suspicious = &findings[0];
    assert_eq!(suspicious.kind, MaliciousConnectionKind::SuspiciousPort);
    assert_eq!(
        suspicious
            .remote
            .as_socket_addr()
            .map(|address| address.port()),
        Some(4444)
    );
    let unspecified = &findings[1];
    assert_eq!(
        unspecified.kind,
        MaliciousConnectionKind::UnspecifiedEndpoint
    );
    assert_eq!(unspecified.remote, ConnectionEndpoint::Unspecified);
}

#[test]
fn audit_leaves_normal_endpoints_unflagged_and_bounds_findings() {
    let mut connections = vec![connection(
        ConnectionTransport::Tcp,
        ConnectionAddressFamily::Ipv6,
        SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], 51_842)).into(),
        SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 2], 443)).into(),
        ConnectionState::Established,
    )];
    for index in 0..MAX_MALICIOUS_CONNECTION_FINDINGS + 5 {
        connections.push(connection(
            ConnectionTransport::Tcp,
            ConnectionAddressFamily::Ipv4,
            SocketAddr::from(([127, 0, 0, 1], 52_000 + index as u16)).into(),
            SocketAddr::from(([10, 20, 0, 8], 6666)).into(),
            ConnectionState::Established,
        ));
    }
    let findings = malicious_connection_audit(&connections);
    assert_eq!(findings.len(), MAX_MALICIOUS_CONNECTION_FINDINGS);
    assert!(
        findings
            .iter()
            .all(|finding| finding.kind == MaliciousConnectionKind::SuspiciousPort)
    );
}

#[test]
fn audit_is_empty_for_clean_connections() {
    let clean = vec![connection(
        ConnectionTransport::Udp,
        ConnectionAddressFamily::Ipv4,
        SocketAddr::from(([127, 0, 0, 1], 53_535)).into(),
        SocketAddr::from(([127, 0, 0, 1], 53)).into(),
        ConnectionState::Unconnected,
    )];
    assert!(malicious_connection_audit(&clean).is_empty());
}
