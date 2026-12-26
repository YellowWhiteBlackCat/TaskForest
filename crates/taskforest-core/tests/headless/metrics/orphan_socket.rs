use crate::core::metrics::{ListeningSocket, OrphanSocketLeakAudit, orphan_socket_leak_audit};
use crate::core::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionState, ConnectionTransport,
    ProcessConnection,
};
use std::net::{Ipv4Addr, SocketAddrV4};

fn endpoint(port: u16) -> ConnectionEndpoint {
    ConnectionEndpoint::Ip(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port).into())
}

fn connection(state: ConnectionState, port: u16) -> ProcessConnection {
    ProcessConnection {
        transport: ConnectionTransport::Tcp,
        family: ConnectionAddressFamily::Ipv4,
        local: endpoint(port),
        remote: endpoint(port + 1),
        state,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    }
}

fn listener(pid: Option<u32>, port: u16) -> ListeningSocket {
    ListeningSocket {
        transport: ConnectionTransport::Tcp,
        family: ConnectionAddressFamily::Ipv4,
        local: endpoint(port),
        pid,
        process_name: None,
    }
}

/// The leak audit's emptiness is a CONJUNCTION of two independent facts: no
/// half-closed connection AND no unowned listener. Either one alone makes
/// the audit non-empty — and neither may be silently dropped.
#[test]
fn orphan_socket_audit_is_empty_only_when_both_evidence_kinds_are_absent() {
    let empty = orphan_socket_leak_audit(&[], &[]);
    assert!(empty.is_empty());
    assert_eq!(empty.total(), 0);
    assert_eq!(empty.half_closed_connections, 0);
    assert!(empty.orphan_listeners.is_empty());

    // A half-closed connection alone is enough to make the audit non-empty.
    let half_closed_only = orphan_socket_leak_audit(
        &[connection(ConnectionState::CloseWait, 1000)],
        &[listener(Some(42), 2000)],
    );
    assert!(!half_closed_only.is_empty());
    assert_eq!(half_closed_only.half_closed_connections, 1);
    assert!(
        half_closed_only.orphan_listeners.is_empty(),
        "an attributed listener is never an orphan"
    );
    assert_eq!(half_closed_only.total(), 1);

    // An unowned listener alone is enough as well.
    let orphan_only = orphan_socket_leak_audit(
        &[connection(ConnectionState::Established, 1000)],
        &[listener(None, 2000)],
    );
    assert!(!orphan_only.is_empty());
    assert_eq!(orphan_only.half_closed_connections, 0);
    assert_eq!(orphan_only.orphan_listeners.len(), 1);
    assert_eq!(orphan_only.total(), 1);
    assert_eq!(orphan_only.orphan_listeners[0].local, endpoint(2000));
    assert_eq!(
        orphan_only.orphan_listeners[0].family,
        ConnectionAddressFamily::Ipv4
    );
    assert_eq!(
        orphan_only.orphan_listeners[0].transport,
        ConnectionTransport::Tcp
    );

    // Both together still count each kind once.
    let both = orphan_socket_leak_audit(
        &[
            connection(ConnectionState::CloseWait, 1000),
            connection(ConnectionState::CloseWait, 1001),
            connection(ConnectionState::Established, 1002),
        ],
        &[listener(None, 2000), listener(Some(7), 2001)],
    );
    assert!(!both.is_empty());
    assert_eq!(both.half_closed_connections, 2);
    assert_eq!(both.orphan_listeners.len(), 1);
    assert_eq!(both.total(), 3);
}

/// Only `CLOSE_WAIT` counts as half-closed: every other connection state is
/// a live or closing socket that has not leaked.
#[test]
fn orphan_socket_audit_counts_only_close_wait_connections() {
    let connections = vec![
        connection(ConnectionState::Established, 1000),
        connection(ConnectionState::CloseWait, 1001),
        connection(ConnectionState::TimeWait, 1002),
        connection(ConnectionState::SynSent, 1003),
    ];
    let audit = orphan_socket_leak_audit(&connections, &[]);
    assert_eq!(audit.half_closed_connections, 1);
    assert!(!audit.is_empty());
}

/// The audit is a plain typed value: it round-trips through the wire without
/// losing the count or the listener's identity, so a persisted audit stays
/// the same fact it was collected as.
#[test]
fn orphan_socket_audit_round_trips_through_the_wire() {
    let audit = orphan_socket_leak_audit(
        &[connection(ConnectionState::CloseWait, 1000)],
        &[listener(None, 2000)],
    );
    let encoded = serde_json::to_value(&audit).expect("audit should serialize");
    let decoded: OrphanSocketLeakAudit =
        serde_json::from_value(encoded).expect("audit should deserialize");
    assert_eq!(decoded, audit);
    assert_eq!(decoded.half_closed_connections, 1);
    assert_eq!(decoded.orphan_listeners.len(), 1);
}
