//! Behavior tests for the shared port-browser presentation (DIAG-0904).

use taskforest_core::core::process::container::{ContainerMetadata, ContainerRuntime};
use taskforest_core::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionState, ConnectionTransport, DeviceState,
    HostListenerInventory, PortBrowserSnapshot, ProcessConnection, ProcessIdentity,
    ProcessNetworkSnapshot, ProcessSocketInventory, ProviderId, ServiceId,
    SocketServiceAttribution,
};
use taskmanager_application::i18n::Language;
use taskmanager_application::i18n::set_language;
use taskmanager_application::parity_workbench::ParityCapability;

use super::*;

fn set_english() {
    set_language(Language::En);
}

fn connection(
    local: ([u8; 4], u16),
    remote: ([u8; 4], u16),
    state: ConnectionState,
) -> ProcessConnection {
    ProcessConnection {
        transport: ConnectionTransport::Tcp,
        family: ConnectionAddressFamily::Ipv4,
        local: std::net::SocketAddr::from((local.0, local.1)).into(),
        remote: std::net::SocketAddr::from((remote.0, remote.1)).into(),
        state,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    }
}

fn snapshot() -> PortBrowserSnapshot {
    PortBrowserSnapshot {
        observed_at_ms: Some(1_000),
        processes: vec![ProcessSocketInventory {
            identity: ProcessIdentity {
                pid: 100,
                start_token: 7_000,
            },
            process_name: Some("web".into()),
            service: None,
            container: None,
            network: ProcessNetworkSnapshot {
                state: DeviceState::healthy(1_000),
                connections: vec![
                    connection(
                        ([0, 0, 0, 0], 8_080),
                        ([0, 0, 0, 0], 0),
                        ConnectionState::Listen,
                    ),
                    connection(
                        ([127, 0, 0, 1], 40_000),
                        ([198, 51, 100, 10], 443),
                        ConnectionState::Established,
                    ),
                ],
                ..ProcessNetworkSnapshot::default()
            },
        }],
        host_listeners: Some(HostListenerInventory {
            state: DeviceState::healthy(1_000),
            listeners: Vec::new(),
        }),
    }
}

#[test]
fn query_presentation_renders_rows_and_confirms_no_match_only_when_complete() {
    set_english();
    let mut snapshot = snapshot();
    snapshot.processes[0].service = Some(SocketServiceAttribution::named(
        ServiceId::from("web.service"),
        "web-svc",
    ));
    snapshot.processes[0].container =
        Some(ContainerMetadata::new(ContainerRuntime::Docker, "abc123").with_name("web-container"));
    snapshot.processes[0].network.connections[1].send_queue_bytes = Some(120);
    snapshot.processes[0].network.connections[1].recv_queue_bytes = Some(64);
    let matched = snapshot.lookup_by_port(8_080, 16);
    let presentation = port_browser_presentation(&matched);
    assert_eq!(presentation.rows.len(), 1);
    assert!(presentation.rows[0].contains("TCP LISTEN"));
    assert!(presentation.rows[0].contains("PID 100"));
    assert!(presentation.rows[0].contains("web"));
    assert!(presentation.rows[0].contains("service web-svc"));
    assert!(presentation.rows[0].contains("container web-container"));
    assert!(!presentation.no_match);
    assert!(presentation.failures.is_empty());

    let established = snapshot.lookup_by_port(443, 16);
    let presentation = port_browser_presentation(&established);
    assert_eq!(presentation.rows.len(), 1);
    assert!(presentation.rows[0].contains("tx 120 B / rx 64 B"));

    let empty = snapshot.lookup_by_port(9_999, 16);
    let presentation = port_browser_presentation(&empty);
    assert!(presentation.no_match);
    assert!(presentation.rows.is_empty());
}

#[test]
fn partial_snapshot_never_claims_no_match_or_observed_parity_source() {
    set_english();
    let mut snapshot = snapshot();
    snapshot.processes[0].network.state = DeviceState {
        status: taskforest_core::DeviceStatus::PermissionDenied,
        last_success_ms: None,
    };
    let result = snapshot.lookup_by_port(9_999, 16);
    let presentation = port_browser_presentation(&result);
    assert!(!presentation.no_match);
    assert_eq!(presentation.failures.len(), 1);
    assert!(presentation.summary.contains("Partial"));
    let projection =
        port_browser_parity_projection(&snapshot, Some(&ProviderId::borrowed("test.provider")));
    assert_eq!(
        projection.capability,
        ParityCapability::PortConnectionBrowser
    );
    assert!(!projection.is_observed());
    assert!(projection.source.is_none());
}

#[test]
fn topology_presentation_surfaces_duplicate_listener_conflicts() {
    set_english();
    let mut snapshot = snapshot();
    snapshot.host_listeners = Some(HostListenerInventory {
        state: DeviceState::healthy(1_000),
        listeners: vec![taskforest_core::core::metrics::ListeningSocket {
            transport: ConnectionTransport::Tcp,
            family: ConnectionAddressFamily::Ipv4,
            local: ConnectionEndpoint::Ip("0.0.0.0:8080".parse().expect("socket address")),
            pid: Some(200),
            process_name: Some("other".into()),
        }],
    });
    let topology = snapshot.listener_topology(16);
    assert_eq!(topology.total_listeners, 2);
    assert_eq!(topology.total_conflicts, 1);
    let presentation = port_browser_topology_presentation(&topology);
    assert_eq!(presentation.rows.len(), 3);
    assert!(presentation.rows[2].contains("Duplicate endpoint"));
    assert!(presentation.summary.contains("2 listeners"));
    assert!(!presentation.no_match);
    let projection =
        port_browser_parity_projection(&snapshot, Some(&ProviderId::borrowed("test.provider")));
    assert!(projection.is_observed());
    assert!(projection.source.is_some());
}
