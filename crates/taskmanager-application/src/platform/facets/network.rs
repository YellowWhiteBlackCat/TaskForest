//! System-wide socket-inventory capability ports and events (DIAG-0904).
//!
//! One user-initiated bounded scan returns a provider-neutral
//! [`PortBrowserSnapshot`] combining per-process socket ownership and the
//! host listening-socket inventory. The scan runs on its own observation lane
//! and never blocks the UI thread; the frontend applies the bounded query
//! projection over the snapshot. Unavailable or partially observed scans stay
//! typed inside the snapshot instead of collapsing into an empty table.
//!
//! Controlled TCP disconnect (ADR-071) submits one already-validated
//! [`TcpDisconnectCommand`] on its own control lane and returns one correlated
//! typed outcome. The request carries the exact frozen target, confirmation,
//! and audit metadata; the provider revalidates identity and the four-tuple
//! immediately before the destructive operation.

use taskforest_contract::{
    CapabilityId, CapabilityRequest, PlatformAxis, RequestPort, RequestTracking,
    RequestTrackingError,
};
use taskforest_core::{
    DisconnectPlatform, FailureKind, PortBrowserSnapshot, SocketInventoryScanBounds,
    TcpDisconnectCommand, TcpDisconnectTarget,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketInventoryRequest {
    /// Run one bounded read-only socket-inventory scan with caller-supplied
    /// bounds. The provider clamps hostile values with
    /// [`SocketInventoryScanBounds::hardened`].
    Scan { bounds: SocketInventoryScanBounds },
}

impl CapabilityRequest for SocketInventoryRequest {
    const CAPABILITY: CapabilityId = CapabilityId::NETWORK_SOCKET_INVENTORY;

    fn runtime_tracking(&self) -> Result<RequestTracking, RequestTrackingError> {
        Ok(RequestTracking::Capability)
    }
}

#[derive(Clone, Debug)]
pub enum SocketInventoryEvent {
    Snapshot(PortBrowserSnapshot),
}

impl SocketInventoryEvent {
    #[must_use]
    pub fn accepts_capability(&self, capability: &CapabilityId) -> bool {
        capability == &CapabilityId::NETWORK_SOCKET_INVENTORY
    }
}

pub type SocketInventoryRequestPort = dyn RequestPort<Request = SocketInventoryRequest>;

/// One controlled TCP disconnect request (ADR-071).
///
/// `request_id` is the application-owned control correlation id echoed in the
/// terminal outcome; `command` is the already-validated pure command from
/// `PortBrowserSnapshot::validate_tcp_disconnect`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocketControlRequest {
    pub request_id: crate::ControlRequestId,
    pub command: TcpDisconnectCommand,
}

impl CapabilityRequest for SocketControlRequest {
    const CAPABILITY: CapabilityId = CapabilityId::NETWORK_SOCKET_CONTROL;

    fn runtime_tracking(&self) -> Result<RequestTracking, RequestTrackingError> {
        // A destructive teardown is a single-flight capability: one exact
        // target transaction at a time, never concurrent bulk teardown.
        Ok(RequestTracking::Capability)
    }
}

/// Terminal typed outcome of one controlled TCP disconnect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocketControlOutcome {
    pub request_id: crate::ControlRequestId,
    pub target: TcpDisconnectTarget,
    pub result: Result<(), FailureKind>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketControlEvent {
    Completed(SocketControlOutcome),
}

impl SocketControlEvent {
    #[must_use]
    pub fn accepts_capability(&self, capability: &CapabilityId) -> bool {
        capability == &CapabilityId::NETWORK_SOCKET_CONTROL
    }
}

pub type SocketControlRequestPort = dyn RequestPort<Request = SocketControlRequest>;

/// Map the composition-selected host platform axis to the pure disconnect
/// platform vocabulary owned by core.
#[must_use]
pub const fn disconnect_platform_for_axis(axis: PlatformAxis) -> DisconnectPlatform {
    match axis {
        PlatformAxis::Linux => DisconnectPlatform::Linux,
        PlatformAxis::Windows => DisconnectPlatform::Windows,
        PlatformAxis::Macos => DisconnectPlatform::MacOs,
    }
}
