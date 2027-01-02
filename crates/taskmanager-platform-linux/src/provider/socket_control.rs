//! Linux controlled TCP disconnect provider (ADR-071 / DIAG-0904).
//!
//! One already-validated command is revalidated against a fresh bounded
//! socket-inventory snapshot, then executed through the shared
//! `taskmanager-socket-control` authority (`sock_diag` exact lookup + cookie
//! pinned `SOCK_DESTROY`). A direct kernel permission denial crosses the
//! per-feature pkexec helper; identity races, unsupported states, and other
//! typed failures never trigger escalation.
use taskmanager_socket_control::disconnect_tcp;

use taskforest_contract::ProviderFailure;
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::failure::FailureKind;
use taskforest_core::{
    ConnectionState, DisconnectPlatform, DisconnectValidationError, SocketInventoryScanBounds,
    TcpDisconnectCommand, TcpDisconnectRequest,
};
use taskmanager_escalation::EscalationDenialReason;
use taskmanager_escalation::polkit::{
    SocketControlConnectionState, SocketControlEscalationOutcome, SocketControlHelperFailure,
    SocketDisconnectHelperTarget, invoke_socket_control,
};
use taskmanager_platform_provider::SocketControlProvider;

pub(super) struct NativeSocketControlProvider;

impl SocketControlProvider for NativeSocketControlProvider {
    fn disconnect_tcp(&mut self, command: &TcpDisconnectCommand) -> Result<(), ProviderFailure> {
        #[cfg(target_os = "linux")]
        {
            linux_disconnect(command)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = command;
            Err(ProviderFailure::from_kind(FailureKind::Unsupported))
        }
    }
}

#[cfg(target_os = "linux")]
fn linux_disconnect(command: &TcpDisconnectCommand) -> Result<(), ProviderFailure> {
    // Revalidate the exact command against a fresh bounded snapshot before
    // touching the kernel: a vanished/reused identity or changed state fails
    // closed before the destructive syscall.
    let snapshot = crate::engine::process::telemetry::socket_inventory::scan_live_socket_inventory(
        command.audit.requested_at_ms,
        SocketInventoryScanBounds::default(),
    );
    let request = TcpDisconnectRequest {
        target: command.target.clone(),
        confirmation: command.confirmation.clone(),
        audit: command.audit.clone(),
    };
    let fresh = snapshot
        .validate_tcp_disconnect(&request, DisconnectPlatform::Linux)
        .map_err(validation_failure)?;
    match disconnect_tcp(&fresh) {
        Ok(()) => Ok(()),
        // Only a typed permission denial on the direct kernel path may cross
        // the per-feature helper; identity/state failures never escalate.
        Err(FailureKind::PermissionDenied) => escalate(&fresh),
        Err(kind) => Err(ProviderFailure::from_kind(kind)),
    }
}

#[cfg(target_os = "linux")]
fn escalate(command: &TcpDisconnectCommand) -> Result<(), ProviderFailure> {
    let Some(observed_state) = helper_state(command.observed_state) else {
        return Err(ProviderFailure::Rejected);
    };
    let Some(target) = SocketDisconnectHelperTarget::new(
        command.target.process.pid(),
        command.target.process.start_token(),
        command.target.connection.local,
        command.target.connection.remote,
        observed_state,
    ) else {
        return Err(ProviderFailure::Rejected);
    };
    match invoke_socket_control(&target) {
        SocketControlEscalationOutcome::Applied => Ok(()),
        SocketControlEscalationOutcome::Failed { kind, .. } => Err(match kind {
            SocketControlHelperFailure::IdentityChanged => ProviderFailure::IdentityChanged,
            SocketControlHelperFailure::PermissionDenied => ProviderFailure::PermissionDenied,
            SocketControlHelperFailure::Unsupported => ProviderFailure::Unsupported,
            SocketControlHelperFailure::Rejected => ProviderFailure::Rejected,
            SocketControlHelperFailure::Unavailable => ProviderFailure::TemporarilyUnavailable,
            SocketControlHelperFailure::OperationFailed => ProviderFailure::ProviderFault,
        }),
        SocketControlEscalationOutcome::Unavailable { reason, .. } => Err(match reason {
            EscalationDenialReason::Unsupported => ProviderFailure::Unsupported,
            EscalationDenialReason::PermissionDenied => ProviderFailure::PermissionDenied,
            EscalationDenialReason::AuthorizationUnavailable => {
                ProviderFailure::TemporarilyUnavailable
            }
            EscalationDenialReason::HelperUnavailable => ProviderFailure::RequiresEscalation,
            EscalationDenialReason::HelperProtocolViolation => ProviderFailure::ProviderFault,
        }),
    }
}

#[cfg(target_os = "linux")]
const fn helper_state(state: ConnectionState) -> Option<SocketControlConnectionState> {
    match state {
        ConnectionState::Established => Some(SocketControlConnectionState::Established),
        ConnectionState::SynSent => Some(SocketControlConnectionState::SynSent),
        ConnectionState::SynReceived => Some(SocketControlConnectionState::SynReceived),
        ConnectionState::FinWait1 => Some(SocketControlConnectionState::FinWait1),
        ConnectionState::FinWait2 => Some(SocketControlConnectionState::FinWait2),
        ConnectionState::CloseWait => Some(SocketControlConnectionState::CloseWait),
        ConnectionState::LastAck => Some(SocketControlConnectionState::LastAck),
        ConnectionState::Closing => Some(SocketControlConnectionState::Closing),
        ConnectionState::TimeWait
        | ConnectionState::Closed
        | ConnectionState::Listen
        | ConnectionState::Unconnected
        | ConnectionState::Unknown => None,
    }
}

#[cfg(target_os = "linux")]
fn validation_failure(error: DisconnectValidationError) -> ProviderFailure {
    use DisconnectValidationError::{
        AmbiguousTarget, ConfirmationRequired, ConfirmationTargetMismatch,
        ConnectionNotDisconnectable, IdentityMismatch, IdentityUnverified, InvalidAuditField,
        InvalidConnectionTuple, PlatformUnsupported, SourceUnavailable, TargetNotFound,
    };
    match error {
        PlatformUnsupported { .. } => ProviderFailure::Unsupported,
        ConfirmationRequired
        | ConfirmationTargetMismatch
        | InvalidAuditField { .. }
        | InvalidConnectionTuple { .. }
        | IdentityUnverified
        | AmbiguousTarget
        | ConnectionNotDisconnectable { .. } => ProviderFailure::Rejected,
        TargetNotFound | IdentityMismatch => ProviderFailure::IdentityChanged,
        SourceUnavailable { state } => match state {
            DiagnosticEvidenceState::PermissionDenied => ProviderFailure::PermissionDenied,
            DiagnosticEvidenceState::Unsupported => ProviderFailure::Unsupported,
            DiagnosticEvidenceState::Observed
            | DiagnosticEvidenceState::MissingObservation
            | DiagnosticEvidenceState::ExternalBlocked => ProviderFailure::TemporarilyUnavailable,
        },
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../../tests/headless/linux_provider_socket_control_tests.rs"]
mod tests;
