use super::*;
use std::sync::Mutex;

struct FixedProcess {
    output: Mutex<Option<io::Result<HelperOutput>>>,
    seen: Mutex<Vec<String>>,
}

impl FixedProcess {
    fn output(status_code: Option<i32>, stdout: &str) -> Self {
        Self {
            output: Mutex::new(Some(Ok(HelperOutput {
                status_code,
                stdout: stdout.as_bytes().to_vec(),
            }))),
            seen: Mutex::new(Vec::new()),
        }
    }
}

impl SocketControlProcess for FixedProcess {
    fn run(&self, target: &SocketDisconnectHelperTarget) -> io::Result<HelperOutput> {
        self.seen.lock().expect("seen mutex").push(format!(
            "{}:{}:{}:{}:{}:{}",
            target.pid(),
            target.start_token(),
            target.local(),
            target.remote(),
            target.observed_state().argument(),
            target.arguments().join("|")
        ));
        self.output
            .lock()
            .expect("output mutex")
            .take()
            .unwrap_or_else(|| Err(io::Error::other("fixed process exhausted")))
    }
}

fn target() -> SocketDisconnectHelperTarget {
    SocketDisconnectHelperTarget::new(
        42,
        9_000,
        "127.0.0.1:40000".parse().expect("local"),
        "10.0.0.5:443".parse().expect("remote"),
        SocketControlConnectionState::Established,
    )
    .expect("valid target")
}

#[test]
fn target_rejects_zero_identity_and_mixed_family() {
    assert!(
        SocketDisconnectHelperTarget::new(
            0,
            9_000,
            "127.0.0.1:1".parse().expect("local"),
            "127.0.0.1:2".parse().expect("remote"),
            SocketControlConnectionState::Established,
        )
        .is_none()
    );
    assert!(
        SocketDisconnectHelperTarget::new(
            42,
            0,
            "127.0.0.1:1".parse().expect("local"),
            "127.0.0.1:2".parse().expect("remote"),
            SocketControlConnectionState::Established,
        )
        .is_none()
    );
    assert!(
        SocketDisconnectHelperTarget::new(
            42,
            9_000,
            "127.0.0.1:1".parse().expect("local"),
            "[::1]:2".parse().expect("remote"),
            SocketControlConnectionState::Established,
        )
        .is_none()
    );
}

#[test]
fn arguments_are_fixed_fields_without_shell_expansion() {
    assert_eq!(
        target().arguments(),
        [
            "42".to_owned(),
            "9000".to_owned(),
            "127.0.0.1".to_owned(),
            "40000".to_owned(),
            "10.0.0.5".to_owned(),
            "443".to_owned(),
            "established".to_owned(),
        ]
    );
    assert_eq!(
        SocketControlConnectionState::FinWait1.argument(),
        "fin_wait_1"
    );
    assert_eq!(SocketControlConnectionState::Closing.argument(), "closing");
}

#[test]
fn applied_contract_maps_to_success_and_preserves_target_call() {
    let process = FixedProcess::output(
        Some(0),
        r#"{"schema":1,"status":"applied","operation":"disconnect-tcp"}"#,
    );
    assert_eq!(
        invoke_socket_control_with(&process, &target()),
        SocketControlEscalationOutcome::Applied
    );
    let seen = process.seen.lock().expect("seen mutex");
    assert_eq!(seen.len(), 1);
    assert!(seen[0].starts_with("42:9000:127.0.0.1:40000:10.0.0.5:443:established:"));
}

#[test]
fn typed_helper_failures_map_to_typed_outcomes() {
    for (kind_token, expected) in [
        (
            "identity_changed",
            SocketControlHelperFailure::IdentityChanged,
        ),
        (
            "permission_denied",
            SocketControlHelperFailure::PermissionDenied,
        ),
        ("unsupported", SocketControlHelperFailure::Unsupported),
        ("rejected", SocketControlHelperFailure::Rejected),
        ("unavailable", SocketControlHelperFailure::Unavailable),
        (
            "operation_failed",
            SocketControlHelperFailure::OperationFailed,
        ),
    ] {
        let process = FixedProcess::output(
            Some(2),
            &format!(
                r#"{{"schema":1,"status":"error","kind":"{kind_token}","detail":"typed detail"}}"#
            ),
        );
        assert_eq!(
            invoke_socket_control_with(&process, &target()),
            SocketControlEscalationOutcome::Failed {
                kind: expected,
                detail: "typed detail".to_owned(),
            }
        );
    }
}

#[test]
fn malformed_or_wrong_operation_contract_is_not_contract() {
    assert_eq!(parse_output("not json"), ParsedOutput::NotContract);
    assert_eq!(
        parse_output(r#"{"schema":1,"status":"applied","operation":"kill"}"#),
        ParsedOutput::NotContract
    );
    assert_eq!(
        parse_output(r#"{"schema":2,"status":"applied","operation":"disconnect-tcp"}"#),
        ParsedOutput::NotContract
    );
    assert_eq!(
        parse_output(r#"{"schema":1,"status":"error","kind":"other","detail":"x"}"#),
        ParsedOutput::NotContract
    );
    assert_eq!(
        parse_output(r#"{"schema":1,"status":"error","kind":"rejected"}"#),
        ParsedOutput::NotContract
    );
}

#[test]
fn helper_absence_stays_distinct_from_denial() {
    struct FailingProcess;
    impl SocketControlProcess for FailingProcess {
        fn run(&self, _target: &SocketDisconnectHelperTarget) -> io::Result<HelperOutput> {
            Err(io::Error::new(io::ErrorKind::NotFound, "helper missing"))
        }
    }
    assert_eq!(
        invoke_socket_control_with(&FailingProcess, &target()),
        SocketControlEscalationOutcome::Unavailable {
            reason: EscalationDenialReason::HelperUnavailable,
            detail: "could not spawn the pkexec socket-control helper: helper missing".to_owned(),
        }
    );
}

#[cfg(not(target_os = "linux"))]
#[test]
fn non_linux_escalation_fails_closed_unsupported() {
    assert_eq!(
        invoke_socket_control(&target()),
        SocketControlEscalationOutcome::Unavailable {
            reason: EscalationDenialReason::Unsupported,
            detail: "controlled TCP disconnect escalation is unsupported on this platform"
                .to_owned(),
        }
    );
}
