//! Validation-only controlled TCP disconnect request model and fail-closed checks.

use std::net::SocketAddr;

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::process::identity::ProcessLiveKey;
use crate::core::process_telemetry::{ConnectionState, ConnectionTransport, ProcessConnection};

use super::model::{
    PortBrowserSnapshot, PortConnectionRow, PortQueryAvailability, SocketOwner, SocketScanSource,
};

/// Maximum length in Unicode scalar values of one disconnect audit text field.
pub const MAX_DISCONNECT_AUDIT_TEXT_CHARS: usize = 256;

/// Platform axis for the pure controlled-disconnect support decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisconnectPlatform {
    Linux,
    Windows,
    MacOs,
}

/// Typed platform decision for controlled TCP connection teardown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisconnectPlatformSupport {
    /// A native adapter may execute a validated request after its own runtime
    /// permission checks.
    Supported,
    /// No approved native teardown implementation exists on this platform.
    Unsupported,
}

/// Pure platform-support decision for controlled TCP disconnect.
///
/// macOS socket teardown is deferred to PLAT-0904 and therefore fails closed
/// as [`DisconnectPlatformSupport::Unsupported`].
#[must_use]
pub const fn tcp_disconnect_platform_support(
    platform: DisconnectPlatform,
) -> DisconnectPlatformSupport {
    match platform {
        DisconnectPlatform::Linux | DisconnectPlatform::Windows => {
            DisconnectPlatformSupport::Supported
        }
        DisconnectPlatform::MacOs => DisconnectPlatformSupport::Unsupported,
    }
}

/// Exact TCP connection four-tuple (local and remote socket addresses).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TcpConnectionTuple {
    /// Local TCP endpoint.
    pub local: SocketAddr,
    /// Remote TCP endpoint.
    pub remote: SocketAddr,
}

impl TcpConnectionTuple {
    /// Construct a TCP tuple from its two endpoints.
    #[must_use]
    pub const fn new(local: SocketAddr, remote: SocketAddr) -> Self {
        Self { local, remote }
    }

    fn validate(&self) -> Result<(), ConnectionTupleIssue> {
        if self.local.ip().is_unspecified() || self.remote.ip().is_unspecified() {
            return Err(ConnectionTupleIssue::UnspecifiedAddress);
        }
        if self.local.port() == 0 || self.remote.port() == 0 {
            return Err(ConnectionTupleIssue::ZeroPort);
        }
        if self.local.is_ipv4() != self.remote.is_ipv4() {
            return Err(ConnectionTupleIssue::AddressFamilyMismatch);
        }
        Ok(())
    }

    fn matches_connection(&self, connection: &ProcessConnection) -> bool {
        connection.transport == ConnectionTransport::Tcp
            && connection.local.as_socket_addr() == Some(self.local)
            && connection.remote.as_socket_addr() == Some(self.remote)
    }
}

/// Typed reason a TCP connection tuple is malformed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionTupleIssue {
    UnspecifiedAddress,
    ZeroPort,
    AddressFamilyMismatch,
}

/// Exact target of one controlled TCP disconnect.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TcpDisconnectTarget {
    /// Exact PID plus provider start token; a PID alone never authorizes.
    pub process: ProcessLiveKey,
    /// Exact TCP connection four-tuple.
    pub connection: TcpConnectionTuple,
}

impl TcpDisconnectTarget {
    /// Construct an exact disconnect target.
    #[must_use]
    pub const fn new(process: ProcessLiveKey, connection: TcpConnectionTuple) -> Self {
        Self {
            process,
            connection,
        }
    }
}

/// Explicit confirmation bound to the exact target the operator confirmed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisconnectConfirmation {
    /// Must be `true`; validation fails closed otherwise.
    pub confirmed: bool,
    /// Frozen target the operator confirmed; must equal the request target.
    pub target: TcpDisconnectTarget,
}

/// Audit fields carried by a controlled disconnect request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisconnectAudit {
    /// Non-empty caller-supplied request/audit identifier.
    pub request_id: String,
    /// Non-empty operator/requester label.
    pub requested_by: String,
    /// Caller-supplied request instant in milliseconds; core never reads a clock.
    pub requested_at_ms: u64,
    /// Optional non-empty reason/note.
    #[serde(default)]
    pub reason: Option<String>,
}

/// Audit field that failed request validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisconnectAuditField {
    RequestId,
    RequestedBy,
    Reason,
}

impl DisconnectAudit {
    fn validate(&self) -> Result<(), DisconnectValidationError> {
        validate_audit_text(&self.request_id, DisconnectAuditField::RequestId)?;
        validate_audit_text(&self.requested_by, DisconnectAuditField::RequestedBy)?;
        if let Some(reason) = &self.reason {
            validate_audit_text(reason, DisconnectAuditField::Reason)?;
        }
        Ok(())
    }
}

fn validate_audit_text(
    text: &str,
    field: DisconnectAuditField,
) -> Result<(), DisconnectValidationError> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_DISCONNECT_AUDIT_TEXT_CHARS {
        Err(DisconnectValidationError::InvalidAuditField { field })
    } else {
        Ok(())
    }
}

/// Full request to disconnect one exact TCP connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TcpDisconnectRequest {
    /// Exact target identity.
    pub target: TcpDisconnectTarget,
    /// Confirmation bound to that exact target.
    pub confirmation: DisconnectConfirmation,
    /// Audit metadata.
    pub audit: DisconnectAudit,
}

impl TcpDisconnectRequest {
    /// Build a confirmed request whose confirmation freezes the same target.
    #[must_use]
    pub fn confirmed(target: TcpDisconnectTarget, audit: DisconnectAudit) -> Self {
        Self {
            confirmation: DisconnectConfirmation {
                confirmed: true,
                target: target.clone(),
            },
            target,
            audit,
        }
    }
}

/// Pure validated disconnect command; no operating system write is performed
/// by core. The platform adapter must revalidate identity before execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TcpDisconnectCommand {
    /// Validated exact target.
    pub target: TcpDisconnectTarget,
    /// Connection state observed in the validated snapshot.
    pub observed_state: ConnectionState,
    /// Confirmation bound to the target.
    pub confirmation: DisconnectConfirmation,
    /// Audit metadata.
    pub audit: DisconnectAudit,
}

/// Typed fail-closed reason a disconnect request was rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum DisconnectValidationError {
    /// The platform has no approved native teardown path.
    PlatformUnsupported { platform: DisconnectPlatform },
    /// The explicit confirmation acknowledgement was not set.
    ConfirmationRequired,
    /// The confirmed target differs from the request target.
    ConfirmationTargetMismatch,
    /// A mandatory audit field was empty, whitespace-only, or too long.
    InvalidAuditField { field: DisconnectAuditField },
    /// The TCP four-tuple was malformed.
    InvalidConnectionTuple { issue: ConnectionTupleIssue },
    /// No current row matched the target and every source was observed.
    TargetNotFound,
    /// The target could not be verified because its source was not readable
    /// or the snapshot is incomplete.
    SourceUnavailable { state: DiagnosticEvidenceState },
    /// The tuple or PID belongs to a different process incarnation/identity.
    IdentityMismatch,
    /// Only a PID hint exists; no exact start token binds the target.
    IdentityUnverified,
    /// More than one live row matches the requested target or tuple.
    AmbiguousTarget,
    /// The matched TCP connection state is not eligible for teardown.
    ConnectionNotDisconnectable { state: ConnectionState },
}

/// Whether a TCP state is eligible for a controlled disconnect request.
///
/// Listening, closed, TIME_WAIT, unconnected, and unknown states fail closed.
#[must_use]
pub const fn tcp_state_is_disconnectable(state: ConnectionState) -> bool {
    matches!(
        state,
        ConnectionState::Established
            | ConnectionState::SynSent
            | ConnectionState::SynReceived
            | ConnectionState::FinWait1
            | ConnectionState::FinWait2
            | ConnectionState::CloseWait
            | ConnectionState::LastAck
            | ConnectionState::Closing
    )
}

impl PortBrowserSnapshot {
    /// Validate a controlled TCP disconnect request and produce a pure
    /// command value. Fails closed on confirmation/audit/tuple errors,
    /// unsupported platforms, unreadable snapshots, ambiguous rows, and
    /// stale/mismatched/unverified process identity.
    pub fn validate_tcp_disconnect(
        &self,
        request: &TcpDisconnectRequest,
        platform: DisconnectPlatform,
    ) -> Result<TcpDisconnectCommand, DisconnectValidationError> {
        if tcp_disconnect_platform_support(platform) != DisconnectPlatformSupport::Supported {
            return Err(DisconnectValidationError::PlatformUnsupported { platform });
        }
        if !request.confirmation.confirmed {
            return Err(DisconnectValidationError::ConfirmationRequired);
        }
        if request.confirmation.target != request.target {
            return Err(DisconnectValidationError::ConfirmationTargetMismatch);
        }
        request.audit.validate()?;
        request
            .target
            .connection
            .validate()
            .map_err(|issue| DisconnectValidationError::InvalidConnectionTuple { issue })?;

        let projection = self.project();
        let (availability, dominant_evidence) = projection.availability();
        let requested_key = request.target.process;
        let tuple_matches: Vec<&PortConnectionRow> = projection
            .rows
            .iter()
            .filter(|row| {
                request
                    .target
                    .connection
                    .matches_connection(&row.connection)
            })
            .collect();
        let requested_rows: Vec<&PortConnectionRow> = tuple_matches
            .iter()
            .copied()
            .filter(|row| row.owner.process_live_key() == Some(requested_key))
            .collect();
        if requested_rows.len() > 1 {
            return Err(DisconnectValidationError::AmbiguousTarget);
        }
        if let Some(row) = requested_rows.first() {
            if row.source_state != DiagnosticEvidenceState::Observed {
                return Err(DisconnectValidationError::SourceUnavailable {
                    state: row.source_state,
                });
            }
            let conflicting_live_owner = tuple_matches.iter().any(|other| {
                other.source_state == DiagnosticEvidenceState::Observed
                    && other.owner.process_live_key() != Some(requested_key)
            });
            if conflicting_live_owner {
                return Err(DisconnectValidationError::AmbiguousTarget);
            }
            // The target row itself is observed and exact, and no other
            // observed source claims the same tuple. Unrelated unreadable
            // sources (for example other users' `/proc/<pid>/fd`) do not
            // make this row ambiguous: a connected TCP four-tuple is unique
            // within a network namespace, and the platform adapter
            // revalidates exact socket ownership and kernel cookie
            // immediately before the destructive operation. A missing target
            // row in a partial snapshot still fails closed below.
            if !tcp_state_is_disconnectable(row.connection.state) {
                return Err(DisconnectValidationError::ConnectionNotDisconnectable {
                    state: row.connection.state,
                });
            }
            return Ok(TcpDisconnectCommand {
                target: request.target.clone(),
                observed_state: row.connection.state,
                confirmation: request.confirmation.clone(),
                audit: request.audit.clone(),
            });
        }

        if !tuple_matches.is_empty() {
            if tuple_matches
                .iter()
                .any(|row| row.owner.process_live_key().is_some())
            {
                return Err(DisconnectValidationError::IdentityMismatch);
            }
            if tuple_matches
                .iter()
                .any(|row| row.owner.pid() == Some(requested_key.pid()))
            {
                return Err(DisconnectValidationError::IdentityUnverified);
            }
            return Err(DisconnectValidationError::IdentityMismatch);
        }

        let pid_reused = projection.rows.iter().any(|row| match row.owner {
            SocketOwner::Exact(key) => {
                key.pid() == requested_key.pid() && key.start_token() != requested_key.start_token()
            }
            SocketOwner::PidOnly(_) | SocketOwner::Unattributed => false,
        }) || projection.failures.iter().any(|failure| {
            matches!(
                &failure.source,
                SocketScanSource::Process { identity, .. }
                    if identity.pid == requested_key.pid()
                        && identity.start_token != requested_key.start_token()
            )
        });
        if pid_reused {
            return Err(DisconnectValidationError::IdentityMismatch);
        }

        if let Some(failure) = projection.failures.iter().find(|failure| {
            matches!(
                &failure.source,
                SocketScanSource::Process { identity, .. }
                    if identity.pid == requested_key.pid()
                        && identity.start_token == requested_key.start_token()
            )
        }) {
            return Err(DisconnectValidationError::SourceUnavailable {
                state: failure.state,
            });
        }
        if availability != PortQueryAvailability::Complete {
            return Err(DisconnectValidationError::SourceUnavailable {
                state: dominant_evidence,
            });
        }
        Err(DisconnectValidationError::TargetNotFound)
    }
}
