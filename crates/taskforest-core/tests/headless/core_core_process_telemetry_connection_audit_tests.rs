use super::*;
use crate::core::device_state::{DeviceState, DeviceStatus};
use std::net::SocketAddr;

fn identity(pid: u32, start_token: u64) -> ProcessIdentity {
    ProcessIdentity { pid, start_token }
}

fn connection(
    provider: Option<u64>,
    local_port: u16,
    remote_port: u16,
    state: ConnectionState,
) -> ProcessConnection {
    ProcessConnection {
        transport: ConnectionTransport::Tcp,
        family: ConnectionAddressFamily::Ipv4,
        local: SocketAddr::from(([127, 0, 0, 1], local_port)).into(),
        remote: SocketAddr::from(([10, 20, 0, 8], remote_port)).into(),
        state,
        provider_key: provider.map(ConnectionProviderKey::from),
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    }
}

fn local_listener() -> ProcessConnection {
    ProcessConnection {
        transport: ConnectionTransport::Local,
        family: ConnectionAddressFamily::Local,
        local: ConnectionEndpoint::local("/run/demo.sock"),
        remote: ConnectionEndpoint::Unspecified,
        state: ConnectionState::Listen,
        provider_key: Some("local-token".into()),
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    }
}

fn snapshot(now_ms: u64, connections: Vec<ProcessConnection>) -> ProcessNetworkSnapshot {
    ProcessNetworkSnapshot {
        state: DeviceState::healthy(now_ms),
        connections,
        ..ProcessNetworkSnapshot::default()
    }
}

#[test]
fn tracker_emits_open_state_and_close_events_from_deltas() {
    let mut tracker = SocketConnectionAuditTracker::default();
    let baseline_connections = vec![
        connection(Some(1), 51_842, 443, ConnectionState::Established),
        local_listener(),
        connection(Some(2), 51_900, 8443, ConnectionState::Established),
    ];
    let baseline = tracker
        .observe(identity(42, 5), &snapshot(1_000, baseline_connections))
        .expect("first healthy snapshot is a baseline");
    assert_eq!(baseline.sampled_observations, 1);
    assert_eq!(baseline.active_connections, 3);
    assert!(!baseline.has_events());
    assert_eq!(baseline.total_events(), 0);

    let current = vec![
        connection(Some(1), 51_842, 443, ConnectionState::CloseWait),
        connection(Some(3), 51_842, 8443, ConnectionState::SynSent),
    ];
    let history = tracker
        .observe(identity(42, 5), &snapshot(2_000, current))
        .expect("second healthy snapshot emits events");
    assert_eq!(history.sampled_observations, 2);
    assert_eq!(history.active_connections, 2);
    assert_eq!(history.opened_total, 1);
    assert_eq!(history.state_changed_total, 1);
    assert_eq!(history.closed_total, 2);
    assert_eq!(history.total_events(), 4);
    assert_eq!(history.events.len(), 4);
    let kinds: Vec<_> = history.events.iter().map(|event| event.kind).collect();
    assert_eq!(
        kinds,
        vec![
            ConnectionAuditEventKind::StateChanged,
            ConnectionAuditEventKind::Opened,
            ConnectionAuditEventKind::Closed,
            ConnectionAuditEventKind::Closed,
        ]
    );
    let changed = &history.events[0];
    assert_eq!(changed.previous_state, Some(ConnectionState::Established));
    assert_eq!(changed.state, ConnectionState::CloseWait);
    assert_eq!(changed.observed_at_ms, 2_000);
    let opened = &history.events[1];
    assert_eq!(opened.previous_state, None);
    assert_eq!(opened.state, ConnectionState::SynSent);
    assert_eq!(
        opened.connection.provider_key,
        Some(ConnectionProviderKey::Numeric(3))
    );
    let closed = &history.events[2];
    assert_eq!(closed.previous_state, Some(ConnectionState::Listen));
    assert_eq!(closed.connection.transport, ConnectionTransport::Local);
    let sequences: Vec<_> = history.events.iter().map(|event| event.sequence).collect();
    assert_eq!(sequences, vec![1, 2, 3, 4]);
}

#[test]
fn tracker_matches_unkeyed_connections_by_endpoint_tuple_and_handles_duplicates() {
    let mut tracker = SocketConnectionAuditTracker::default();
    tracker.observe(
        identity(42, 5),
        &snapshot(
            1_000,
            vec![
                connection(None, 51_842, 443, ConnectionState::SynSent),
                connection(None, 51_842, 443, ConnectionState::SynSent),
            ],
        ),
    );
    let history = tracker
        .observe(
            identity(42, 5),
            &snapshot(
                2_000,
                vec![
                    connection(None, 51_842, 443, ConnectionState::SynSent),
                    connection(None, 51_842, 443, ConnectionState::Established),
                ],
            ),
        )
        .expect("second snapshot");
    assert_eq!(history.opened_total, 0);
    assert_eq!(history.closed_total, 0);
    assert_eq!(history.state_changed_total, 1);
    assert_eq!(
        history.events[0].kind,
        ConnectionAuditEventKind::StateChanged
    );
    assert_eq!(
        history.events[0].previous_state,
        Some(ConnectionState::SynSent)
    );
    assert_eq!(history.events[0].state, ConnectionState::Established);

    let moved = tracker
        .observe(
            identity(42, 5),
            &snapshot(
                3_000,
                vec![connection(None, 51_842, 8443, ConnectionState::SynSent)],
            ),
        )
        .expect("endpoint change closes the old tuple and opens a new one");
    assert!(moved.events.iter().any(|event| {
        event.kind == ConnectionAuditEventKind::Closed
            && event.connection.remote == SocketAddr::from(([10, 20, 0, 8], 443)).into()
    }));
    assert!(moved.events.iter().any(|event| {
        event.kind == ConnectionAuditEventKind::Opened
            && event.connection.remote == SocketAddr::from(([10, 20, 0, 8], 8443)).into()
    }));
}

#[test]
fn tracker_ignores_duplicate_rollback_and_unhealthy_snapshots() {
    let mut tracker = SocketConnectionAuditTracker::default();
    let waiting = snapshot(
        1_000,
        vec![connection(
            Some(1),
            51_842,
            443,
            ConnectionState::Established,
        )],
    );
    tracker.observe(identity(42, 5), &waiting);
    let duplicate = tracker
        .observe(identity(42, 5), &waiting)
        .expect("duplicate timestamp returns existing history");
    assert_eq!(duplicate.sampled_observations, 1);
    assert!(duplicate.events.is_empty());
    let older = tracker
        .observe(
            identity(42, 5),
            &snapshot(
                500,
                vec![connection(Some(2), 51_900, 8443, ConnectionState::SynSent)],
            ),
        )
        .expect("rolled-back timestamp returns existing history");
    assert_eq!(older.sampled_observations, 1);
    assert_eq!(older.active_connections, 1);
    assert!(older.events.is_empty());
    let newer = tracker
        .observe(
            identity(42, 5),
            &snapshot(
                2_000,
                vec![connection(Some(1), 51_842, 443, ConnectionState::CloseWait)],
            ),
        )
        .expect("newer snapshot advances history");
    assert_eq!(newer.sampled_observations, 2);
    assert_eq!(newer.events.len(), 1);

    let mut stale = waiting.clone();
    stale.state = DeviceState {
        status: DeviceStatus::Stale,
        last_success_ms: Some(3_000),
    };
    assert_eq!(tracker.observe(identity(42, 5), &stale), None);
    assert!(tracker.history().is_none());
    let mut timestampless = waiting;
    timestampless.state = DeviceState {
        status: DeviceStatus::Healthy,
        last_success_ms: None,
    };
    assert_eq!(tracker.observe(identity(42, 5), &timestampless), None);
    assert!(tracker.history().is_none());
}

#[test]
fn tracker_resets_on_identity_change_and_bounds_retained_events() {
    let mut tracker = SocketConnectionAuditTracker::default();
    let mut sequence = 1_u64;
    for _ in 0..(MAX_CONNECTION_AUDIT_EVENTS / 2 + 5) {
        let first = tracker
            .observe(identity(42, 5), &snapshot(sequence, vec![local_listener()]))
            .expect("baseline");
        let _ = first;
        let second = tracker
            .observe(identity(42, 5), &snapshot(sequence + 1, Vec::new()))
            .expect("close event");
        let _ = second;
        sequence += 2;
    }
    let bounded = tracker
        .history()
        .expect("history remains available")
        .clone();
    assert_eq!(bounded.events.len(), MAX_CONNECTION_AUDIT_EVENTS);
    assert!(bounded.total_events() > MAX_CONNECTION_AUDIT_EVENTS as u64);
    assert_eq!(
        bounded.total_events(),
        bounded.opened_total + bounded.state_changed_total + bounded.closed_total
    );

    let unrelated = snapshot(
        sequence + 10,
        vec![connection(Some(9), 52_000, 443, ConnectionState::SynSent)],
    );
    let fresh = tracker
        .observe(identity(43, 5), &unrelated)
        .expect("new pid resets baseline");
    assert_eq!(fresh.sampled_observations, 1);
    assert_eq!(fresh.opened_total, 0);
    assert_eq!(fresh.closed_total, 0);
    assert_eq!(fresh.active_connections, 1);
    assert!(fresh.events.is_empty());

    let reused = tracker
        .observe(identity(43, 6), &snapshot(sequence + 20, Vec::new()))
        .expect("pid reuse resets baseline");
    assert_eq!(reused.sampled_observations, 1);
    assert_eq!(reused.active_connections, 0);
    assert!(reused.events.is_empty());
}

#[test]
fn event_kind_tokens_are_stable() {
    assert_eq!(ConnectionAuditEventKind::Opened.as_str(), "opened");
    assert_eq!(
        ConnectionAuditEventKind::StateChanged.as_str(),
        "state_changed"
    );
    assert_eq!(ConnectionAuditEventKind::Closed.as_str(), "closed");
}
