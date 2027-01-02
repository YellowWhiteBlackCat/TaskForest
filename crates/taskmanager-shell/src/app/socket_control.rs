//! Controlled TCP disconnect confirmation seam for [`ShellApp`] (ADR-071).
//!
//! The shell validates the exact target against the latest shared
//! socket-inventory snapshot with the core fail-closed rules, freezes the
//! resulting command behind the shared confirmation gate, and emits the
//! platform effect only after the operator confirms. The provider revalidates
//! identity and the four-tuple immediately before the destructive syscall.

use super::ShellApp;
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::{
    DisconnectAudit, DisconnectPlatform, DisconnectValidationError, TcpDisconnectRequest,
    TcpDisconnectTarget,
};
use taskmanager_application::{
    ConfirmationKind, PendingConfirmation, PlatformEffect, SocketControlOutcome,
    SocketDisconnectConfirmation,
};

impl ShellApp {
    /// Validate and arm the shared confirmation for one exact TCP connection.
    ///
    /// Returns the typed validation rejection without arming anything when
    /// the target is not an exact, currently observed, disconnectable TCP
    /// connection in the latest snapshot. No platform work is submitted here.
    pub fn request_socket_disconnect(
        &mut self,
        target: TcpDisconnectTarget,
        platform: DisconnectPlatform,
    ) -> Result<(), DisconnectValidationError> {
        let request_id = self.data.socket_control_requests.begin(target.clone());
        let request = TcpDisconnectRequest::confirmed(
            target,
            DisconnectAudit {
                request_id: format!("socket-control-{}", request_id.get()),
                requested_by: "local-operator".to_owned(),
                requested_at_ms: taskforest_core::core::time::unix_millis(
                    std::time::SystemTime::now(),
                ),
                reason: None,
            },
        );
        let Some(snapshot) = self.data.socket_inventory.as_ref() else {
            self.data.socket_control_requests.cancel(request_id);
            return Err(DisconnectValidationError::SourceUnavailable {
                state: DiagnosticEvidenceState::MissingObservation,
            });
        };
        match snapshot.validate_tcp_disconnect(&request, platform) {
            Ok(command) => {
                self.data.socket_control_feedback = None;
                self.arm_confirmation(PendingConfirmation::SocketDisconnect(
                    SocketDisconnectConfirmation {
                        request_id,
                        command,
                    },
                ));
                Ok(())
            }
            Err(error) => {
                self.data.socket_control_requests.cancel(request_id);
                Err(error)
            }
        }
    }

    /// Confirm the pending controlled TCP disconnect gate and emit the frozen
    /// platform effect. Returns `None` when no disconnect confirmation is
    /// armed.
    #[must_use]
    pub fn confirm_socket_disconnect(&mut self) -> Option<PlatformEffect> {
        self.confirm_confirmation(ConfirmationKind::SocketDisconnect)
    }

    /// The armed controlled-disconnect confirmation, when present.
    #[must_use]
    pub const fn pending_socket_disconnect(&self) -> Option<&SocketDisconnectConfirmation> {
        match self.pending_confirmation() {
            Some(PendingConfirmation::SocketDisconnect(pending)) => Some(pending),
            _ => None,
        }
    }

    /// Record or clear the latest controlled-disconnect receipt.
    pub(super) fn set_socket_control_feedback(&mut self, outcome: Option<SocketControlOutcome>) {
        self.data.socket_control_feedback = outcome;
    }
}
