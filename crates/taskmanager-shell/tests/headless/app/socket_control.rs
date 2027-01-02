//! Controlled TCP disconnect shell gate: validation, explicit confirmation,
//! frozen-effect emission and target-bound outcome correlation.

use super::super::*;
use taskforest_contract::EventSequence;
use taskforest_core::core::port_browser::{
    HostListenerInventory, PortBrowserSnapshot, ProcessSocketInventory, TcpConnectionTuple,
    TcpDisconnectTarget,
};
use taskforest_core::{
    ConnectionAddressFamily, ConnectionState, ConnectionTransport, DeviceState, ProcessConnection,
    ProcessIdentity, ProcessNetworkSnapshot,
};
use taskforest_core::{DisconnectPlatform, DisconnectValidationError};
use taskmanager_application::{
    CorrelatedSocketControlEvent, PlatformEventBatch, PlatformEventContext, SocketControlEvent,
    SocketControlOutcome,
};

fn snapshot() -> PortBrowserSnapshot {
    let connection = |local: &str, remote: &str, state| ProcessConnection {
        transport: ConnectionTransport::Tcp,
        family: ConnectionAddressFamily::Ipv4,
        local: local.parse::<std::net::SocketAddr>().expect("local").into(),
        remote: remote
            .parse::<std::net::SocketAddr>()
            .expect("remote")
            .into(),
        state,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    };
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
                connections: vec![connection(
                    "127.0.0.1:40000",
                    "198.51.100.10:443",
                    ConnectionState::Established,
                )],
                ..ProcessNetworkSnapshot::default()
            },
        }],
        host_listeners: Some(HostListenerInventory {
            state: DeviceState::healthy(1_000),
            listeners: Vec::new(),
        }),
    }
}

fn target() -> TcpDisconnectTarget {
    TcpDisconnectTarget::new(
        ProcessLiveKey::new(100, 7_000).expect("live key"),
        TcpConnectionTuple::new(
            "127.0.0.1:40000".parse().expect("local"),
            "198.51.100.10:443".parse().expect("remote"),
        ),
    )
}

#[test]
fn unvalidated_target_rejects_without_arming_a_gate() {
    let mut app = crate::demo_app();
    app.data.socket_inventory = Some(snapshot());
    let missing = TcpDisconnectTarget::new(
        ProcessLiveKey::new(999, 1).expect("live key"),
        TcpConnectionTuple::new(
            "127.0.0.1:40000".parse().expect("local"),
            "198.51.100.10:443".parse().expect("remote"),
        ),
    );
    assert_eq!(
        app.request_socket_disconnect(missing, DisconnectPlatform::Linux),
        Err(DisconnectValidationError::IdentityMismatch)
    );
    assert!(app.pending_socket_disconnect().is_none());
    assert!(app.data.socket_control_requests.pending().is_none());
}

#[test]
fn armed_socket_disconnect_gate_confirms_and_dismisses_through_handle_local_char() {
    let mut app = crate::demo_app();
    app.data.socket_inventory = Some(snapshot());
    assert_eq!(
        app.request_socket_disconnect(target(), DisconnectPlatform::Linux),
        Ok(())
    );
    let armed = app
        .pending_socket_disconnect()
        .expect("socket disconnect confirmation")
        .clone();
    assert_eq!(armed.command.target, target());
    assert_eq!(armed.command.observed_state, ConnectionState::Established);

    app.handle_local_char('q', Modifiers::NONE);
    assert!(!app.should_quit(), "an armed gate swallows plain bindings");
    assert_eq!(
        app.handle_local_char('n', Modifiers::NONE),
        InputDispatch::Consumed
    );
    assert!(app.pending_socket_disconnect().is_none());
    assert!(app.data.socket_control_requests.pending().is_none());

    assert_eq!(
        app.request_socket_disconnect(target(), DisconnectPlatform::Linux),
        Ok(())
    );
    let InputDispatch::Effect(effect) = app.handle_local_char('y', Modifiers::NONE) else {
        panic!("the socket disconnect gate must emit the SocketControl effect on 'y'");
    };
    let PlatformEffect::SocketControl(request) = *effect else {
        panic!("the socket disconnect gate emitted the wrong platform effect");
    };
    assert_eq!(request.command.target, target());
    assert!(request.command.confirmation.confirmed);
    assert_eq!(request.command.confirmation.target, target());
    assert!(app.pending_socket_disconnect().is_none());

    // Outcome correlation is bound to the exact frozen target: a mismatched
    // target must be ignored, while the matching one becomes the receipt.
    let wrong = TcpDisconnectTarget::new(
        ProcessLiveKey::new(100, 7_001).expect("live key"),
        target().connection,
    );
    let context = |sequence| PlatformEventContext {
        request_id: RequestId::new(1).expect("request id"),
        capability: CapabilityId::NETWORK_SOCKET_CONTROL,
        provider: None,
        sequence: EventSequence::new(sequence),
        observed_at_ms: 2_000,
    };
    let mut wrong_batch = PlatformEventBatch::default();
    wrong_batch
        .socket_control_events
        .push(CorrelatedSocketControlEvent::new(
            context(1),
            SocketControlEvent::Completed(SocketControlOutcome {
                request_id: request.request_id,
                target: wrong,
                result: Ok(()),
            }),
        ));
    let _ = app.apply_platform_batch(wrong_batch);
    assert!(app.data.socket_control_feedback.is_none());
    assert!(app.data.socket_control_requests.pending().is_some());

    let mut matching_batch = PlatformEventBatch::default();
    matching_batch
        .socket_control_events
        .push(CorrelatedSocketControlEvent::new(
            context(2),
            SocketControlEvent::Completed(SocketControlOutcome {
                request_id: request.request_id,
                target: target(),
                result: Ok(()),
            }),
        ));
    let _ = app.apply_platform_batch(matching_batch);
    let feedback = app
        .data
        .socket_control_feedback
        .as_ref()
        .expect("matching outcome becomes the receipt");
    assert_eq!(feedback.request_id, request.request_id);
    assert_eq!(feedback.target, target());
    assert_eq!(feedback.result, Ok(()));
    assert!(app.data.socket_control_requests.pending().is_none());
}
