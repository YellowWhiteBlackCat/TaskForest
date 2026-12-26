use super::*;
use std::net::SocketAddr;
use taskforest_core::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionState, ConnectionTransport,
    ProcessConnection,
};
use taskmanager_application::i18n::{Language, with_language};

fn connection(
    transport: ConnectionTransport,
    family: ConnectionAddressFamily,
    local: SocketAddr,
    remote: ConnectionEndpoint,
) -> ProcessConnection {
    ProcessConnection {
        transport,
        family,
        local: local.into(),
        remote,
        state: ConnectionState::Established,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    }
}

#[test]
fn malicious_connection_summary_counts_only_real_findings() {
    with_language(Language::En, || {
        assert_eq!(malicious_connection_summary(&[]), None);

        let clean = vec![connection(
            ConnectionTransport::Tcp,
            ConnectionAddressFamily::Ipv4,
            SocketAddr::from(([127, 0, 0, 1], 51_842)),
            SocketAddr::from(([10, 20, 0, 8], 443)).into(),
        )];
        assert_eq!(malicious_connection_summary(&clean), None);

        let suspicious = vec![
            connection(
                ConnectionTransport::Tcp,
                ConnectionAddressFamily::Ipv4,
                SocketAddr::from(([127, 0, 0, 1], 51_843)),
                SocketAddr::from(([10, 20, 0, 8], 4444)).into(),
            ),
            connection(
                ConnectionTransport::Udp,
                ConnectionAddressFamily::Ipv4,
                SocketAddr::from(([127, 0, 0, 1], 53_535)),
                ConnectionEndpoint::Unspecified,
            ),
        ];
        assert_eq!(
            malicious_connection_summary(&suspicious).as_deref(),
            Some("Connection threats: 2 · suspicious ports 1 · unspecified endpoints 1")
        );
    });
}
