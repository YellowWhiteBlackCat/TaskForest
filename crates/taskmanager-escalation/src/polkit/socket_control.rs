//! Fixed-argument pkexec crossing for controlled TCP disconnect.
//!
//! The Linux provider first attempts the unprivileged `SOCK_DESTROY`. On a
//! typed permission denial it may invoke this one-operation helper after the
//! user has already confirmed the exact connection in the UI. The helper
//! receives only the exact process identity (PID + `/proc` start token), the
//! TCP four-tuple endpoints, and the confirmed connection state; it never
//! receives a shell command, an arbitrary executable path, or a bulk target.

#![forbid(unsafe_code)]

use std::io;
use std::net::SocketAddr;

use super::json_reader::{Json, JsonReader};
use super::{EscalationDenialReason, HelperOutput};

#[cfg(target_os = "linux")]
pub(super) const SOCKET_CONTROL_HELPER_PATH: &str = "/usr/libexec/taskforest-socket-control-helper";

/// Closed connection-state vocabulary accepted by the socket-control helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SocketControlConnectionState {
    Established,
    SynSent,
    SynReceived,
    FinWait1,
    FinWait2,
    CloseWait,
    LastAck,
    Closing,
}

impl SocketControlConnectionState {
    /// The helper's fixed wire token for this state.
    #[must_use]
    pub const fn argument(self) -> &'static str {
        match self {
            Self::Established => "established",
            Self::SynSent => "syn_sent",
            Self::SynReceived => "syn_received",
            Self::FinWait1 => "fin_wait_1",
            Self::FinWait2 => "fin_wait_2",
            Self::CloseWait => "close_wait",
            Self::LastAck => "last_ack",
            Self::Closing => "closing",
        }
    }
}

/// Exact target supplied to the privileged socket-control helper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocketDisconnectHelperTarget {
    pid: u32,
    start_token: u64,
    local: SocketAddr,
    remote: SocketAddr,
    observed_state: SocketControlConnectionState,
}

impl SocketDisconnectHelperTarget {
    /// Build a target only when both identity components are non-zero and the
    /// endpoints share one address family.
    #[must_use]
    pub const fn new(
        pid: u32,
        start_token: u64,
        local: SocketAddr,
        remote: SocketAddr,
        observed_state: SocketControlConnectionState,
    ) -> Option<Self> {
        if pid == 0 || start_token == 0 || !same_family(local, remote) {
            None
        } else {
            Some(Self {
                pid,
                start_token,
                local,
                remote,
                observed_state,
            })
        }
    }

    #[must_use]
    pub const fn pid(&self) -> u32 {
        self.pid
    }

    #[must_use]
    pub const fn start_token(&self) -> u64 {
        self.start_token
    }

    #[must_use]
    pub const fn local(&self) -> SocketAddr {
        self.local
    }

    #[must_use]
    pub const fn remote(&self) -> SocketAddr {
        self.remote
    }

    #[must_use]
    pub const fn observed_state(&self) -> SocketControlConnectionState {
        self.observed_state
    }

    /// Fixed helper argv (after the helper path): pid, start token, local IP,
    /// local port, remote IP, remote port, observed state token.
    #[must_use]
    pub fn arguments(&self) -> [String; 7] {
        [
            self.pid.to_string(),
            self.start_token.to_string(),
            self.local.ip().to_string(),
            self.local.port().to_string(),
            self.remote.ip().to_string(),
            self.remote.port().to_string(),
            self.observed_state.argument().to_owned(),
        ]
    }
}

const fn same_family(local: SocketAddr, remote: SocketAddr) -> bool {
    matches!(
        (local, remote),
        (SocketAddr::V4(_), SocketAddr::V4(_)) | (SocketAddr::V6(_), SocketAddr::V6(_))
    )
}

/// Typed failure emitted by the helper after it has started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SocketControlHelperFailure {
    IdentityChanged,
    PermissionDenied,
    Unsupported,
    Rejected,
    Unavailable,
    OperationFailed,
}

/// Result of one feature-specific socket-control escalation attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocketControlEscalationOutcome {
    /// The helper revalidated the exact target and applied one teardown.
    Applied,
    /// The helper ran but could not apply the requested teardown.
    Failed {
        kind: SocketControlHelperFailure,
        detail: String,
    },
    /// The OS-native prompt/helper crossing did not produce a helper contract.
    Unavailable {
        reason: EscalationDenialReason,
        detail: String,
    },
}

/// Injectable process seam for the fixed socket-control helper.
pub trait SocketControlProcess {
    /// Run one helper operation and capture its stdout plus exit status.
    fn run(&self, target: &SocketDisconnectHelperTarget) -> io::Result<HelperOutput>;
}

/// Production Linux driver for the feature-specific socket-control helper.
#[derive(Debug, Clone, Copy, Default)]
pub struct PkexecSocketControl;

impl PkexecSocketControl {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[cfg(target_os = "linux")]
impl SocketControlProcess for PkexecSocketControl {
    fn run(&self, target: &SocketDisconnectHelperTarget) -> io::Result<HelperOutput> {
        use std::process::{Command, Stdio};

        let mut command = Command::new("pkexec");
        command
            .arg(SOCKET_CONTROL_HELPER_PATH)
            .args(target.arguments())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // Bounded run: the disconnect path must never park forever on an
        // abandoned polkit dialog, and a runaway stdout is capped (it then
        // flows through the NotContract classification below).
        let output = super::bounded_runner::run_bounded(
            &mut command,
            super::bounded_runner::INTERACTIVE_PKEXEC_DEADLINE,
        )
        .map_err(|error| error.into_io_error("the pkexec socket-control helper"))?;
        Ok(HelperOutput {
            status_code: output.status_code,
            stdout: output.stdout,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ParsedOutput {
    Applied,
    Failed {
        kind: SocketControlHelperFailure,
        detail: String,
    },
    NotContract,
}

/// Parse one helper contract message (the single authority for the
/// socket-control helper JSON contract).
pub(crate) fn parse_output(stdout: &str) -> ParsedOutput {
    let Ok(json) = JsonReader::parse(stdout) else {
        return ParsedOutput::NotContract;
    };
    if json.get("status").and_then(Json::as_str) == Some("applied") {
        if schema_is_one(&json)
            && json.get("operation").and_then(Json::as_str) == Some("disconnect-tcp")
        {
            ParsedOutput::Applied
        } else {
            ParsedOutput::NotContract
        }
    } else if json.get("status").and_then(Json::as_str) == Some("error") {
        let Some(kind) = json
            .get("kind")
            .and_then(Json::as_str)
            .and_then(parse_failure)
        else {
            return ParsedOutput::NotContract;
        };
        let Some(detail) = json.get("detail").and_then(Json::as_str) else {
            return ParsedOutput::NotContract;
        };
        if schema_is_one(&json) {
            ParsedOutput::Failed {
                kind,
                detail: detail.to_owned(),
            }
        } else {
            ParsedOutput::NotContract
        }
    } else {
        ParsedOutput::NotContract
    }
}

fn schema_is_one(json: &Json) -> bool {
    matches!(
        json.get("schema"),
        Some(Json::Number(value)) if value.is_finite() && *value == 1.0
    )
}

fn parse_failure(raw: &str) -> Option<SocketControlHelperFailure> {
    Some(match raw {
        "identity_changed" => SocketControlHelperFailure::IdentityChanged,
        "permission_denied" => SocketControlHelperFailure::PermissionDenied,
        "unsupported" => SocketControlHelperFailure::Unsupported,
        "rejected" => SocketControlHelperFailure::Rejected,
        "unavailable" => SocketControlHelperFailure::Unavailable,
        "operation_failed" => SocketControlHelperFailure::OperationFailed,
        _ => return None,
    })
}

/// Invoke one socket-control helper through an injected process seam.
pub fn invoke_socket_control_with<P: SocketControlProcess>(
    process: &P,
    target: &SocketDisconnectHelperTarget,
) -> SocketControlEscalationOutcome {
    let output = match process.run(target) {
        Ok(output) => output,
        Err(error) => {
            let detail = if error.kind() == io::ErrorKind::TimedOut {
                format!(
                    "the pkexec socket-control helper crossing was killed at its deadline: {error}"
                )
            } else {
                format!("could not spawn the pkexec socket-control helper: {error}")
            };
            return SocketControlEscalationOutcome::Unavailable {
                reason: EscalationDenialReason::HelperUnavailable,
                detail,
            };
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    match parse_output(&stdout) {
        ParsedOutput::Applied => SocketControlEscalationOutcome::Applied,
        ParsedOutput::Failed { kind, detail } => {
            SocketControlEscalationOutcome::Failed { kind, detail }
        }
        ParsedOutput::NotContract => {
            let (reason, detail) = super::classify_pkexec_no_contract(
                output.status_code,
                socket_control_helper_path_for_detail(),
                &stdout,
            );
            SocketControlEscalationOutcome::Unavailable { reason, detail }
        }
    }
}

#[cfg(target_os = "linux")]
fn socket_control_helper_path_for_detail() -> &'static str {
    SOCKET_CONTROL_HELPER_PATH
}

#[cfg(not(target_os = "linux"))]
fn socket_control_helper_path_for_detail() -> &'static str {
    "the annotated helper path"
}

/// Invoke the production Linux helper.
#[cfg(target_os = "linux")]
pub fn invoke_socket_control(
    target: &SocketDisconnectHelperTarget,
) -> SocketControlEscalationOutcome {
    invoke_socket_control_with(&PkexecSocketControl::new(), target)
}

/// The pkexec/polkit crossing is Linux-only; other platforms fail closed
/// without spawning the helper binary.
#[cfg(not(target_os = "linux"))]
pub fn invoke_socket_control(
    _target: &SocketDisconnectHelperTarget,
) -> SocketControlEscalationOutcome {
    SocketControlEscalationOutcome::Unavailable {
        reason: EscalationDenialReason::Unsupported,
        detail: "controlled TCP disconnect escalation is unsupported on this platform".to_owned(),
    }
}

#[cfg(test)]
#[path = "../../tests/headless/escalation_polkit_socket_control.rs"]
mod tests;
