//! Deterministic ordering helpers for macOS open-file, socket, and lock rows.
//!
//! Callers never rely on parser or provider insertion order; every source is
//! sorted with a total key before it is stored or projected.

use crate::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionTransport,
};

use super::model::{MacosFileLockFact, MacosOpenFileFact, MacosSocketFact};

/// Deterministically sort open-file facts by descriptor, kind, and path.
pub fn sort_open_file_facts(facts: &mut [MacosOpenFileFact]) {
    facts.sort_by(|left, right| {
        left.fd
            .is_none()
            .cmp(&right.fd.is_none())
            .then_with(|| left.fd.cmp(&right.fd))
            .then_with(|| left.descriptor.cmp(&right.descriptor))
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.path.cmp(&right.path))
            .then_with(|| left.deleted.cmp(&right.deleted))
            .then_with(|| left.socket_inode.cmp(&right.socket_inode))
    });
}

/// Deterministically sort socket facts by transport, family, endpoints, state, and handle.
pub fn sort_socket_facts(facts: &mut [MacosSocketFact]) {
    facts.sort_by(|left, right| {
        let left_connection = &left.connection;
        let right_connection = &right.connection;
        transport_rank(&left_connection.transport)
            .cmp(&transport_rank(&right_connection.transport))
            .then_with(|| {
                family_rank(&left_connection.family).cmp(&family_rank(&right_connection.family))
            })
            .then_with(|| {
                endpoint_sort_key(&left_connection.local)
                    .cmp(&endpoint_sort_key(&right_connection.local))
            })
            .then_with(|| {
                endpoint_sort_key(&left_connection.remote)
                    .cmp(&endpoint_sort_key(&right_connection.remote))
            })
            .then_with(|| {
                left_connection
                    .state
                    .as_str()
                    .cmp(right_connection.state.as_str())
            })
            .then_with(|| {
                left_connection
                    .provider_key
                    .as_ref()
                    .map(ToString::to_string)
                    .cmp(
                        &right_connection
                            .provider_key
                            .as_ref()
                            .map(ToString::to_string),
                    )
            })
            .then_with(|| {
                left_connection
                    .send_queue_bytes
                    .cmp(&right_connection.send_queue_bytes)
            })
            .then_with(|| {
                left_connection
                    .recv_queue_bytes
                    .cmp(&right_connection.recv_queue_bytes)
            })
            .then_with(|| {
                left_connection
                    .rtt_ms
                    .map(f32::to_bits)
                    .cmp(&right_connection.rtt_ms.map(f32::to_bits))
            })
            .then_with(|| left.fd.cmp(&right.fd))
            .then_with(|| left.socket_inode.cmp(&right.socket_inode))
    });
}

/// Deterministically sort file-lock facts by path, kind, holder, and handle.
pub fn sort_file_lock_facts(facts: &mut [MacosFileLockFact]) {
    facts.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.holder.cmp(&right.holder))
            .then_with(|| left.fd.cmp(&right.fd))
            .then_with(|| left.lock_id.cmp(&right.lock_id))
            .then_with(|| left.start.cmp(&right.start))
            .then_with(|| left.end.cmp(&right.end))
    });
}

fn transport_rank(transport: &ConnectionTransport) -> (u8, &str) {
    match transport {
        ConnectionTransport::Tcp => (0, "tcp"),
        ConnectionTransport::Udp => (1, "udp"),
        ConnectionTransport::Sctp => (2, "sctp"),
        ConnectionTransport::Local => (3, "local"),
        ConnectionTransport::Other(value) => (4, value.as_str()),
    }
}

fn family_rank(family: &ConnectionAddressFamily) -> (u8, &str) {
    match family {
        ConnectionAddressFamily::Ipv4 => (0, "ipv4"),
        ConnectionAddressFamily::Ipv6 => (1, "ipv6"),
        ConnectionAddressFamily::Local => (2, "local"),
        ConnectionAddressFamily::Unspecified => (3, "unspecified"),
        ConnectionAddressFamily::Other(value) => (4, value.as_str()),
    }
}

fn endpoint_sort_key(endpoint: &ConnectionEndpoint) -> (u8, String, u16) {
    match endpoint {
        ConnectionEndpoint::Ip(address) => (0, address.ip().to_string(), address.port()),
        ConnectionEndpoint::Local { path } => (1, path.clone(), 0),
        ConnectionEndpoint::Opaque { value } => (2, value.clone(), 0),
        ConnectionEndpoint::Unspecified => (3, String::new(), 0),
    }
}
