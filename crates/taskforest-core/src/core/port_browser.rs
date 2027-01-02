//! Typed read-only port/connection browser projection and controlled TCP
//! disconnect request validation (DIAG-0904).
//!
//! The browser is a pure projection over facts already owned elsewhere:
//! `ProcessNetworkSnapshot` connection rows, host `ListeningSocket` inventory,
//! and existing process identity/attribution metadata. It never reads procfs,
//! sockets, or the clock. Every source keeps its own `DiagnosticEvidenceState`,
//! so an unreadable member is reported as a typed failure rather than folded
//! into an empty list, and an empty result is only a confirmed no-match when
//! every consulted source was observed.
//!
//! The disconnect model is deliberately validation-only: it freezes an exact
//! process identity (`ProcessLiveKey`: PID plus start token) and a TCP
//! four-tuple, verifies confirmation/audit fields and platform support, and
//! fails closed on stale, ambiguous, or mismatched identity. No operating
//! system write is performed here; a platform adapter must revalidate the
//! identity at execution time.

mod disconnect;
mod model;
mod order;
mod projection;
mod query;
mod topology;

pub use disconnect::{
    ConnectionTupleIssue, DisconnectAudit, DisconnectAuditField, DisconnectConfirmation,
    DisconnectPlatform, DisconnectPlatformSupport, DisconnectValidationError,
    MAX_DISCONNECT_AUDIT_TEXT_CHARS, TcpConnectionTuple, TcpDisconnectCommand,
    TcpDisconnectRequest, TcpDisconnectTarget, tcp_disconnect_platform_support,
    tcp_state_is_disconnectable,
};
pub use model::{
    DEFAULT_SOCKET_INVENTORY_MAX_PROCESSES, DEFAULT_SOCKET_INVENTORY_MAX_SOCKETS,
    DEFAULT_SOCKET_INVENTORY_TIMEOUT_MS, HostListenerInventory, MAX_SOCKET_INVENTORY_PROCESSES,
    MAX_SOCKET_INVENTORY_SOCKETS, MAX_SOCKET_INVENTORY_TIMEOUT_MS, PortBrowserSnapshot,
    PortConnectionRow, PortQueryAvailability, ProcessSocketInventory, SocketInventoryScanBounds,
    SocketOwner, SocketRowOrigin, SocketScanFailure, SocketScanSource, SocketServiceAttribution,
};
pub use query::{
    DEFAULT_PORT_QUERY_LIMIT, MAX_PORT_QUERY_LIMIT, PortAddressQuery, PortQuery, PortQueryResult,
};
pub use topology::{ListenerTopology, PortConflict, PortConflictKind};

#[cfg(test)]
#[path = "../../tests/headless/core_core_port_browser_fixtures.rs"]
mod fixtures;

#[cfg(test)]
#[path = "../../tests/headless/core_core_port_browser_query_tests.rs"]
mod query_tests;

#[cfg(test)]
#[path = "../../tests/headless/core_core_port_browser_disconnect_tests.rs"]
mod disconnect_tests;
