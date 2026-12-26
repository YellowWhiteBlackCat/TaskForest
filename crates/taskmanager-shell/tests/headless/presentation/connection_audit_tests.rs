use super::*;
use std::net::SocketAddr;
use taskforest_core::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionAuditEvent, ConnectionAuditEventKind, ConnectionEndpoint,
    ConnectionState, ConnectionTransport, ProcessConnection, SocketConnectionAuditHistory,
};
use taskmanager_application::i18n::{Language, t, with_language};

fn connection(
    transport: ConnectionTransport,
    family: ConnectionAddressFamily,
    local: SocketAddr,
    remote: SocketAddr,
    state: ConnectionState,
) -> ProcessConnection {
    ProcessConnection {
        transport,
        family,
        local: local.into(),
        remote: remote.into(),
        state,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    }
}

#[test]
fn connection_audit_summary_keeps_baseline_and_counts_honest() {
    with_language(Language::En, || {
        let empty = SocketConnectionAuditHistory::default();
        assert_eq!(connection_audit_summary(&empty), None);

        let baseline = SocketConnectionAuditHistory {
            observed_at_ms: Some(1_000),
            sampled_observations: 1,
            active_connections: 3,
            ..SocketConnectionAuditHistory::default()
        };
        assert_eq!(
            connection_audit_summary(&baseline).as_deref(),
            Some("Connection audit: sampling baseline · active 3")
        );

        let folded = SocketConnectionAuditHistory {
            sampled_observations: 2,
            active_connections: 2,
            opened_total: 1,
            state_changed_total: 1,
            closed_total: 2,
            ..SocketConnectionAuditHistory::default()
        };
        assert_eq!(
            connection_audit_summary(&folded).as_deref(),
            Some("Connection audit: opened 1 · state changes 1 · closed 2 · active 2")
        );
    });
}

#[test]
fn connection_audit_rows_render_signed_transitions_and_bound_history() {
    with_language(Language::En, || {
        let tcp = connection(
            ConnectionTransport::Tcp,
            ConnectionAddressFamily::Ipv4,
            SocketAddr::from(([127, 0, 0, 1], 51_842)),
            SocketAddr::from(([10, 20, 0, 8], 443)),
            ConnectionState::CloseWait,
        );
        let local = ProcessConnection {
            transport: ConnectionTransport::Local,
            family: ConnectionAddressFamily::Local,
            local: ConnectionEndpoint::local("/run/taskmanager.sock"),
            remote: ConnectionEndpoint::Unspecified,
            state: ConnectionState::Listen,
            provider_key: None,
            rtt_ms: None,
            send_queue_bytes: None,
            recv_queue_bytes: None,
        };
        let events = vec![
            ConnectionAuditEvent {
                sequence: 1,
                observed_at_ms: 2_000,
                kind: ConnectionAuditEventKind::StateChanged,
                previous_state: Some(ConnectionState::Established),
                connection: tcp,
                state: ConnectionState::CloseWait,
            },
            ConnectionAuditEvent {
                sequence: 2,
                observed_at_ms: 2_000,
                kind: ConnectionAuditEventKind::Opened,
                previous_state: None,
                connection: local,
                state: ConnectionState::Listen,
            },
            ConnectionAuditEvent {
                sequence: 3,
                observed_at_ms: 2_000,
                kind: ConnectionAuditEventKind::Closed,
                previous_state: Some(ConnectionState::Established),
                connection: connection(
                    ConnectionTransport::Tcp,
                    ConnectionAddressFamily::Ipv6,
                    "[::1]:51843".parse().expect("ipv6 socket address"),
                    "[2001:db8::8]:443".parse().expect("ipv6 socket address"),
                    ConnectionState::Established,
                ),
                state: ConnectionState::Established,
            },
            ConnectionAuditEvent {
                sequence: 4,
                observed_at_ms: 2_000,
                kind: ConnectionAuditEventKind::Opened,
                previous_state: None,
                connection: connection(
                    ConnectionTransport::Udp,
                    ConnectionAddressFamily::Ipv6,
                    "[::1]:53535".parse().expect("ipv6 socket address"),
                    "[::1]:53".parse().expect("ipv6 socket address"),
                    ConnectionState::Unconnected,
                ),
                state: ConnectionState::Unconnected,
            },
            ConnectionAuditEvent {
                sequence: 5,
                observed_at_ms: 2_000,
                kind: ConnectionAuditEventKind::Opened,
                previous_state: None,
                connection: connection(
                    ConnectionTransport::Sctp,
                    ConnectionAddressFamily::Ipv4,
                    SocketAddr::from(([127, 0, 0, 1], 51_900)),
                    SocketAddr::from(([10, 20, 0, 8], 9899)),
                    ConnectionState::SynSent,
                ),
                state: ConnectionState::SynSent,
            },
        ];
        let history = SocketConnectionAuditHistory {
            observed_at_ms: Some(2_000),
            sampled_observations: 2,
            active_connections: 4,
            opened_total: 3,
            state_changed_total: 1,
            closed_total: 1,
            events,
        };
        let rows = connection_audit_rows(&history);
        assert_eq!(rows.len(), MAX_DISPLAYED_CONNECTION_AUDIT);
        assert_eq!(
            rows[0],
            "+ SCTP 127.0.0.1:51900 → 10.20.0.8:9899 · SYN_SENT"
        );
        assert_eq!(rows[1], "+ UDP6 [::1]:53535 → [::1]:53 · UNCONNECTED");
        assert_eq!(
            rows[2],
            "- TCP6 [::1]:51843 → [2001:db8::8]:443 · was ESTABLISHED"
        );
        assert_eq!(rows[3], "+ LOCAL /run/taskmanager.sock → — · LISTEN");
    });
}

#[test]
fn connection_audit_state_change_includes_both_sides() {
    with_language(Language::En, || {
        let event = ConnectionAuditEvent {
            sequence: 1,
            observed_at_ms: 2_000,
            kind: ConnectionAuditEventKind::StateChanged,
            previous_state: Some(ConnectionState::Established),
            connection: connection(
                ConnectionTransport::Tcp,
                ConnectionAddressFamily::Ipv4,
                SocketAddr::from(([127, 0, 0, 1], 51_842)),
                SocketAddr::from(([10, 20, 0, 8], 443)),
                ConnectionState::CloseWait,
            ),
            state: ConnectionState::CloseWait,
        };
        assert_eq!(
            connection_audit_event_text(&event),
            "~ TCP 127.0.0.1:51842 → 10.20.0.8:443 · ESTABLISHED → CLOSE_WAIT"
        );
        assert_ne!(t("proc_insights.connection_audit"), "");
    });
}
