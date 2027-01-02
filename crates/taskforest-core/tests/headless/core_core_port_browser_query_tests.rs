//! Query, reverse-lookup, filter, bounds, and listener-topology behavior tests.

use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use super::fixtures::*;
use super::*;
use crate::core::device_state::{DeviceState, DeviceStatus};
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::metrics::ListeningSocket;
use crate::core::process_telemetry::{
    ApplicationProtocol, ConnectionAddressFamily, ConnectionEndpoint, ConnectionState,
    ConnectionTransport,
};

#[test]
fn query_filters_by_port_address_state_process_service_and_container() {
    let snapshot = sample_snapshot();

    let by_port = snapshot.query(&PortQuery {
        port: Some(8_080),
        ..PortQuery::default()
    });
    assert_eq!(by_port.total_matched, 2);
    assert_eq!(by_port.rows.len(), 2);
    assert_eq!(by_port.availability, PortQueryAvailability::Complete);
    assert_eq!(by_port.evidence, DiagnosticEvidenceState::Observed);
    assert!(by_port.failures.is_empty());
    assert!(!by_port.truncated);
    assert_eq!(
        by_port.rows[0].owner,
        SocketOwner::Exact(live_key(100, 1_000))
    );
    assert_eq!(
        by_port.rows[1].owner,
        SocketOwner::Exact(live_key(200, 2_000))
    );

    let by_local_port = snapshot.query(&PortQuery {
        local_port: Some(5_432),
        ..PortQuery::default()
    });
    assert_eq!(by_local_port.rows.len(), 1);
    assert_eq!(
        by_local_port.rows[0].owner,
        SocketOwner::Exact(live_key(200, 2_000))
    );
    assert_eq!(by_local_port.rows[0].local_port(), Some(5_432));

    let by_remote_port = snapshot.query(&PortQuery {
        remote_port: Some(443),
        ..PortQuery::default()
    });
    assert_eq!(by_remote_port.total_matched, 2);
    assert_eq!(
        by_remote_port.rows[0].connection.family,
        ConnectionAddressFamily::Ipv4
    );
    assert_eq!(by_remote_port.rows[0].send_queue_bytes(), Some(120));
    assert_eq!(by_remote_port.rows[0].recv_queue_bytes(), Some(64));
    assert_eq!(
        by_remote_port.rows[1].connection.family,
        ConnectionAddressFamily::Ipv6
    );
    assert_eq!(by_remote_port.rows[1].send_queue_bytes(), None);
    assert_eq!(by_remote_port.rows[1].recv_queue_bytes(), None);

    let listeners = snapshot.query(&PortQuery {
        state: Some(ConnectionState::Listen),
        ..PortQuery::default()
    });
    assert_eq!(listeners.total_matched, 6);
    assert!(listeners.rows.iter().all(PortConnectionRow::is_listener));
    assert!(
        listeners
            .rows
            .iter()
            .any(|row| row.origin == SocketRowOrigin::HostListener)
    );

    let unix = snapshot.query(&PortQuery {
        transport: Some(ConnectionTransport::Local),
        address: Some(PortAddressQuery::LocalPath("/run/app.sock".into())),
        ..PortQuery::default()
    });
    assert_eq!(unix.rows.len(), 1);
    assert_eq!(unix.rows[0].owner, SocketOwner::Exact(live_key(200, 2_000)));

    let ipv6 = snapshot.query(&PortQuery {
        family: Some(ConnectionAddressFamily::Ipv6),
        ..PortQuery::default()
    });
    assert_eq!(ipv6.total_matched, 2);
    assert!(
        ipv6.rows
            .iter()
            .all(|row| row.connection.family == ConnectionAddressFamily::Ipv6)
    );

    let by_address = snapshot.lookup_by_address(
        PortAddressQuery::Ip("127.0.0.1".parse().expect("ipv4 literal")),
        20,
    );
    assert_eq!(by_address.total_matched, 3);
    assert!(by_address.rows.iter().all(|row| {
        row.connection
            .local
            .as_socket_addr()
            .is_some_and(|address| address.ip().to_string() == "127.0.0.1")
            || row
                .connection
                .remote
                .as_socket_addr()
                .is_some_and(|address| address.ip().to_string() == "127.0.0.1")
    }));

    let by_ipv6_address = snapshot.lookup_by_address(
        PortAddressQuery::Ip("2001:db8::2".parse::<IpAddr>().expect("ipv6 literal")),
        20,
    );
    assert_eq!(by_ipv6_address.rows.len(), 1);
    assert_eq!(by_ipv6_address.rows[0].remote_port(), Some(443));

    let by_process = snapshot.query(&PortQuery {
        process_name: Some("WEB".into()),
        ..PortQuery::default()
    });
    assert_eq!(by_process.total_matched, 3);
    assert!(
        by_process
            .rows
            .iter()
            .all(|row| row.owner == SocketOwner::Exact(live_key(100, 1_000)))
    );

    let by_service = snapshot.query(&PortQuery {
        service: Some("nginx".into()),
        ..PortQuery::default()
    });
    assert_eq!(by_service.total_matched, 3);

    let by_container = snapshot.query(&PortQuery {
        container: Some("ABC123".into()),
        ..PortQuery::default()
    });
    assert_eq!(by_container.total_matched, 3);

    let by_host_pid = snapshot.query(&PortQuery {
        pid: Some(300),
        ..PortQuery::default()
    });
    assert_eq!(by_host_pid.rows.len(), 1);
    assert_eq!(by_host_pid.rows[0].owner, SocketOwner::PidOnly(300));
    assert_eq!(by_host_pid.rows[0].origin, SocketRowOrigin::HostListener);
    assert_eq!(by_host_pid.rows[0].process_name.as_deref(), Some("mdns"));

    let unattributed = snapshot.query(&PortQuery {
        port: Some(9_090),
        ..PortQuery::default()
    });
    assert_eq!(unattributed.rows.len(), 1);
    assert_eq!(unattributed.rows[0].owner, SocketOwner::Unattributed);

    let https = snapshot.query(&PortQuery {
        application_protocol: Some(ApplicationProtocol::Https),
        ..PortQuery::default()
    });
    assert_eq!(https.total_matched, 2);
    assert_eq!(https.rows.len(), 2);

    let combined = snapshot.query(&PortQuery {
        transport: Some(ConnectionTransport::Tcp),
        pid: Some(200),
        state: Some(ConnectionState::Listen),
        ..PortQuery::default()
    });
    assert_eq!(combined.rows.len(), 1);
    assert_eq!(
        combined.rows[0].connection.family,
        ConnectionAddressFamily::Ipv6
    );
}

#[test]
fn source_failures_stay_distinct_from_confirmed_empty_results() {
    let unscanned = PortBrowserSnapshot::default();
    let unscanned_result = unscanned.lookup_by_port(80, 10);
    assert!(unscanned_result.rows.is_empty());
    assert_eq!(
        unscanned_result.availability,
        PortQueryAvailability::Unavailable
    );
    assert_eq!(
        unscanned_result.evidence,
        DiagnosticEvidenceState::MissingObservation
    );
    assert!(!unscanned_result.is_confirmed_no_match());

    let empty_healthy = PortBrowserSnapshot {
        observed_at_ms: Some(10),
        processes: vec![process_inventory(10, 100, Some("idle"), Vec::new())],
        host_listeners: None,
    };
    let empty_result = empty_healthy.lookup_by_port(80, 10);
    assert!(empty_result.rows.is_empty());
    assert_eq!(empty_result.availability, PortQueryAvailability::Complete);
    assert_eq!(empty_result.evidence, DiagnosticEvidenceState::Observed);
    assert!(empty_result.failures.is_empty());
    assert!(empty_result.is_confirmed_no_match());

    let denied_snapshot = PortBrowserSnapshot {
        observed_at_ms: Some(10),
        processes: vec![ProcessSocketInventory {
            identity: identity(11, 110),
            process_name: Some("denied".into()),
            service: None,
            container: None,
            network: failed_network(DeviceStatus::PermissionDenied, Some(9)),
        }],
        host_listeners: None,
    };
    let denied_result = denied_snapshot.lookup_by_port(80, 10);
    assert!(denied_result.rows.is_empty());
    assert_eq!(
        denied_result.availability,
        PortQueryAvailability::Unavailable
    );
    assert_eq!(
        denied_result.evidence,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert!(!denied_result.is_confirmed_no_match());
    assert_eq!(denied_result.failures.len(), 1);
    assert_eq!(
        denied_result.failures[0].state,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        denied_result.failures[0].source,
        SocketScanSource::Process {
            identity: identity(11, 110),
            process_name: Some("denied".into()),
        }
    );

    let unsupported_snapshot = PortBrowserSnapshot {
        processes: vec![ProcessSocketInventory {
            identity: identity(12, 120),
            process_name: None,
            service: None,
            container: None,
            network: failed_network(DeviceStatus::Unsupported, None),
        }],
        ..PortBrowserSnapshot::default()
    };
    let unsupported_result = unsupported_snapshot.lookup_by_port(80, 10);
    assert_eq!(
        unsupported_result.availability,
        PortQueryAvailability::Unavailable
    );
    assert_eq!(
        unsupported_result.evidence,
        DiagnosticEvidenceState::Unsupported
    );

    let external_snapshot = PortBrowserSnapshot {
        processes: vec![ProcessSocketInventory {
            identity: identity(13, 130),
            process_name: None,
            service: None,
            container: None,
            network: failed_network(DeviceStatus::MissingTool, None),
        }],
        ..PortBrowserSnapshot::default()
    };
    let external_result = external_snapshot.lookup_by_port(80, 10);
    assert_eq!(
        external_result.evidence,
        DiagnosticEvidenceState::ExternalBlocked
    );

    let stale_snapshot = PortBrowserSnapshot {
        processes: vec![ProcessSocketInventory {
            identity: identity(14, 140),
            process_name: None,
            service: None,
            container: None,
            network: failed_network(DeviceStatus::Stale, Some(1)),
        }],
        ..PortBrowserSnapshot::default()
    };
    assert_eq!(
        stale_snapshot.lookup_by_port(80, 10).evidence,
        DiagnosticEvidenceState::MissingObservation
    );

    let partial_snapshot = PortBrowserSnapshot {
        observed_at_ms: Some(20),
        processes: vec![
            process_inventory(
                20,
                200,
                Some("readable"),
                vec![tcp_v4(
                    ([0, 0, 0, 0], 8_080),
                    ([127, 0, 0, 1], 0),
                    ConnectionState::Listen,
                )],
            ),
            ProcessSocketInventory {
                identity: identity(21, 210),
                process_name: Some("denied".into()),
                service: None,
                container: None,
                network: failed_network(DeviceStatus::PermissionDenied, Some(19)),
            },
        ],
        host_listeners: None,
    };
    let partial_match = partial_snapshot.lookup_by_port(8_080, 10);
    assert_eq!(partial_match.rows.len(), 1);
    assert_eq!(partial_match.availability, PortQueryAvailability::Partial);
    assert!(partial_match.is_partial());
    assert_eq!(
        partial_match.evidence,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(partial_match.failures.len(), 1);
    assert!(!partial_match.is_confirmed_no_match());

    let partial_miss = partial_snapshot.lookup_by_port(9_999, 10);
    assert!(partial_miss.rows.is_empty());
    assert_eq!(partial_miss.availability, PortQueryAvailability::Partial);
    assert_eq!(
        partial_miss.evidence,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert!(!partial_miss.is_confirmed_no_match());

    let host_denied = PortBrowserSnapshot {
        processes: vec![process_inventory(30, 300, Some("readable"), Vec::new())],
        host_listeners: Some(HostListenerInventory {
            state: DeviceState {
                status: DeviceStatus::Unsupported,
                last_success_ms: None,
            },
            listeners: Vec::new(),
        }),
        ..PortBrowserSnapshot::default()
    };
    let host_denied_result = host_denied.lookup_by_port(80, 10);
    assert_eq!(
        host_denied_result.availability,
        PortQueryAvailability::Partial
    );
    assert_eq!(
        host_denied_result.evidence,
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(host_denied_result.failures.len(), 1);
    assert_eq!(
        host_denied_result.failures[0].source,
        SocketScanSource::HostListeners
    );

    let invalid_identity = PortBrowserSnapshot {
        processes: vec![ProcessSocketInventory {
            identity: identity(40, 0),
            process_name: Some("no-token".into()),
            service: None,
            container: None,
            network: healthy_network(
                30,
                vec![tcp_v4(
                    ([10, 0, 0, 1], 40_000),
                    ([198, 51, 100, 1], 443),
                    ConnectionState::Established,
                )],
            ),
        }],
        host_listeners: None,
        ..PortBrowserSnapshot::default()
    };
    let invalid_identity_result = invalid_identity.lookup_by_port(40_000, 10);
    assert_eq!(invalid_identity_result.rows.len(), 1);
    assert_eq!(
        invalid_identity_result.rows[0].owner,
        SocketOwner::PidOnly(40)
    );
    assert_eq!(
        invalid_identity_result.availability,
        PortQueryAvailability::Partial
    );
    assert_eq!(
        invalid_identity_result.evidence,
        DiagnosticEvidenceState::MissingObservation
    );
    assert!(!invalid_identity_result.is_confirmed_no_match());
}

#[test]
fn reverse_lookup_is_stable_sorted_and_bounded() {
    let snapshot = sample_snapshot();

    let local = snapshot.lookup_by_port(5_432, 10);
    assert_eq!(local.total_matched, 1);
    assert_eq!(
        local.rows[0].owner,
        SocketOwner::Exact(live_key(200, 2_000))
    );
    assert_eq!(local.rows[0].local_port(), Some(5_432));

    let remote = snapshot.lookup_by_port(50_000, 10);
    assert_eq!(remote.total_matched, 1);
    assert_eq!(remote.rows[0].remote_port(), Some(50_000));

    let missing = snapshot.lookup_by_port(65_000, 10);
    assert!(missing.rows.is_empty());
    assert!(missing.is_confirmed_no_match());

    let reversed = {
        let mut snapshot = snapshot.clone();
        for process in &mut snapshot.processes {
            process.network.connections.reverse();
        }
        snapshot.processes.reverse();
        if let Some(host) = &mut snapshot.host_listeners {
            host.listeners.reverse();
        }
        snapshot
    };
    let first_query = snapshot.query(&PortQuery::default());
    let second_query = reversed.query(&PortQuery::default());
    assert_eq!(first_query.rows, second_query.rows);

    let mut connections = Vec::new();
    for index in 0..(MAX_PORT_QUERY_LIMIT + 5) {
        let local_port = 20_000 + u16::try_from(index).expect("fixture port fits u16");
        connections.push(tcp_v4(
            ([127, 0, 0, 1], local_port),
            ([198, 51, 100, 1], 443),
            ConnectionState::Established,
        ));
    }
    let large = PortBrowserSnapshot {
        observed_at_ms: Some(1_000),
        processes: vec![process_inventory(50, 500, Some("bulk"), connections)],
        host_listeners: None,
    };
    let total = MAX_PORT_QUERY_LIMIT + 5;
    let clamped = large.query(&PortQuery {
        remote_port: Some(443),
        limit: MAX_PORT_QUERY_LIMIT * 4,
        ..PortQuery::default()
    });
    assert_eq!(clamped.limit_applied, MAX_PORT_QUERY_LIMIT);
    assert_eq!(clamped.total_matched, total);
    assert_eq!(clamped.rows.len(), MAX_PORT_QUERY_LIMIT);
    assert!(clamped.truncated);
    assert_eq!(clamped.rows[0].local_port(), Some(20_000));
    assert_eq!(
        clamped.rows[MAX_PORT_QUERY_LIMIT - 1].local_port(),
        Some(20_000 + 1_023)
    );

    let bounded = large.query(&PortQuery {
        remote_port: Some(443),
        limit: 10,
        ..PortQuery::default()
    });
    assert_eq!(bounded.total_matched, total);
    assert_eq!(bounded.rows.len(), 10);
    assert_eq!(bounded.limit_applied, 10);
    assert!(bounded.truncated);

    let zero = large.query(&PortQuery {
        remote_port: Some(443),
        limit: 0,
        ..PortQuery::default()
    });
    assert!(zero.rows.is_empty());
    assert_eq!(zero.total_matched, total);
    assert!(zero.truncated);
    assert!(!zero.is_confirmed_no_match());

    let default_query = PortQuery::default();
    assert_eq!(default_query.limit, DEFAULT_PORT_QUERY_LIMIT);
    assert_eq!(
        PortQuery {
            limit: usize::MAX,
            ..PortQuery::default()
        }
        .effective_limit(),
        MAX_PORT_QUERY_LIMIT
    );
}

#[test]
fn listener_topology_detects_conflicts_and_bounds_results() {
    let split_loopback = tcp_v4(
        ([127, 0, 0, 1], 9_090),
        ([0, 0, 0, 0], 0),
        ConnectionState::Listen,
    );
    let split_external = tcp_v4(
        ([192, 0, 2, 1], 9_090),
        ([0, 0, 0, 0], 0),
        ConnectionState::Listen,
    );
    let snapshot = PortBrowserSnapshot {
        observed_at_ms: Some(1_000),
        processes: vec![
            process_inventory(
                10,
                100,
                Some("alpha"),
                vec![listener_v4(ConnectionTransport::Tcp, 8_080)],
            ),
            process_inventory(
                20,
                200,
                Some("beta"),
                vec![connection(
                    ConnectionTransport::Tcp,
                    ConnectionAddressFamily::Ipv4,
                    SocketAddr::from(([127, 0, 0, 1], 8_080)).into(),
                    ConnectionEndpoint::Unspecified,
                    ConnectionState::Listen,
                )],
            ),
            process_inventory(
                30,
                300,
                Some("gamma"),
                vec![connection(
                    ConnectionTransport::Tcp,
                    ConnectionAddressFamily::Ipv4,
                    SocketAddr::from(([127, 0, 0, 1], 8_080)).into(),
                    ConnectionEndpoint::Unspecified,
                    ConnectionState::Listen,
                )],
            ),
            process_inventory(
                40,
                400,
                Some("delta"),
                vec![listener_v4(ConnectionTransport::Udp, 8_080)],
            ),
            process_inventory(
                50,
                500,
                Some("epsilon"),
                vec![connection(
                    ConnectionTransport::Tcp,
                    ConnectionAddressFamily::Ipv4,
                    SocketAddr::from(([127, 0, 0, 1], 8_443)).into(),
                    ConnectionEndpoint::Unspecified,
                    ConnectionState::Listen,
                )],
            ),
            process_inventory(
                60,
                600,
                Some("zeta"),
                vec![tcp_v6(
                    (Ipv6Addr::UNSPECIFIED, 8_080),
                    (Ipv6Addr::UNSPECIFIED, 0),
                    ConnectionState::Listen,
                )],
            ),
            process_inventory(
                70,
                700,
                Some("eta"),
                vec![tcp_v6(
                    (Ipv6Addr::LOCALHOST, 8_080),
                    (Ipv6Addr::UNSPECIFIED, 0),
                    ConnectionState::Listen,
                )],
            ),
            process_inventory(
                80,
                800,
                Some("theta"),
                vec![connection(
                    ConnectionTransport::Local,
                    ConnectionAddressFamily::Local,
                    ConnectionEndpoint::local("/run/theta.sock"),
                    ConnectionEndpoint::Unspecified,
                    ConnectionState::Listen,
                )],
            ),
            process_inventory(90, 900, Some("iota"), vec![split_loopback, split_external]),
        ],
        host_listeners: None,
    };

    let topology = snapshot.listener_topology(MAX_PORT_QUERY_LIMIT);
    assert_eq!(topology.total_listeners, 10);
    assert_eq!(topology.listeners.len(), 10);
    assert_eq!(topology.total_conflicts, 5);
    assert_eq!(topology.conflicts.len(), 5);
    assert!(!topology.truncated);
    assert_eq!(topology.availability, PortQueryAvailability::Complete);
    assert_eq!(topology.evidence, DiagnosticEvidenceState::Observed);
    assert!(topology.failures.is_empty());
    assert!(
        topology
            .listeners
            .iter()
            .any(|row| row.connection.transport == ConnectionTransport::Local)
    );
    let kinds: Vec<PortConflictKind> = topology
        .conflicts
        .iter()
        .map(|conflict| conflict.kind)
        .collect();
    assert!(kinds.contains(&PortConflictKind::DuplicateEndpoint));
    assert!(kinds.contains(&PortConflictKind::WildcardOverlap));
    assert!(kinds.contains(&PortConflictKind::CrossFamilyWildcardOverlap));
    assert!(topology.conflicts.iter().all(|conflict| {
        conflict.transport == ConnectionTransport::Tcp
            && conflict.port == 8_080
            && conflict.first.connection.transport == ConnectionTransport::Tcp
            && conflict.second.connection.transport == ConnectionTransport::Tcp
    }));
    assert!(topology.conflicts.iter().any(|conflict| {
        conflict.kind == PortConflictKind::DuplicateEndpoint
            && conflict.first.connection.local == SocketAddr::from(([127, 0, 0, 1], 8_080)).into()
            && conflict.second.connection.local == SocketAddr::from(([127, 0, 0, 1], 8_080)).into()
    }));
    assert!(
        !topology
            .conflicts
            .iter()
            .any(|conflict| conflict.port == 9_090)
    );

    let bounded = snapshot.listener_topology(3);
    assert_eq!(bounded.total_listeners, 10);
    assert_eq!(bounded.listeners.len(), 3);
    assert_eq!(bounded.total_conflicts, 5);
    assert_eq!(bounded.conflicts.len(), 3);
    assert_eq!(bounded.limit_applied, 3);
    assert!(bounded.truncated);
}

#[test]
fn host_listener_rows_merge_duplicates_without_inventing_identity() {
    let snapshot = PortBrowserSnapshot {
        observed_at_ms: Some(1_000),
        processes: vec![
            process_inventory(
                10,
                100,
                Some("alpha"),
                vec![connection(
                    ConnectionTransport::Tcp,
                    ConnectionAddressFamily::Ipv4,
                    SocketAddr::from(([127, 0, 0, 1], 9_000)).into(),
                    ConnectionEndpoint::Unspecified,
                    ConnectionState::Listen,
                )],
            ),
            ProcessSocketInventory {
                identity: identity(20, 200),
                process_name: None,
                service: None,
                container: None,
                network: healthy_network(
                    1_000,
                    vec![connection(
                        ConnectionTransport::Tcp,
                        ConnectionAddressFamily::Ipv4,
                        SocketAddr::from(([127, 0, 0, 1], 9_100)).into(),
                        ConnectionEndpoint::Unspecified,
                        ConnectionState::Listen,
                    )],
                ),
            },
        ],
        host_listeners: Some(HostListenerInventory {
            state: DeviceState::healthy(1_000),
            listeners: vec![
                ListeningSocket {
                    transport: ConnectionTransport::Tcp,
                    family: ConnectionAddressFamily::Ipv4,
                    local: SocketAddr::from(([127, 0, 0, 1], 9_000)).into(),
                    pid: Some(10),
                    process_name: Some("host-alpha".into()),
                },
                ListeningSocket {
                    transport: ConnectionTransport::Tcp,
                    family: ConnectionAddressFamily::Ipv4,
                    local: SocketAddr::from(([127, 0, 0, 1], 9_100)).into(),
                    pid: Some(20),
                    process_name: Some("enriched".into()),
                },
                ListeningSocket {
                    transport: ConnectionTransport::Tcp,
                    family: ConnectionAddressFamily::Ipv4,
                    local: SocketAddr::from(([127, 0, 0, 1], 9_000)).into(),
                    pid: None,
                    process_name: None,
                },
                ListeningSocket {
                    transport: ConnectionTransport::Udp,
                    family: ConnectionAddressFamily::Ipv4,
                    local: SocketAddr::from(([0, 0, 0, 0], 9_002)).into(),
                    pid: None,
                    process_name: None,
                },
            ],
        }),
    };

    let alpha = snapshot.lookup_by_port(9_000, 10);
    assert_eq!(alpha.rows.len(), 1);
    assert_eq!(alpha.rows[0].owner, SocketOwner::Exact(live_key(10, 100)));
    assert_eq!(alpha.rows[0].process_name.as_deref(), Some("alpha"));

    let beta = snapshot.lookup_by_port(9_100, 10);
    assert_eq!(beta.rows.len(), 1);
    assert_eq!(beta.rows[0].owner, SocketOwner::Exact(live_key(20, 200)));
    assert_eq!(beta.rows[0].process_name.as_deref(), Some("enriched"));

    let unowned = snapshot.lookup_by_port(9_002, 10);
    assert_eq!(unowned.rows.len(), 1);
    assert_eq!(unowned.rows[0].owner, SocketOwner::Unattributed);
    assert_eq!(unowned.rows[0].origin, SocketRowOrigin::HostListener);
}
