//! Pure network threat heuristics over the observed process connections.
//!
//! The platform projection remains the sole source of observed endpoints and
//! states. This module applies a small, deterministic rule set over those
//! facts: it never invents traffic, and uncollected facts simply produce no
//! finding.

use serde::{Deserialize, Serialize};

use super::{ConnectionAddressFamily, ConnectionEndpoint, ConnectionTransport, ProcessConnection};

/// Maximum retained threat findings for one connection snapshot.
pub const MAX_MALICIOUS_CONNECTION_FINDINGS: usize = 32;

/// Heuristic category for one suspicious connection observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaliciousConnectionKind {
    /// The outbound remote endpoint uses a port in the product's suspicious
    /// port census.
    SuspiciousPort,
    /// The outbound endpoint is unspecified or opaque, leaving attribution
    /// unavailable rather than assumed harmless.
    UnspecifiedEndpoint,
}

/// One bounded malicious-connection heuristic finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaliciousConnectionFinding {
    pub transport: ConnectionTransport,
    pub family: ConnectionAddressFamily,
    pub local: ConnectionEndpoint,
    pub remote: ConnectionEndpoint,
    pub state: super::ConnectionState,
    pub kind: MaliciousConnectionKind,
}

/// Census of remote ports treated as suspicious outbound destinations.
const SUSPICIOUS_REMOTE_PORTS: &[u16] = &[
    1337, 27183, 4444, 5555, 6666, 8080, 8888, 9999, 1433, 3389, 5432, 5900,
];

/// Apply the connection threat heuristic to observed connections.
///
/// Findings are ordered by kind, transport, family, local endpoint, remote
/// endpoint, and provider-independent endpoint identity, then capped at
/// [`MAX_MALICIOUS_CONNECTION_FINDINGS`].
#[must_use]
pub fn malicious_connection_audit(
    connections: &[ProcessConnection],
) -> Vec<MaliciousConnectionFinding> {
    let mut findings = Vec::new();
    for connection in connections {
        if let Some(remote_port) = connection
            .remote
            .as_socket_addr()
            .map(|address| address.port())
            && SUSPICIOUS_REMOTE_PORTS.contains(&remote_port)
        {
            findings.push(MaliciousConnectionFinding {
                transport: connection.transport.clone(),
                family: connection.family.clone(),
                local: connection.local.clone(),
                remote: connection.remote.clone(),
                state: connection.state,
                kind: MaliciousConnectionKind::SuspiciousPort,
            });
        }
        if matches!(connection.remote, ConnectionEndpoint::Unspecified)
            || matches!(connection.remote, ConnectionEndpoint::Opaque { .. })
        {
            findings.push(MaliciousConnectionFinding {
                transport: connection.transport.clone(),
                family: connection.family.clone(),
                local: connection.local.clone(),
                remote: connection.remote.clone(),
                state: connection.state,
                kind: MaliciousConnectionKind::UnspecifiedEndpoint,
            });
        }
    }
    findings.sort_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then_with(|| {
                connection_transport_order(&left.transport)
                    .cmp(&connection_transport_order(&right.transport))
            })
            .then_with(|| {
                connection_family_order(&left.family).cmp(&connection_family_order(&right.family))
            })
            .then_with(|| left.local.to_string().cmp(&right.local.to_string()))
            .then_with(|| left.remote.to_string().cmp(&right.remote.to_string()))
            .then_with(|| left.state.as_str().cmp(right.state.as_str()))
    });
    findings.truncate(MAX_MALICIOUS_CONNECTION_FINDINGS);
    findings
}

fn connection_transport_order(transport: &ConnectionTransport) -> u8 {
    match transport {
        ConnectionTransport::Tcp => 0,
        ConnectionTransport::Udp => 1,
        ConnectionTransport::Sctp => 2,
        ConnectionTransport::Local => 3,
        ConnectionTransport::Other(_) => 4,
    }
}

fn connection_family_order(family: &ConnectionAddressFamily) -> u8 {
    match family {
        ConnectionAddressFamily::Ipv4 => 0,
        ConnectionAddressFamily::Ipv6 => 1,
        ConnectionAddressFamily::Local => 2,
        ConnectionAddressFamily::Unspecified => 3,
        ConnectionAddressFamily::Other(_) => 4,
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_malicious_connection_tests.rs"]
mod tests;
