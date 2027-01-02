use super::*;
use taskforest_core::{
    DisconnectAudit, DisconnectConfirmation, ProcessLiveKey, TcpConnectionTuple,
    TcpDisconnectTarget,
};

#[test]
fn build_request_encodes_header_and_inet_diag_req_v2() {
    let mut sockid = [0u8; INET_DIAG_SOCKID_LEN];
    sockid[0] = 0x1f;
    sockid[1] = 0x90;
    let request = build_request(
        SOCK_DESTROY,
        NLM_F_REQUEST | NLM_F_ACK,
        DESTROY_SEQUENCE,
        AF_INET6,
        0,
        Some(&sockid),
    );
    assert_eq!(request.len(), 72);
    assert_eq!(
        u32::from_ne_bytes([request[0], request[1], request[2], request[3]]),
        72
    );
    assert_eq!(u16::from_ne_bytes([request[4], request[5]]), SOCK_DESTROY);
    assert_eq!(
        u16::from_ne_bytes([request[6], request[7]]),
        NLM_F_REQUEST | NLM_F_ACK
    );
    assert_eq!(
        u32::from_ne_bytes([request[8], request[9], request[10], request[11]]),
        DESTROY_SEQUENCE
    );
    assert_eq!(request[16], AF_INET6);
    assert_eq!(request[17], IPPROTO_TCP);
    assert_eq!(&request[24..24 + INET_DIAG_SOCKID_LEN], &sockid);
}

#[test]
fn diag_message_parses_ipv4_tuple_and_socket_id() {
    let local: SocketAddr = "127.0.0.1:40000".parse().expect("addr");
    let remote: SocketAddr = "10.0.0.5:443".parse().expect("addr");
    let mut payload = vec![0u8; INET_DIAG_MSG_LEN];
    payload[0] = AF_INET;
    payload[1] = 1; // ESTABLISHED
    payload[4..6].copy_from_slice(&40000u16.to_be_bytes());
    payload[6..8].copy_from_slice(&443u16.to_be_bytes());
    payload[8..12].copy_from_slice(&[127, 0, 0, 1]);
    payload[24..28].copy_from_slice(&[10, 0, 0, 5]);
    let cookie0 = 0x1111_2222u32.to_ne_bytes();
    let cookie1 = 0x3333_4444u32.to_ne_bytes();
    payload[44..48].copy_from_slice(&cookie0);
    payload[48..52].copy_from_slice(&cookie1);
    payload[68..72].copy_from_slice(&777u32.to_ne_bytes());

    let parsed = parse_diag_message(&payload, AF_INET, TcpConnectionTuple::new(local, remote))
        .expect("parse")
        .expect("match");
    assert_eq!(parsed.state, ConnectionState::Established);
    assert_eq!(parsed.inode, 777);
    let mut expected_cookie = [0u8; 8];
    expected_cookie[0..4].copy_from_slice(&cookie0);
    expected_cookie[4..8].copy_from_slice(&cookie1);
    assert_eq!(&parsed.sockid[40..48], &expected_cookie);
}

#[test]
fn diag_message_parses_ipv6_tuple_and_ignores_other_tuples() {
    let local: SocketAddr = "[::1]:50000".parse().expect("addr");
    let remote: SocketAddr = "[2001:db8::1]:8443".parse().expect("addr");
    let mut payload = vec![0u8; INET_DIAG_MSG_LEN];
    payload[0] = AF_INET6;
    payload[1] = 8; // CLOSE_WAIT
    payload[4..6].copy_from_slice(&50000u16.to_be_bytes());
    payload[6..8].copy_from_slice(&8443u16.to_be_bytes());
    let local_v6 = match local.ip() {
        IpAddr::V6(ip) => ip.octets(),
        IpAddr::V4(_) => unreachable!(),
    };
    let remote_v6 = match remote.ip() {
        IpAddr::V6(ip) => ip.octets(),
        IpAddr::V4(_) => unreachable!(),
    };
    payload[8..24].copy_from_slice(&local_v6);
    payload[24..40].copy_from_slice(&remote_v6);
    payload[68..72].copy_from_slice(&55u32.to_ne_bytes());

    let parsed = parse_diag_message(&payload, AF_INET6, TcpConnectionTuple::new(local, remote))
        .expect("parse")
        .expect("match");
    assert_eq!(parsed.state, ConnectionState::CloseWait);
    assert_eq!(parsed.inode, 55);

    let other_local: SocketAddr = "[::1]:50001".parse().expect("addr");
    let miss = parse_diag_message(
        &payload,
        AF_INET6,
        TcpConnectionTuple::new(other_local, remote),
    )
    .expect("parse");
    assert!(miss.is_none());
}

#[test]
fn diag_state_mapping_matches_kernel_tcp_states() {
    let expected = [
        (1, ConnectionState::Established),
        (2, ConnectionState::SynSent),
        (3, ConnectionState::SynReceived),
        (4, ConnectionState::FinWait1),
        (5, ConnectionState::FinWait2),
        (6, ConnectionState::TimeWait),
        (7, ConnectionState::Closed),
        (8, ConnectionState::CloseWait),
        (9, ConnectionState::LastAck),
        (10, ConnectionState::Listen),
        (11, ConnectionState::Closing),
        (99, ConnectionState::Unknown),
    ];
    for (raw, state) in expected {
        assert_eq!(tcp_state_from_diag(raw), state);
    }
}

#[test]
fn errno_mapping_is_typed_and_fail_closed() {
    assert_eq!(map_errno(-1), FailureKind::PermissionDenied);
    assert_eq!(map_errno(-13), FailureKind::PermissionDenied);
    assert_eq!(map_errno(-2), FailureKind::IdentityChanged);
    assert_eq!(map_errno(-95), FailureKind::Unsupported);
    assert_eq!(map_errno(-22), FailureKind::Rejected);
    assert_eq!(map_errno(-105), FailureKind::TemporarilyUnavailable);
    assert_eq!(map_errno(-9999), FailureKind::ProviderFault);
    assert_eq!(map_query_errno(-2), FailureKind::Unsupported);
    assert_eq!(map_query_errno(-1), FailureKind::PermissionDenied);
}

#[test]
fn malformed_diag_message_is_provider_fault() {
    let tuple = TcpConnectionTuple::new(
        "127.0.0.1:1".parse().expect("addr"),
        "127.0.0.1:2".parse().expect("addr"),
    );
    assert_eq!(
        parse_diag_message(&[0u8; 10], AF_INET, tuple),
        Err(FailureKind::ProviderFault)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn live_loopback_connection_revalidates_exact_identity_and_typed_destroy() {
    use std::net::{TcpListener, TcpStream};
    use std::os::unix::fs::MetadataExt;
    use std::process;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind listener");
    let listener_addr = listener.local_addr().expect("listener addr");
    let client = TcpStream::connect(listener_addr).expect("connect");
    let (_server, _) = listener.accept().expect("accept");
    let local = client.local_addr().expect("client local");
    let remote = client.peer_addr().expect("client peer");
    assert_eq!(remote, listener_addr);

    let stat = fs::read_to_string(format!("/proc/{}/stat", process::id())).expect("self stat");
    let token = parse_proc_stat_start_token(&stat).expect("self start token");
    let process_key = ProcessLiveKey::new(process::id(), token).expect("self key");
    let tuple = TcpConnectionTuple::new(local, remote);
    let target = TcpDisconnectTarget::new(process_key, tuple);
    let command = TcpDisconnectCommand {
        target: target.clone(),
        observed_state: ConnectionState::Established,
        confirmation: DisconnectConfirmation {
            confirmed: true,
            target,
        },
        audit: DisconnectAudit {
            request_id: "live-revalidate".to_owned(),
            requested_by: "test".to_owned(),
            requested_at_ms: 1,
            reason: None,
        },
    };

    let live = verify_live_target(&command).expect("live target revalidates");
    assert_eq!(live.state, ConnectionState::Established);
    assert_ne!(live.inode, 0);
    let owned = read_owned_socket_inodes(process::id()).expect("owned inodes");
    assert!(owned.contains(&live.inode));

    let mut wrong_state = command.clone();
    wrong_state.observed_state = ConnectionState::TimeWait;
    assert_eq!(
        verify_live_target(&wrong_state),
        Err(FailureKind::IdentityChanged)
    );

    let mut wrong_token = command.clone();
    let other_key = ProcessLiveKey::new(process::id(), token.saturating_add(1)).expect("key");
    wrong_token.target.process = other_key;
    wrong_token.confirmation.target.process = other_key;
    assert_eq!(
        verify_live_target(&wrong_token),
        Err(FailureKind::IdentityChanged)
    );

    let wrong_tuple = TcpDisconnectCommand {
        target: TcpDisconnectTarget::new(
            process_key,
            TcpConnectionTuple::new(local, "127.0.0.1:1".parse().expect("addr")),
        ),
        observed_state: ConnectionState::Established,
        confirmation: DisconnectConfirmation {
            confirmed: true,
            target: TcpDisconnectTarget::new(
                process_key,
                TcpConnectionTuple::new(local, "127.0.0.1:1".parse().expect("addr")),
            ),
        },
        audit: command.audit.clone(),
    };
    assert_eq!(
        verify_live_target(&wrong_tuple),
        Err(FailureKind::IdentityChanged)
    );

    let root = fs::metadata("/proc/self").expect("proc self").uid() == 0;
    match disconnect_tcp(&command) {
        Ok(()) => assert!(root, "unprivileged SOCK_DESTROY must not report success"),
        Err(FailureKind::PermissionDenied) => {
            assert!(!root, "root SOCK_DESTROY must not report permission denied")
        }
        other => panic!("unexpected typed outcome: {other:?}"),
    }
}
