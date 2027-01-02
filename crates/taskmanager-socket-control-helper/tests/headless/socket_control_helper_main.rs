use super::*;
use std::net::IpAddr;

fn valid_args() -> Vec<String> {
    vec![
        "42".to_owned(),
        "9000".to_owned(),
        "127.0.0.1".to_owned(),
        "40000".to_owned(),
        "10.0.0.5".to_owned(),
        "443".to_owned(),
        "established".to_owned(),
    ]
}

#[test]
fn parse_args_accepts_one_exact_tcp_target() {
    let parsed = parse_args(valid_args().into_iter()).expect("valid args");
    assert_eq!(parsed.pid, 42);
    assert_eq!(parsed.start_token, 9_000);
    assert_eq!(
        parsed.local,
        "127.0.0.1:40000".parse::<SocketAddr>().expect("local")
    );
    assert_eq!(
        parsed.remote,
        "10.0.0.5:443".parse::<SocketAddr>().expect("remote")
    );
    assert_eq!(parsed.state, ConnectionState::Established);
}

#[test]
fn parse_args_rejects_malformed_missing_extra_and_zero_values() {
    assert!(matches!(
        parse_args(valid_args().into_iter().take(6)),
        Err(HelperError::ArgError(_))
    ));
    let mut extra = valid_args();
    extra.push("--bulk".to_owned());
    assert!(matches!(
        parse_args(extra.into_iter()),
        Err(HelperError::ArgError(_))
    ));
    for (index, value) in [(0, "0"), (1, "0"), (3, "0"), (5, "0")] {
        let mut args = valid_args();
        args[index] = value.to_owned();
        assert!(
            matches!(parse_args(args.into_iter()), Err(HelperError::ArgError(_))),
            "index {index} value {value} must be rejected"
        );
    }
    let mut mixed = valid_args();
    mixed[4] = "::1".to_owned();
    assert!(matches!(
        parse_args(mixed.into_iter()),
        Err(HelperError::Rejected(_))
    ));
    let mut bad_state = valid_args();
    bad_state[6] = "time_wait".to_owned();
    assert!(matches!(
        parse_args(bad_state.into_iter()),
        Err(HelperError::ArgError(_))
    ));
}

#[test]
fn state_tokens_cover_only_disconnectable_tcp_states() {
    for (token, expected) in [
        ("established", ConnectionState::Established),
        ("syn_sent", ConnectionState::SynSent),
        ("syn_received", ConnectionState::SynReceived),
        ("fin_wait_1", ConnectionState::FinWait1),
        ("fin_wait_2", ConnectionState::FinWait2),
        ("close_wait", ConnectionState::CloseWait),
        ("last_ack", ConnectionState::LastAck),
        ("closing", ConnectionState::Closing),
    ] {
        assert_eq!(parse_state(Some(token.to_owned())), Ok(expected));
    }
    for token in ["listen", "closed", "time_wait", "unconnected", "unknown"] {
        assert!(matches!(
            parse_state(Some(token.to_owned())),
            Err(HelperError::ArgError(_))
        ));
    }
}

#[test]
fn build_command_freezes_exact_target_confirmation_and_audit() {
    let parsed = parse_args(valid_args().into_iter()).expect("valid args");
    let command = build_command(parsed).expect("command");
    assert_eq!(command.target.process.pid(), 42);
    assert_eq!(command.target.process.start_token(), 9_000);
    assert_eq!(command.target.connection.local, parsed.local);
    assert_eq!(command.target.connection.remote, parsed.remote);
    assert!(command.confirmation.confirmed);
    assert_eq!(command.confirmation.target, command.target);
    assert!(!command.audit.request_id.trim().is_empty());
    assert!(!command.audit.requested_by.trim().is_empty());
    assert_eq!(command.observed_state, ConnectionState::Established);
}

#[test]
fn failure_kinds_map_to_typed_helper_contract_kinds() {
    for (kind, expected) in [
        (FailureKind::IdentityChanged, "identity_changed"),
        (FailureKind::PermissionDenied, "permission_denied"),
        (FailureKind::RequiresEscalation, "permission_denied"),
        (FailureKind::Unsupported, "unsupported"),
        (FailureKind::Rejected, "rejected"),
        (FailureKind::TimedOut, "unavailable"),
        (FailureKind::TemporarilyUnavailable, "unavailable"),
        (FailureKind::MissingDependency, "unavailable"),
        (FailureKind::ProviderFault, "operation_failed"),
    ] {
        assert_eq!(map_failure(kind).kind(), expected);
    }
}

#[test]
fn error_contracts_keep_distinct_exit_meanings() {
    let errors = [
        HelperError::ArgError("a".to_owned()),
        HelperError::IdentityChanged("b".to_owned()),
        HelperError::PermissionDenied("c".to_owned()),
        HelperError::Unsupported("d".to_owned()),
        HelperError::Rejected("e".to_owned()),
        HelperError::Unavailable("f".to_owned()),
        HelperError::OperationFailed("g".to_owned()),
    ];
    let codes: std::collections::HashSet<_> = errors.iter().map(HelperError::exit_code).collect();
    assert_eq!(codes.len(), errors.len());
    assert_eq!(
        HelperError::PermissionDenied("x".to_owned()).kind(),
        "permission_denied"
    );
}

#[test]
fn ip_parser_accepts_v4_and_v6() {
    assert_eq!(
        parse_ip(Some("127.0.0.1".to_owned()), "ip"),
        Ok("127.0.0.1".parse::<IpAddr>().expect("v4"))
    );
    assert_eq!(
        parse_ip(Some("::1".to_owned()), "ip"),
        Ok("::1".parse::<IpAddr>().expect("v6"))
    );
    assert!(matches!(
        parse_ip(Some("not-an-ip".to_owned()), "ip"),
        Err(HelperError::ArgError(_))
    ));
}
