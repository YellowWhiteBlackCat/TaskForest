use super::*;
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::{ConnectionTupleIssue, DisconnectAuditField};

#[test]
fn validation_failures_map_to_typed_provider_failures() {
    assert_eq!(
        validation_failure(DisconnectValidationError::PlatformUnsupported {
            platform: DisconnectPlatform::MacOs,
        }),
        ProviderFailure::Unsupported
    );
    for error in [
        DisconnectValidationError::ConfirmationRequired,
        DisconnectValidationError::ConfirmationTargetMismatch,
        DisconnectValidationError::InvalidAuditField {
            field: DisconnectAuditField::RequestId,
        },
        DisconnectValidationError::InvalidConnectionTuple {
            issue: ConnectionTupleIssue::ZeroPort,
        },
        DisconnectValidationError::IdentityUnverified,
        DisconnectValidationError::AmbiguousTarget,
        DisconnectValidationError::ConnectionNotDisconnectable {
            state: ConnectionState::Listen,
        },
    ] {
        assert_eq!(validation_failure(error), ProviderFailure::Rejected);
    }
    assert_eq!(
        validation_failure(DisconnectValidationError::TargetNotFound),
        ProviderFailure::IdentityChanged
    );
    assert_eq!(
        validation_failure(DisconnectValidationError::IdentityMismatch),
        ProviderFailure::IdentityChanged
    );
    assert_eq!(
        validation_failure(DisconnectValidationError::SourceUnavailable {
            state: DiagnosticEvidenceState::PermissionDenied,
        }),
        ProviderFailure::PermissionDenied
    );
    assert_eq!(
        validation_failure(DisconnectValidationError::SourceUnavailable {
            state: DiagnosticEvidenceState::Unsupported,
        }),
        ProviderFailure::Unsupported
    );
    assert_eq!(
        validation_failure(DisconnectValidationError::SourceUnavailable {
            state: DiagnosticEvidenceState::ExternalBlocked,
        }),
        ProviderFailure::TemporarilyUnavailable
    );
}

#[test]
fn only_disconnectable_states_cross_the_helper() {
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
        assert!(helper_state(state).is_some(), "{state:?} must map");
    }
    for state in [
        ConnectionState::TimeWait,
        ConnectionState::Closed,
        ConnectionState::Listen,
        ConnectionState::Unconnected,
        ConnectionState::Unknown,
    ] {
        assert!(helper_state(state).is_none(), "{state:?} must fail closed");
    }
}
