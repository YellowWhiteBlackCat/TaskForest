//! `taskmanager-socket-control-helper` — one controlled TCP disconnect per
//! polkit/pkexec authorization.
//!
//! The main application remains unprivileged. When a user-confirmed TCP
//! disconnect receives a kernel permission denial on the direct path, the
//! Linux provider may invoke this helper through the feature-specific polkit
//! action. The helper accepts only the exact process identity (PID +
//! provider-native `/proc/<pid>/stat` start token), the TCP four-tuple
//! endpoints, and the confirmed connection state. It revalidates the live
//! target through the shared `taskmanager-socket-control` authority
//! (identity, socket ownership, kernel `sock_diag` exact lookup, cookie-pinned
//! `SOCK_DESTROY`) and emits one typed JSON result. It launches no shell and
//! accepts no caller-supplied executable, path, or bulk target.
//!
//! Args:
//! `taskmanager-socket-control-helper <pid> <start-token> <local-ip> <local-port> <remote-ip> <remote-port> <state>`
#![forbid(unsafe_code)]

use taskmanager_socket_control::disconnect_tcp;

use std::net::{IpAddr, SocketAddr};
use std::process::ExitCode;

use serde::Serialize;
use taskforest_core::{
    ConnectionState, DisconnectAudit, FailureKind, ProcessLiveKey, TcpConnectionTuple,
    TcpDisconnectCommand, TcpDisconnectRequest, TcpDisconnectTarget,
};

const SCHEMA_VERSION: u32 = 1;
const OPERATION: &str = "disconnect-tcp";
const USAGE: &str = "usage: taskmanager-socket-control-helper <pid> <start-token> <local-ip> \
                     <local-port> <remote-ip> <remote-port> <state>";

#[derive(Debug, PartialEq, Eq)]
enum HelperError {
    ArgError(String),
    IdentityChanged(String),
    PermissionDenied(String),
    Unsupported(String),
    Rejected(String),
    Unavailable(String),
    OperationFailed(String),
}

impl HelperError {
    const fn kind(&self) -> &'static str {
        match self {
            Self::ArgError(_) => "arg_error",
            Self::IdentityChanged(_) => "identity_changed",
            Self::PermissionDenied(_) => "permission_denied",
            Self::Unsupported(_) => "unsupported",
            Self::Rejected(_) => "rejected",
            Self::Unavailable(_) => "unavailable",
            Self::OperationFailed(_) => "operation_failed",
        }
    }

    const fn exit_code(&self) -> u8 {
        match self {
            Self::ArgError(_) => 64,
            Self::IdentityChanged(_) => 3,
            Self::PermissionDenied(_) => 2,
            Self::Unsupported(_) => 69,
            Self::Rejected(_) => 75,
            Self::Unavailable(_) => 5,
            Self::OperationFailed(_) => 4,
        }
    }

    fn detail(&self) -> &str {
        match self {
            Self::ArgError(detail)
            | Self::IdentityChanged(detail)
            | Self::PermissionDenied(detail)
            | Self::Unsupported(detail)
            | Self::Rejected(detail)
            | Self::Unavailable(detail)
            | Self::OperationFailed(detail) => detail,
        }
    }
}

#[derive(Debug, Serialize)]
struct SuccessEnvelope {
    schema: u32,
    status: &'static str,
    operation: &'static str,
}

#[derive(Debug, Serialize)]
struct ErrorEnvelope<'a> {
    schema: u32,
    status: &'static str,
    kind: &'static str,
    detail: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ParsedArgs {
    pid: u32,
    start_token: u64,
    local: SocketAddr,
    remote: SocketAddr,
    state: ConnectionState,
}

fn main() -> ExitCode {
    let (code, envelope) = match run() {
        Ok(()) => (
            ExitCode::SUCCESS,
            serde_json::to_string(&SuccessEnvelope {
                schema: SCHEMA_VERSION,
                status: "applied",
                operation: OPERATION,
            }),
        ),
        Err(error) => (
            ExitCode::from(error.exit_code()),
            serde_json::to_string(&ErrorEnvelope {
                schema: SCHEMA_VERSION,
                status: "error",
                kind: error.kind(),
                detail: error.detail(),
            }),
        ),
    };
    let Ok(json) = envelope else {
        return ExitCode::from(4);
    };
    if write_stdout(&json).is_err() {
        return ExitCode::from(4);
    }
    code
}

fn run() -> Result<(), HelperError> {
    let parsed = parse_args(std::env::args().skip(1))?;
    let command = build_command(parsed)?;
    disconnect_tcp(&command).map_err(map_failure)
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<ParsedArgs, HelperError> {
    let pid = parse_nonzero_u32(args.next(), "pid")?;
    let start_token = parse_nonzero_u64(args.next(), "start-token")?;
    let local_ip = parse_ip(args.next(), "local-ip")?;
    let local_port = parse_port(args.next(), "local-port")?;
    let remote_ip = parse_ip(args.next(), "remote-ip")?;
    let remote_port = parse_port(args.next(), "remote-port")?;
    let state = parse_state(args.next())?;
    if args.next().is_some() {
        return Err(HelperError::ArgError(USAGE.to_owned()));
    }
    if local_ip.is_ipv4() != remote_ip.is_ipv4() {
        return Err(HelperError::Rejected(
            "local and remote address families differ".to_owned(),
        ));
    }
    Ok(ParsedArgs {
        pid,
        start_token,
        local: SocketAddr::new(local_ip, local_port),
        remote: SocketAddr::new(remote_ip, remote_port),
        state,
    })
}

fn parse_nonzero_u32(raw: Option<String>, name: &str) -> Result<u32, HelperError> {
    let Some(raw) = raw else {
        return Err(HelperError::ArgError(USAGE.to_owned()));
    };
    match raw.parse::<u32>() {
        Ok(value) if value != 0 => Ok(value),
        _ => Err(HelperError::ArgError(format!(
            "{name} must be a non-zero integer"
        ))),
    }
}

fn parse_nonzero_u64(raw: Option<String>, name: &str) -> Result<u64, HelperError> {
    let Some(raw) = raw else {
        return Err(HelperError::ArgError(USAGE.to_owned()));
    };
    match raw.parse::<u64>() {
        Ok(value) if value != 0 => Ok(value),
        _ => Err(HelperError::ArgError(format!(
            "{name} must be a non-zero integer"
        ))),
    }
}

fn parse_ip(raw: Option<String>, name: &str) -> Result<IpAddr, HelperError> {
    let Some(raw) = raw else {
        return Err(HelperError::ArgError(USAGE.to_owned()));
    };
    raw.parse::<IpAddr>()
        .map_err(|_| HelperError::ArgError(format!("{name} must be an IP address")))
}

fn parse_port(raw: Option<String>, name: &str) -> Result<u16, HelperError> {
    let Some(raw) = raw else {
        return Err(HelperError::ArgError(USAGE.to_owned()));
    };
    match raw.parse::<u16>() {
        Ok(port) if port != 0 => Ok(port),
        _ => Err(HelperError::ArgError(format!(
            "{name} must be a non-zero port"
        ))),
    }
}

fn parse_state(raw: Option<String>) -> Result<ConnectionState, HelperError> {
    let Some(raw) = raw else {
        return Err(HelperError::ArgError(USAGE.to_owned()));
    };
    match raw.as_str() {
        "established" => Ok(ConnectionState::Established),
        "syn_sent" => Ok(ConnectionState::SynSent),
        "syn_received" => Ok(ConnectionState::SynReceived),
        "fin_wait_1" => Ok(ConnectionState::FinWait1),
        "fin_wait_2" => Ok(ConnectionState::FinWait2),
        "close_wait" => Ok(ConnectionState::CloseWait),
        "last_ack" => Ok(ConnectionState::LastAck),
        "closing" => Ok(ConnectionState::Closing),
        _ => Err(HelperError::ArgError(
            "state must be one disconnectable TCP state".to_owned(),
        )),
    }
}

fn build_command(parsed: ParsedArgs) -> Result<TcpDisconnectCommand, HelperError> {
    let process = ProcessLiveKey::new(parsed.pid, parsed.start_token)
        .ok_or_else(|| HelperError::ArgError("identity must be non-zero".to_owned()))?;
    let target = TcpDisconnectTarget::new(
        process,
        TcpConnectionTuple::new(parsed.local, parsed.remote),
    );
    let request = TcpDisconnectRequest::confirmed(
        target,
        DisconnectAudit {
            request_id: "helper-socket-control".to_owned(),
            requested_by: "pkexec-socket-control-helper".to_owned(),
            requested_at_ms: 0,
            reason: None,
        },
    );
    Ok(TcpDisconnectCommand {
        target: request.target,
        observed_state: parsed.state,
        confirmation: request.confirmation,
        audit: request.audit,
    })
}

fn map_failure(kind: FailureKind) -> HelperError {
    match kind {
        FailureKind::IdentityChanged => HelperError::IdentityChanged(
            "target identity, socket ownership, or connection state changed".to_owned(),
        ),
        FailureKind::PermissionDenied | FailureKind::RequiresEscalation => {
            HelperError::PermissionDenied("kernel denied the socket teardown".to_owned())
        }
        FailureKind::Unsupported => {
            HelperError::Unsupported("controlled TCP teardown is unsupported".to_owned())
        }
        FailureKind::Rejected => {
            HelperError::Rejected("live revalidation rejected the request".to_owned())
        }
        FailureKind::TimedOut
        | FailureKind::TemporarilyUnavailable
        | FailureKind::MissingDependency => {
            HelperError::Unavailable("kernel socket teardown is temporarily unavailable".to_owned())
        }
        FailureKind::ProviderFault => {
            HelperError::OperationFailed("kernel socket teardown failed".to_owned())
        }
    }
}

fn write_stdout(json: &str) -> Result<(), ()> {
    use std::io::Write;

    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    lock.write_all(json.as_bytes()).map_err(|_| ())?;
    lock.write_all(b"\n").map_err(|_| ())?;
    lock.flush().map_err(|_| ())
}

#[cfg(test)]
#[path = "../tests/headless/socket_control_helper_main.rs"]
mod tests;
