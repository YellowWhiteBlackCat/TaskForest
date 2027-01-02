//! Deterministic ordering helpers for browser rows, listeners, and failures.

use std::cmp::Ordering;

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionTransport,
};

use super::model::{PortConnectionRow, SocketRowOrigin, SocketScanFailure, SocketScanSource};

pub(super) fn compare_rows(left: &PortConnectionRow, right: &PortConnectionRow) -> Ordering {
    transport_sort_key(&left.connection.transport)
        .cmp(&transport_sort_key(&right.connection.transport))
        .then_with(|| {
            family_sort_key(&left.connection.family).cmp(&family_sort_key(&right.connection.family))
        })
        .then_with(|| {
            endpoint_sort_key(&left.connection.local)
                .cmp(&endpoint_sort_key(&right.connection.local))
        })
        .then_with(|| {
            endpoint_sort_key(&left.connection.remote)
                .cmp(&endpoint_sort_key(&right.connection.remote))
        })
        .then_with(|| {
            left.connection
                .state
                .as_str()
                .cmp(right.connection.state.as_str())
        })
        .then_with(|| left.owner.cmp(&right.owner))
        .then_with(|| left.process_name.cmp(&right.process_name))
        .then_with(|| {
            left.connection
                .provider_key
                .cmp(&right.connection.provider_key)
        })
        .then_with(|| origin_rank(left.origin).cmp(&origin_rank(right.origin)))
        .then_with(|| left.source_state.cmp(&right.source_state))
        .then_with(|| left.service.cmp(&right.service))
        .then_with(|| container_sort_key(left).cmp(&container_sort_key(right)))
        .then_with(|| {
            left.connection
                .rtt_ms
                .map(f32::to_bits)
                .cmp(&right.connection.rtt_ms.map(f32::to_bits))
        })
        .then_with(|| {
            left.connection
                .send_queue_bytes
                .cmp(&right.connection.send_queue_bytes)
        })
        .then_with(|| {
            left.connection
                .recv_queue_bytes
                .cmp(&right.connection.recv_queue_bytes)
        })
}

fn container_sort_key(row: &PortConnectionRow) -> (Option<&str>, Option<&str>, Option<&str>) {
    row.container
        .as_ref()
        .map_or((None, None, None), |container| {
            (
                Some(container.runtime.display_label()),
                Some(container.container_id.as_str()),
                container.name.as_deref(),
            )
        })
}

pub(super) fn compare_listener_rows(
    left: &PortConnectionRow,
    right: &PortConnectionRow,
) -> Ordering {
    let left_port = left
        .connection
        .local
        .as_socket_addr()
        .map(|address| address.port());
    let right_port = right
        .connection
        .local
        .as_socket_addr()
        .map(|address| address.port());
    transport_sort_key(&left.connection.transport)
        .cmp(&transport_sort_key(&right.connection.transport))
        .then_with(|| left_port.cmp(&right_port))
        .then_with(|| {
            family_sort_key(&left.connection.family).cmp(&family_sort_key(&right.connection.family))
        })
        .then_with(|| {
            endpoint_sort_key(&left.connection.local)
                .cmp(&endpoint_sort_key(&right.connection.local))
        })
        .then_with(|| left.owner.cmp(&right.owner))
        .then_with(|| left.process_name.cmp(&right.process_name))
        .then_with(|| {
            left.connection
                .provider_key
                .cmp(&right.connection.provider_key)
        })
        .then_with(|| origin_rank(left.origin).cmp(&origin_rank(right.origin)))
        .then_with(|| left.source_state.cmp(&right.source_state))
        .then_with(|| compare_rows(left, right))
}

fn transport_sort_key(transport: &ConnectionTransport) -> (u8, &str) {
    match transport {
        ConnectionTransport::Tcp => (0, "tcp"),
        ConnectionTransport::Udp => (1, "udp"),
        ConnectionTransport::Sctp => (2, "sctp"),
        ConnectionTransport::Local => (3, "local"),
        ConnectionTransport::Other(value) => (4, value.as_str()),
    }
}

fn family_sort_key(family: &ConnectionAddressFamily) -> (u8, &str) {
    match family {
        ConnectionAddressFamily::Ipv4 => (0, "ipv4"),
        ConnectionAddressFamily::Ipv6 => (1, "ipv6"),
        ConnectionAddressFamily::Local => (2, "local"),
        ConnectionAddressFamily::Unspecified => (3, "unspecified"),
        ConnectionAddressFamily::Other(value) => (4, value.as_str()),
    }
}

fn origin_rank(origin: SocketRowOrigin) -> u8 {
    match origin {
        SocketRowOrigin::ProcessConnection => 0,
        SocketRowOrigin::HostListener => 1,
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

pub(super) fn failure_sort_key(
    failure: &SocketScanFailure,
) -> (u8, u32, u64, String, DiagnosticEvidenceState) {
    match &failure.source {
        SocketScanSource::Process {
            identity,
            process_name,
        } => (
            0,
            identity.pid,
            identity.start_token,
            process_name.clone().unwrap_or_default(),
            failure.state,
        ),
        SocketScanSource::HostListeners => (1, 0, 0, String::new(), failure.state),
    }
}
