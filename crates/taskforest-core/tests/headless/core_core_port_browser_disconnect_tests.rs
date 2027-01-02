//! Controlled TCP disconnect validation and model serde behavior tests.

use super::fixtures::*;
use super::*;
use crate::core::device_state::{DeviceState, DeviceStatus};
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::process_telemetry::{ConnectionState, ConnectionTransport};

#[test]
fn disconnect_request_validates_exactly_and_fails_closed() {
    let (snapshot, key, tuple) = disconnect_fixture();
    let valid = request(key, tuple);

    for platform in [DisconnectPlatform::Linux, DisconnectPlatform::Windows] {
        assert_eq!(
            tcp_disconnect_platform_support(platform),
            DisconnectPlatformSupport::Supported
        );
        let command = snapshot
            .validate_tcp_disconnect(&valid, platform)
            .expect("valid request on supported platform");
        assert_eq!(command.target, valid.target);
        assert_eq!(command.observed_state, ConnectionState::Established);
        assert_eq!(command.confirmation, valid.confirmation);
        assert_eq!(command.audit, valid.audit);
    }
    assert_eq!(
        tcp_disconnect_platform_support(DisconnectPlatform::MacOs),
        DisconnectPlatformSupport::Unsupported
    );
    assert_eq!(
        snapshot.validate_tcp_disconnect(&valid, DisconnectPlatform::MacOs),
        Err(DisconnectValidationError::PlatformUnsupported {
            platform: DisconnectPlatform::MacOs
        })
    );

    let mut unconfirmed = valid.clone();
    unconfirmed.confirmation.confirmed = false;
    assert_eq!(
        snapshot.validate_tcp_disconnect(&unconfirmed, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::ConfirmationRequired)
    );

    let mut mismatched_confirmation = valid.clone();
    mismatched_confirmation
        .confirmation
        .target
        .connection
        .remote = "198.51.100.10:8443".parse().expect("valid socket");
    assert_eq!(
        snapshot.validate_tcp_disconnect(&mismatched_confirmation, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::ConfirmationTargetMismatch)
    );

    let mut empty_id = valid.clone();
    empty_id.audit.request_id = "   ".into();
    assert_eq!(
        snapshot.validate_tcp_disconnect(&empty_id, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::InvalidAuditField {
            field: DisconnectAuditField::RequestId
        })
    );

    let mut missing_actor = valid.clone();
    missing_actor.audit.requested_by = String::new();
    assert_eq!(
        snapshot.validate_tcp_disconnect(&missing_actor, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::InvalidAuditField {
            field: DisconnectAuditField::RequestedBy
        })
    );

    let mut long_reason = valid.clone();
    long_reason.audit.reason = Some("x".repeat(MAX_DISCONNECT_AUDIT_TEXT_CHARS + 1));
    assert_eq!(
        snapshot.validate_tcp_disconnect(&long_reason, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::InvalidAuditField {
            field: DisconnectAuditField::Reason
        })
    );

    let mut empty_reason = valid.clone();
    empty_reason.audit.reason = Some(" ".into());
    assert_eq!(
        snapshot.validate_tcp_disconnect(&empty_reason, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::InvalidAuditField {
            field: DisconnectAuditField::Reason
        })
    );

    let invalid_tuple_cases = [
        (
            TcpConnectionTuple::new(
                "0.0.0.0:45678".parse().expect("socket"),
                "198.51.100.10:443".parse().expect("socket"),
            ),
            ConnectionTupleIssue::UnspecifiedAddress,
        ),
        (
            TcpConnectionTuple::new(
                "10.0.0.2:0".parse().expect("socket"),
                "198.51.100.10:443".parse().expect("socket"),
            ),
            ConnectionTupleIssue::ZeroPort,
        ),
        (
            TcpConnectionTuple::new(
                "10.0.0.2:45678".parse().expect("socket"),
                "[2001:db8::1]:443".parse().expect("socket"),
            ),
            ConnectionTupleIssue::AddressFamilyMismatch,
        ),
    ];
    for (bad_tuple, issue) in invalid_tuple_cases {
        let bad_request = request(key, bad_tuple);
        assert_eq!(
            snapshot.validate_tcp_disconnect(&bad_request, DisconnectPlatform::Linux),
            Err(DisconnectValidationError::InvalidConnectionTuple { issue })
        );
    }

    let wrong_token = request(live_key(100, 9_999), tuple);
    assert_eq!(
        snapshot.validate_tcp_disconnect(&wrong_token, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::IdentityMismatch)
    );

    let mut duplicate_row = disconnect_fixture().0;
    let duplicate = duplicate_row.processes[0].network.connections[0].clone();
    duplicate_row.processes[0]
        .network
        .connections
        .push(duplicate);
    assert_eq!(
        duplicate_row.validate_tcp_disconnect(&valid, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::AmbiguousTarget)
    );

    let mut other_live_owner = disconnect_fixture().0;
    other_live_owner.processes.push(ProcessSocketInventory {
        identity: identity(200, 2_000),
        process_name: Some("other".into()),
        service: None,
        container: None,
        network: healthy_network(5_000, vec![other_owner_row(tuple)]),
    });
    assert_eq!(
        other_live_owner.validate_tcp_disconnect(&valid, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::AmbiguousTarget)
    );

    let mut stale_snapshot = disconnect_fixture().0;
    stale_snapshot.processes[0].network.state = DeviceState {
        status: DeviceStatus::Stale,
        last_success_ms: Some(4_000),
    };
    assert_eq!(
        stale_snapshot.validate_tcp_disconnect(&valid, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::SourceUnavailable {
            state: DiagnosticEvidenceState::MissingObservation
        })
    );

    let pid_only_snapshot = PortBrowserSnapshot {
        observed_at_ms: Some(5_000),
        processes: vec![ProcessSocketInventory {
            identity: identity(100, 0),
            process_name: Some("web".into()),
            service: None,
            container: None,
            network: healthy_network(5_000, vec![other_owner_row(tuple)]),
        }],
        host_listeners: None,
    };
    assert_eq!(
        pid_only_snapshot.validate_tcp_disconnect(&valid, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::IdentityUnverified)
    );

    let not_disconnectable = PortBrowserSnapshot {
        observed_at_ms: Some(5_000),
        processes: vec![ProcessSocketInventory {
            identity: identity(100, 1_000),
            process_name: Some("web".into()),
            service: None,
            container: None,
            network: healthy_network(
                5_000,
                vec![{
                    let mut row = other_owner_row(tuple);
                    row.state = ConnectionState::TimeWait;
                    row
                }],
            ),
        }],
        host_listeners: None,
    };
    assert_eq!(
        not_disconnectable.validate_tcp_disconnect(&valid, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::ConnectionNotDisconnectable {
            state: ConnectionState::TimeWait
        })
    );

    let udp_snapshot = PortBrowserSnapshot {
        observed_at_ms: Some(5_000),
        processes: vec![ProcessSocketInventory {
            identity: identity(100, 1_000),
            process_name: Some("web".into()),
            service: None,
            container: None,
            network: healthy_network(
                5_000,
                vec![{
                    let mut row = other_owner_row(tuple);
                    row.transport = ConnectionTransport::Udp;
                    row.state = ConnectionState::Unconnected;
                    row
                }],
            ),
        }],
        host_listeners: None,
    };
    assert_eq!(
        udp_snapshot.validate_tcp_disconnect(&valid, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::TargetNotFound)
    );

    let healthy_unrelated = PortBrowserSnapshot {
        observed_at_ms: Some(5_000),
        processes: vec![process_inventory(
            100,
            1_000,
            Some("web"),
            vec![tcp_v4(
                ([10, 0, 0, 2], 45_678),
                ([198, 51, 100, 10], 8_443),
                ConnectionState::Established,
            )],
        )],
        host_listeners: None,
    };
    assert_eq!(
        healthy_unrelated.validate_tcp_disconnect(&valid, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::TargetNotFound)
    );

    let partial_snapshot = PortBrowserSnapshot {
        observed_at_ms: Some(5_000),
        processes: vec![
            process_inventory(100, 1_000, Some("web"), Vec::new()),
            ProcessSocketInventory {
                identity: identity(300, 3_000),
                process_name: Some("denied".into()),
                service: None,
                container: None,
                network: failed_network(DeviceStatus::PermissionDenied, Some(4_000)),
            },
        ],
        host_listeners: None,
    };
    assert_eq!(
        partial_snapshot.validate_tcp_disconnect(&valid, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::SourceUnavailable {
            state: DiagnosticEvidenceState::PermissionDenied
        })
    );

    let unscanned = PortBrowserSnapshot::default();
    assert_eq!(
        unscanned.validate_tcp_disconnect(&valid, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::SourceUnavailable {
            state: DiagnosticEvidenceState::MissingObservation
        })
    );

    let reused_pid_snapshot = PortBrowserSnapshot {
        observed_at_ms: Some(5_000),
        processes: vec![process_inventory(
            100,
            2_000,
            Some("new-incarnation"),
            vec![other_owner_row(tuple)],
        )],
        host_listeners: None,
    };
    assert_eq!(
        reused_pid_snapshot.validate_tcp_disconnect(&valid, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::IdentityMismatch)
    );

    let mut stale_request = valid.clone();
    stale_request.audit.reason = None;
    assert!(
        snapshot
            .validate_tcp_disconnect(&stale_request, DisconnectPlatform::Linux)
            .is_ok()
    );

    for state in [
        ConnectionState::Established,
        ConnectionState::SynSent,
        ConnectionState::SynReceived,
        ConnectionState::FinWait1,
        ConnectionState::FinWait2,
        ConnectionState::CloseWait,
        ConnectionState::LastAck,
        ConnectionState::Closing,
    ] {
        assert!(tcp_state_is_disconnectable(state));
    }
    for state in [
        ConnectionState::Listen,
        ConnectionState::Closed,
        ConnectionState::TimeWait,
        ConnectionState::Unconnected,
        ConnectionState::Unknown,
    ] {
        assert!(!tcp_state_is_disconnectable(state));
    }
}

#[test]
fn browser_and_disconnect_models_roundtrip_serde() {
    let snapshot = sample_snapshot();
    let encoded_snapshot = serde_json::to_value(&snapshot).expect("snapshot serializes");
    let decoded_snapshot: PortBrowserSnapshot =
        serde_json::from_value(encoded_snapshot).expect("snapshot deserializes");
    assert_eq!(decoded_snapshot, snapshot);

    let result = snapshot.lookup_by_port(8_080, 10);
    let encoded_result = serde_json::to_value(&result).expect("result serializes");
    assert_eq!(encoded_result["availability"], "complete");
    assert_eq!(encoded_result["evidence"], "observed");
    let decoded_result: PortQueryResult =
        serde_json::from_value(encoded_result).expect("result deserializes");
    assert_eq!(decoded_result, result);

    let (disconnect_snapshot, key, tuple) = disconnect_fixture();
    let request = request(key, tuple);
    let encoded_request = serde_json::to_value(&request).expect("request serializes");
    let decoded_request: TcpDisconnectRequest =
        serde_json::from_value(encoded_request).expect("request deserializes");
    assert_eq!(decoded_request, request);

    let command = disconnect_snapshot
        .validate_tcp_disconnect(&request, DisconnectPlatform::Linux)
        .expect("request validates");
    let encoded_command = serde_json::to_value(&command).expect("command serializes");
    let decoded_command: TcpDisconnectCommand =
        serde_json::from_value(encoded_command).expect("command deserializes");
    assert_eq!(decoded_command, command);

    let error = disconnect_snapshot
        .validate_tcp_disconnect(&request, DisconnectPlatform::MacOs)
        .expect_err("macos is unsupported");
    let encoded_error = serde_json::to_value(&error).expect("error serializes");
    assert_eq!(encoded_error["reason"], "platform_unsupported");
    let decoded_error: DisconnectValidationError =
        serde_json::from_value(encoded_error).expect("error deserializes");
    assert_eq!(decoded_error, error);
}

#[test]
fn observed_exact_target_validates_with_unrelated_unreadable_source() {
    let (mut snapshot, key, tuple) = disconnect_fixture();
    snapshot.processes.push(ProcessSocketInventory {
        identity: identity(300, 3_000),
        process_name: Some("denied".into()),
        service: None,
        container: None,
        network: failed_network(DeviceStatus::PermissionDenied, Some(4_000)),
    });
    let command = snapshot
        .validate_tcp_disconnect(&request(key, tuple), DisconnectPlatform::Linux)
        .expect("observed exact target stays actionable beside an unrelated unreadable source");
    assert_eq!(command.target.process, key);
    assert_eq!(command.observed_state, ConnectionState::Established);
}
