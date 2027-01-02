//! Shared input and row models for the port/connection browser projection.

use serde::{Deserialize, Serialize};

use crate::core::device_state::DeviceState;
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::metrics::ListeningSocket;
use crate::core::process::container::ContainerMetadata;
use crate::core::process::identity::ProcessLiveKey;
use crate::core::process_telemetry::{ProcessConnection, ProcessIdentity, ProcessNetworkSnapshot};
use crate::core::target::ServiceId;

/// Service attribution attached to a socket source when a supervisor or
/// enrichment pass proved which service owns the process.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SocketServiceAttribution {
    /// Provider-issued opaque service identity when available.
    #[serde(default)]
    pub id: Option<ServiceId>,
    /// Display name when available; never used as an identity authority.
    #[serde(default)]
    pub name: Option<String>,
}

impl SocketServiceAttribution {
    /// Attribute by display name only.
    #[must_use]
    pub fn from_name(name: impl Into<String>) -> Self {
        Self {
            id: None,
            name: Some(name.into()),
        }
    }

    /// Attribute by provider-issued service identity only.
    #[must_use]
    pub fn from_id(id: ServiceId) -> Self {
        Self {
            id: Some(id),
            name: None,
        }
    }

    /// Attribute by both service identity and display name.
    #[must_use]
    pub fn named(id: ServiceId, name: impl Into<String>) -> Self {
        Self {
            id: Some(id),
            name: Some(name.into()),
        }
    }

    pub(super) fn matches(&self, needle: &str) -> bool {
        self.id
            .as_ref()
            .is_some_and(|id| contains_case_insensitive(id.as_str(), needle))
            || self
                .name
                .as_deref()
                .is_some_and(|name| contains_case_insensitive(name, needle))
    }
}

/// Input socket scan for one process, bound to that process's exact identity
/// when the provider supplied a valid start token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessSocketInventory {
    /// Provider-issued process identity (`pid` plus native `start_token`).
    pub identity: ProcessIdentity,
    /// Display name when available.
    #[serde(default)]
    pub process_name: Option<String>,
    /// Service attribution when a supervisor/enrichment pass supplied one.
    #[serde(default)]
    pub service: Option<SocketServiceAttribution>,
    /// Container attribution when the process runs in a container.
    #[serde(default)]
    pub container: Option<ContainerMetadata>,
    /// Per-process network snapshot; `state` is the scan's own availability.
    pub network: ProcessNetworkSnapshot,
}

/// Host-level listening-socket inventory with its own collection state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct HostListenerInventory {
    /// Health of the host listener inventory scan.
    pub state: DeviceState,
    /// Bound listeners reported by the provider.
    #[serde(default)]
    pub listeners: Vec<ListeningSocket>,
}

/// Complete browser input for one observation instant.
///
/// `host_listeners: None` means no host listener inventory was supplied, not
/// that the host has no listeners. A healthy process source with zero
/// connections is an observed empty scan; a source with a non-healthy
/// [`DeviceState`] stays a typed failure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PortBrowserSnapshot {
    /// Caller-supplied observation instant in milliseconds.
    #[serde(default)]
    pub observed_at_ms: Option<u64>,
    /// Per-process socket scans.
    #[serde(default)]
    pub processes: Vec<ProcessSocketInventory>,
    /// Optional host listener inventory.
    #[serde(default)]
    pub host_listeners: Option<HostListenerInventory>,
}

/// Owner attribution of one browser row.
///
/// Only [`Self::Exact`] carries enough identity authority to name a process
/// for a control action. [`Self::PidOnly`] and [`Self::Unattributed`] remain
/// display-only hints.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum SocketOwner {
    /// Exact process identity (PID plus non-zero provider start token).
    Exact(ProcessLiveKey),
    /// PID observed without an exact start token.
    PidOnly(u32),
    /// No owner process was attributed.
    Unattributed,
}

impl SocketOwner {
    /// Exact live process key, when the row is bound to one.
    #[must_use]
    pub const fn process_live_key(&self) -> Option<ProcessLiveKey> {
        match self {
            Self::Exact(key) => Some(*key),
            Self::PidOnly(_) | Self::Unattributed => None,
        }
    }

    /// PID hint or exact PID, when available.
    #[must_use]
    pub const fn pid(&self) -> Option<u32> {
        match self {
            Self::Exact(key) => Some(key.pid()),
            Self::PidOnly(pid) => Some(*pid),
            Self::Unattributed => None,
        }
    }

    /// Whether the row carries an exact process identity.
    #[must_use]
    pub const fn is_exact(&self) -> bool {
        matches!(self, Self::Exact(_))
    }
}

/// Which provider fact produced a browser row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocketRowOrigin {
    /// Per-process connection telemetry.
    ProcessConnection,
    /// Host-level listening-socket inventory.
    HostListener,
}

/// One normalized socket row in the port/connection browser.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortConnectionRow {
    /// Existing provider-neutral connection fact (queues and RTT stay `None`
    /// when the provider did not report them).
    pub connection: ProcessConnection,
    /// Owner binding; exact only for process-bound rows with a valid token.
    pub owner: SocketOwner,
    /// Display name of the owning process when available.
    #[serde(default)]
    pub process_name: Option<String>,
    /// Service attribution when available.
    #[serde(default)]
    pub service: Option<SocketServiceAttribution>,
    /// Container attribution when available.
    #[serde(default)]
    pub container: Option<ContainerMetadata>,
    /// Source family that produced this row.
    pub origin: SocketRowOrigin,
    /// Availability of the source scan at the time of this projection.
    pub source_state: DiagnosticEvidenceState,
}

impl PortConnectionRow {
    /// Local IP port, when the local endpoint is a socket address.
    #[must_use]
    pub fn local_port(&self) -> Option<u16> {
        self.connection
            .local
            .as_socket_addr()
            .map(|address| address.port())
    }

    /// Remote IP port, when the remote endpoint is a socket address.
    #[must_use]
    pub fn remote_port(&self) -> Option<u16> {
        self.connection
            .remote
            .as_socket_addr()
            .map(|address| address.port())
    }

    /// Whether the connection state represents a listening socket.
    #[must_use]
    pub fn is_listener(&self) -> bool {
        self.connection.state.is_listening()
    }

    /// Bytes queued for sending, when the provider reported them.
    #[must_use]
    pub const fn send_queue_bytes(&self) -> Option<u64> {
        self.connection.send_queue_bytes
    }

    /// Bytes queued for receiving, when the provider reported them.
    #[must_use]
    pub const fn recv_queue_bytes(&self) -> Option<u64> {
        self.connection.recv_queue_bytes
    }

    /// Exact process key, when the row is bound to one.
    #[must_use]
    pub const fn process_live_key(&self) -> Option<ProcessLiveKey> {
        self.owner.process_live_key()
    }
}

/// Typed scan failure for one unreadable or partially readable member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum SocketScanSource {
    /// One process socket scan.
    Process {
        identity: ProcessIdentity,
        #[serde(default)]
        process_name: Option<String>,
    },
    /// The host listening-socket inventory.
    HostListeners,
}

/// Typed availability failure attached to one socket source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocketScanFailure {
    /// Which source failed.
    pub source: SocketScanSource,
    /// The diagnostic evidence state explaining the failure.
    pub state: DiagnosticEvidenceState,
}

/// Availability verdict for one browser query or topology view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortQueryAvailability {
    /// Every consulted source was observed; an empty row set is a confirmed
    /// no match.
    Complete,
    /// At least one source was readable and at least one failed; rows may be
    /// incomplete.
    Partial,
    /// No consulted source was readable; an empty row set is not a confirmed
    /// no match.
    Unavailable,
}

/// Default ceiling on processes inspected by one system socket-inventory scan.
pub const DEFAULT_SOCKET_INVENTORY_MAX_PROCESSES: usize = 1_024;
/// Hard ceiling on processes inspected by one system socket-inventory scan.
pub const MAX_SOCKET_INVENTORY_PROCESSES: usize = 4_096;
/// Default ceiling on socket rows retained by one system socket-inventory scan.
pub const DEFAULT_SOCKET_INVENTORY_MAX_SOCKETS: usize = 2_048;
/// Hard ceiling on socket rows retained by one system socket-inventory scan.
pub const MAX_SOCKET_INVENTORY_SOCKETS: usize = 8_192;
/// Default wall-clock budget for one system socket-inventory scan.
pub const DEFAULT_SOCKET_INVENTORY_TIMEOUT_MS: u64 = 2_000;
/// Hard ceiling on the wall-clock budget for one system socket-inventory scan.
pub const MAX_SOCKET_INVENTORY_TIMEOUT_MS: u64 = 10_000;

/// Caller-supplied bounds for one system-wide socket-inventory scan.
///
/// The provider clamps hostile values with [`Self::hardened`] before any
/// procfs read so one request can never enumerate an unbounded process tree
/// or socket table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocketInventoryScanBounds {
    /// Maximum numeric process directories inspected.
    pub max_processes: usize,
    /// Maximum socket rows retained across processes and host listeners.
    pub max_sockets: usize,
    /// Wall-clock budget in milliseconds.
    pub timeout_ms: u64,
}

impl Default for SocketInventoryScanBounds {
    fn default() -> Self {
        Self {
            max_processes: DEFAULT_SOCKET_INVENTORY_MAX_PROCESSES,
            max_sockets: DEFAULT_SOCKET_INVENTORY_MAX_SOCKETS,
            timeout_ms: DEFAULT_SOCKET_INVENTORY_TIMEOUT_MS,
        }
    }
}

impl SocketInventoryScanBounds {
    /// Clamp every field into its supported range.
    #[must_use]
    pub fn hardened(self) -> Self {
        Self {
            max_processes: self.max_processes.clamp(1, MAX_SOCKET_INVENTORY_PROCESSES),
            max_sockets: self.max_sockets.clamp(1, MAX_SOCKET_INVENTORY_SOCKETS),
            timeout_ms: self.timeout_ms.clamp(1, MAX_SOCKET_INVENTORY_TIMEOUT_MS),
        }
    }
}

pub(super) fn contains_case_insensitive(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}
