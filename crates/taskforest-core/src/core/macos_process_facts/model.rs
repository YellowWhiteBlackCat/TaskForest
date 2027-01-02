//! Core data model for macOS process open-files, sockets, and file locks.
//!
//! Every type here is a pure value with typed unavailable/redacted/failure
//! markers; no type reads the filesystem, OS API, command, or clock.

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::file_occupation::{
    FileHandleObservation, FileLockEntry, FileLockStatus, OccupationHandle, OccupationTargetKind,
    normalize_occupation_path,
};
use crate::core::process::identity::ProcessLiveKey;
use crate::core::process_telemetry::{ProcessConnection, ProcessIdentity};

/// Which read-only macOS source produced one fact list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacosFactSourceKind {
    /// Open file descriptors (`lsof -nP -p` / `proc_pidinfo`).
    OpenFiles,
    /// Socket endpoints and connections (`lsof -nP -i` / `proc_pidinfo`).
    Sockets,
    /// Advisory file locks (`lsof` lock suffix).
    Locks,
}

impl MacosFactSourceKind {
    /// Stable machine token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::OpenFiles => "open_files",
            Self::Sockets => "sockets",
            Self::Locks => "locks",
        }
    }
}

/// Typed per-source outcome for one macOS fact source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacosSourceOutcome {
    /// Source observed with at least one row and no degradation.
    Observed,
    /// Source observed completely and confirmed empty.
    ObservedEmpty,
    /// Source returned usable rows while some lines were malformed or bounded.
    Partial,
    /// Access was refused by OS permissions.
    PermissionDenied,
    /// The target is a restricted/system process the read-only path cannot inspect.
    SystemProcessRestricted,
    /// No safe macOS source exists for this fact family.
    Unsupported,
    /// Input was malformed (or bounded out) with no usable rows.
    Malformed,
}

impl MacosSourceOutcome {
    /// Stable machine token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::ObservedEmpty => "observed_empty",
            Self::Partial => "partial",
            Self::PermissionDenied => "permission_denied",
            Self::SystemProcessRestricted => "system_process_restricted",
            Self::Unsupported => "unsupported",
            Self::Malformed => "malformed",
        }
    }

    /// Whether this is a complete observation (possibly an observed empty list).
    #[must_use]
    pub const fn is_observed(self) -> bool {
        matches!(self, Self::Observed | Self::ObservedEmpty)
    }

    /// Whether this outcome carries usable rows (complete or partial).
    #[must_use]
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Observed | Self::ObservedEmpty | Self::Partial)
    }

    /// Whether this is an authoritative observed empty list.
    #[must_use]
    pub const fn is_empty_observed(self) -> bool {
        matches!(self, Self::ObservedEmpty)
    }

    /// Fold this outcome into the shared diagnostic evidence vocabulary.
    ///
    /// `Partial` keeps usable rows, so its evidence state is `Observed`; the
    /// native snapshot retains the partial marker separately. A malformed
    /// provider answer is an external/provider fault, not an empty list.
    #[must_use]
    pub const fn evidence_state(self) -> DiagnosticEvidenceState {
        match self {
            Self::Observed | Self::ObservedEmpty | Self::Partial => {
                DiagnosticEvidenceState::Observed
            }
            Self::PermissionDenied | Self::SystemProcessRestricted => {
                DiagnosticEvidenceState::PermissionDenied
            }
            Self::Unsupported => DiagnosticEvidenceState::Unsupported,
            Self::Malformed => DiagnosticEvidenceState::ExternalBlocked,
        }
    }
}

/// One source snapshot: typed outcome, bounded rows, and parse degradation flags.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "T: Serialize", deserialize = "T: Deserialize<'de>"))]
pub struct MacosSourceSnapshot<T> {
    /// Which source this snapshot came from.
    pub kind: MacosFactSourceKind,
    /// Typed per-source outcome.
    pub outcome: MacosSourceOutcome,
    /// Deterministically ordered rows retained for this source.
    #[serde(default)]
    pub rows: Vec<T>,
    /// Lines rejected as malformed while parsing.
    #[serde(default)]
    pub malformed_lines: usize,
    /// Whether input, paths, or rows were bounded/truncated.
    #[serde(default)]
    pub truncated: bool,
}

impl<T> MacosSourceSnapshot<T> {
    /// Build a parse snapshot, enforcing the row ceiling and deriving the
    /// observed/empty/partial/malformed outcome from the retained state.
    #[must_use]
    pub fn from_parse(
        kind: MacosFactSourceKind,
        mut rows: Vec<T>,
        max_rows: usize,
        malformed_lines: usize,
        truncated: bool,
    ) -> Self {
        let max_rows = max_rows.max(1);
        let mut truncated = truncated;
        if rows.len() > max_rows {
            rows.truncate(max_rows);
            truncated = true;
        }
        let mut snapshot = Self {
            kind,
            outcome: MacosSourceOutcome::ObservedEmpty,
            rows,
            malformed_lines,
            truncated,
        };
        snapshot.recompute_parse_outcome();
        snapshot
    }

    /// A complete observed source with rows (possibly empty).
    #[must_use]
    pub fn observed(kind: MacosFactSourceKind, rows: Vec<T>) -> Self {
        Self::from_parse(kind, rows, usize::MAX, 0, false)
    }

    /// A complete observed empty source.
    #[must_use]
    pub fn observed_empty(kind: MacosFactSourceKind) -> Self {
        Self::from_parse(kind, Vec::new(), usize::MAX, 0, false)
    }

    /// A source with usable rows and parse degradation.
    #[must_use]
    pub fn partial(
        kind: MacosFactSourceKind,
        rows: Vec<T>,
        malformed_lines: usize,
        truncated: bool,
    ) -> Self {
        let malformed_lines = if malformed_lines == 0 && !truncated {
            1
        } else {
            malformed_lines
        };
        Self::from_parse(kind, rows, usize::MAX, malformed_lines, truncated)
    }

    /// A source refused by OS permissions; the row list is empty, never observed-empty.
    #[must_use]
    pub fn permission_denied(kind: MacosFactSourceKind) -> Self {
        Self::failure(kind, MacosSourceOutcome::PermissionDenied)
    }

    /// A restricted/system process source; the row list is empty, never observed-empty.
    #[must_use]
    pub fn system_process_restricted(kind: MacosFactSourceKind) -> Self {
        Self::failure(kind, MacosSourceOutcome::SystemProcessRestricted)
    }

    /// A source with no safe macOS path; the row list is empty, never observed-empty.
    #[must_use]
    pub fn unsupported(kind: MacosFactSourceKind) -> Self {
        Self::failure(kind, MacosSourceOutcome::Unsupported)
    }

    /// A malformed source with no usable rows.
    #[must_use]
    pub fn malformed(kind: MacosFactSourceKind, malformed_lines: usize) -> Self {
        Self {
            kind,
            outcome: MacosSourceOutcome::Malformed,
            rows: Vec::new(),
            malformed_lines: malformed_lines.max(1),
            truncated: false,
        }
    }

    fn failure(kind: MacosFactSourceKind, outcome: MacosSourceOutcome) -> Self {
        Self {
            kind,
            outcome,
            rows: Vec::new(),
            malformed_lines: 0,
            truncated: false,
        }
    }

    fn recompute_parse_outcome(&mut self) {
        if matches!(
            self.outcome,
            MacosSourceOutcome::PermissionDenied
                | MacosSourceOutcome::SystemProcessRestricted
                | MacosSourceOutcome::Unsupported
        ) {
            return;
        }
        let degraded = self.malformed_lines > 0 || self.truncated;
        self.outcome = match (self.rows.is_empty(), degraded) {
            (true, false) => MacosSourceOutcome::ObservedEmpty,
            (false, false) => MacosSourceOutcome::Observed,
            (false, true) => MacosSourceOutcome::Partial,
            (true, true) => MacosSourceOutcome::Malformed,
        };
    }

    pub(super) fn enforce_row_bound(&mut self, max_rows: usize) {
        let max_rows = max_rows.max(1);
        if self.rows.len() > max_rows {
            self.rows.truncate(max_rows);
            self.truncated = true;
            self.recompute_parse_outcome();
        }
    }

    /// Whether this source produced usable rows (complete or partial).
    #[must_use]
    pub fn is_available(&self) -> bool {
        self.outcome.is_available()
    }

    /// Whether this is an authoritative observed empty list.
    #[must_use]
    pub fn is_empty_observed(&self) -> bool {
        self.outcome.is_empty_observed()
    }

    /// Whether this source has usable rows with parse degradation.
    #[must_use]
    pub fn is_partial(&self) -> bool {
        self.is_available() && (self.malformed_lines > 0 || self.truncated)
    }

    /// Fold this source's outcome into diagnostic evidence.
    #[must_use]
    pub const fn evidence_state(&self) -> DiagnosticEvidenceState {
        self.outcome.evidence_state()
    }
}

/// Typed identity failure; every projection fails closed on these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MacosProcessIdentityError {
    /// PID zero cannot identify a process.
    InvalidPid,
    /// Start token zero/missing cannot bind the process incarnation.
    MissingStartToken,
    /// Observed PID differs from the expected identity.
    PidMismatch {
        /// Expected PID.
        expected: u32,
        /// Observed PID.
        observed: u32,
    },
    /// Observed start token differs from the expected identity.
    StartTokenMismatch {
        /// Expected start token.
        expected: u64,
        /// Observed start token.
        observed: u64,
    },
}

impl MacosProcessIdentityError {
    /// Stable machine token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::InvalidPid => "invalid_pid",
            Self::MissingStartToken => "missing_start_token",
            Self::PidMismatch { .. } => "pid_mismatch",
            Self::StartTokenMismatch { .. } => "start_token_mismatch",
        }
    }
}

/// Exact macOS process identity bound to PID + start token.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MacosProcessIdentity {
    /// Process identifier.
    pub pid: u32,
    /// Provider-issued start token; zero is invalid and fails closed.
    pub start_token: u64,
    /// Process display name when available.
    #[serde(default)]
    pub process_name: Option<String>,
}

impl MacosProcessIdentity {
    /// Build an identity from observed fields.
    #[must_use]
    pub fn new(pid: u32, start_token: u64, process_name: Option<String>) -> Self {
        Self {
            pid,
            start_token,
            process_name,
        }
    }

    /// Build from a provider-neutral process identity plus an optional display name.
    #[must_use]
    pub fn from_process_identity(identity: ProcessIdentity, process_name: Option<String>) -> Self {
        Self {
            pid: identity.pid,
            start_token: identity.start_token,
            process_name,
        }
    }

    /// Validate this identity into a live key, failing closed on zero PID/token.
    pub fn live_key(&self) -> Result<ProcessLiveKey, MacosProcessIdentityError> {
        if self.pid == 0 {
            return Err(MacosProcessIdentityError::InvalidPid);
        }
        if self.start_token == 0 {
            return Err(MacosProcessIdentityError::MissingStartToken);
        }
        ProcessLiveKey::new(self.pid, self.start_token)
            .ok_or(MacosProcessIdentityError::MissingStartToken)
    }

    /// Validate this identity against an expected identity; any mismatch fails closed.
    pub fn validate_against(
        &self,
        expected: ProcessIdentity,
    ) -> Result<ProcessLiveKey, MacosProcessIdentityError> {
        if self.pid == 0 || expected.pid == 0 {
            return Err(MacosProcessIdentityError::InvalidPid);
        }
        if self.start_token == 0 || expected.start_token == 0 {
            return Err(MacosProcessIdentityError::MissingStartToken);
        }
        if self.pid != expected.pid {
            return Err(MacosProcessIdentityError::PidMismatch {
                expected: expected.pid,
                observed: self.pid,
            });
        }
        if self.start_token != expected.start_token {
            return Err(MacosProcessIdentityError::StartTokenMismatch {
                expected: expected.start_token,
                observed: self.start_token,
            });
        }
        self.live_key()
    }
}

/// Coarse open-file descriptor classification on macOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacosOpenFileKind {
    /// Regular file.
    RegularFile,
    /// Directory.
    Directory,
    /// Socket descriptor.
    Socket,
    /// Pipe or FIFO.
    Pipe,
    /// Character or block device.
    Device,
    /// Other kernel object.
    Other,
    /// Kind could not be classified.
    Unknown,
}

impl MacosOpenFileKind {
    /// Stable machine token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RegularFile => "regular_file",
            Self::Directory => "directory",
            Self::Socket => "socket",
            Self::Pipe => "pipe",
            Self::Device => "device",
            Self::Other => "other",
            Self::Unknown => "unknown",
        }
    }

    /// Whether this descriptor is a socket.
    #[must_use]
    pub const fn is_socket(self) -> bool {
        matches!(self, Self::Socket)
    }

    const fn occupation_target_kind(self) -> OccupationTargetKind {
        match self {
            Self::RegularFile | Self::Directory => OccupationTargetKind::Path,
            Self::Socket => OccupationTargetKind::Socket,
            Self::Pipe => OccupationTargetKind::Pipe,
            Self::Device => OccupationTargetKind::Device,
            Self::Other | Self::Unknown => OccupationTargetKind::Other,
        }
    }
}

/// Path value of one macOS fact: observed, explicitly redacted, or unavailable.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "state", content = "path", rename_all = "snake_case")]
pub enum MacosFilePath {
    /// Observed path text (verbatim from the source).
    Observed(String),
    /// Path intentionally withheld by redaction.
    Redacted,
    /// Path could not be obtained.
    Unavailable,
}

impl MacosFilePath {
    /// Observed path constructor.
    #[must_use]
    pub fn observed(path: impl Into<String>) -> Self {
        Self::Observed(path.into())
    }

    /// Observed path text when present.
    #[must_use]
    pub fn as_path(&self) -> Option<&str> {
        match self {
            Self::Observed(path) => Some(path),
            Self::Redacted | Self::Unavailable => None,
        }
    }

    /// Lexically normalized path for reverse-lookup matching.
    #[must_use]
    pub fn normalized_path(&self) -> Option<String> {
        self.as_path().and_then(normalize_occupation_path)
    }

    /// Whether a path was observed.
    #[must_use]
    pub const fn is_observed(&self) -> bool {
        matches!(self, Self::Observed(_))
    }

    /// Whether the path was redacted.
    #[must_use]
    pub const fn is_redacted(&self) -> bool {
        matches!(self, Self::Redacted)
    }

    /// Whether the path was unavailable.
    #[must_use]
    pub const fn is_unavailable(&self) -> bool {
        matches!(self, Self::Unavailable)
    }
}

/// One macOS open file descriptor fact.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MacosOpenFileFact {
    /// Numeric descriptor when reported; `None` for lsof pseudo descriptors.
    #[serde(default)]
    pub fd: Option<u32>,
    /// Raw descriptor token when it is non-numeric (for example `cwd`, `txt`).
    #[serde(default)]
    pub descriptor: Option<String>,
    /// Coarse descriptor kind.
    pub kind: MacosOpenFileKind,
    /// Path or typed redacted/unavailable marker.
    pub path: MacosFilePath,
    /// Whether the path was unlinked while still held.
    #[serde(default)]
    pub deleted: bool,
    /// Socket inode when the descriptor is a socket.
    #[serde(default)]
    pub socket_inode: Option<u64>,
}

impl MacosOpenFileFact {
    /// Whether this descriptor is a socket.
    #[must_use]
    pub const fn is_socket(&self) -> bool {
        self.kind.is_socket()
    }

    /// Project into the shared file-occupation handle shape when a numeric fd exists.
    #[must_use]
    pub fn to_handle_observation(&self) -> Option<FileHandleObservation> {
        let fd = self.fd?;
        let (raw_target, normalized_path, ghost, state) = match &self.path {
            MacosFilePath::Observed(path) => {
                let normalized = normalize_occupation_path(path);
                let ghost = self.deleted || path.ends_with(" (deleted)");
                (
                    Some(path.clone()),
                    normalized,
                    ghost,
                    DiagnosticEvidenceState::Observed,
                )
            }
            MacosFilePath::Redacted => (
                None,
                None,
                false,
                DiagnosticEvidenceState::MissingObservation,
            ),
            MacosFilePath::Unavailable => {
                let state = if self.kind.is_socket() {
                    DiagnosticEvidenceState::Observed
                } else {
                    DiagnosticEvidenceState::MissingObservation
                };
                (None, None, false, state)
            }
        };
        Some(FileHandleObservation {
            handle: OccupationHandle::FileDescriptor(fd),
            state,
            raw_target,
            normalized_path,
            ghost,
            kind: self.kind.occupation_target_kind(),
        })
    }
}

/// One macOS socket endpoint/connection fact owned by the enclosing process identity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacosSocketFact {
    /// Owning descriptor when reported.
    #[serde(default)]
    pub fd: Option<u32>,
    /// Socket inode when reported.
    #[serde(default)]
    pub socket_inode: Option<u64>,
    /// Provider-neutral connection endpoints, state, transport, and family.
    pub connection: ProcessConnection,
}

impl MacosSocketFact {
    /// Local IP port when the local endpoint is an IP socket address.
    #[must_use]
    pub fn local_port(&self) -> Option<u16> {
        self.connection
            .local
            .as_socket_addr()
            .map(|address| address.port())
    }

    /// Remote IP port when the remote endpoint is an IP socket address.
    #[must_use]
    pub fn remote_port(&self) -> Option<u16> {
        self.connection
            .remote
            .as_socket_addr()
            .map(|address| address.port())
    }

    /// Bound local IP port for listener/connection attribution.
    #[must_use]
    pub fn bound_port(&self) -> Option<u16> {
        self.local_port()
    }

    /// Whether the connection state represents a listening socket.
    #[must_use]
    pub fn is_listener(&self) -> bool {
        self.connection.state.is_listening()
    }
}

/// File-lock mode parsed from an `lsof` lock suffix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacosFileLockKind {
    /// Shared read lock.
    Read,
    /// Exclusive write lock.
    Write,
    /// Combined read/write lock.
    ReadWrite,
    /// Whole-file `LOCK` marker.
    WholeFile,
    /// Unrecognized lock token retained as unknown.
    Unknown,
}

impl MacosFileLockKind {
    /// Stable machine token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::ReadWrite => "read_write",
            Self::WholeFile => "whole_file",
            Self::Unknown => "unknown",
        }
    }

    /// Legacy `FileLockEntry.mode` token.
    #[must_use]
    pub const fn mode_token(self) -> &'static str {
        match self {
            Self::Read => "READ",
            Self::Write => "WRITE",
            Self::ReadWrite => "READ_WRITE",
            Self::WholeFile => "LOCK",
            Self::Unknown => "UNKNOWN",
        }
    }

    /// Parse one `lsof` lock suffix (`LOCK`, `r`, `w`, `u`, case-insensitive).
    #[must_use]
    pub fn from_lsof_suffix(token: &str) -> Option<Self> {
        let token = token.trim();
        if token.is_empty() {
            return None;
        }
        if token.eq_ignore_ascii_case("LOCK") {
            return Some(Self::WholeFile);
        }
        match token {
            "r" | "R" => Some(Self::Read),
            "w" | "W" => Some(Self::Write),
            "u" | "U" => Some(Self::ReadWrite),
            _ => None,
        }
    }
}

/// Lock holder identity when available (PID always, start token when known).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MacosFileLockHolder {
    /// Holder PID.
    pub pid: u32,
    /// Provider start token when the holder is the observed process.
    #[serde(default)]
    pub start_token: Option<u64>,
    /// Holder process display name when available.
    #[serde(default)]
    pub process_name: Option<String>,
}

impl MacosFileLockHolder {
    /// Holder bound to a complete macOS process identity.
    #[must_use]
    pub fn from_identity(identity: &MacosProcessIdentity) -> Self {
        Self {
            pid: identity.pid,
            start_token: Some(identity.start_token),
            process_name: identity.process_name.clone(),
        }
    }

    /// Holder with PID only; the start token remains absent rather than fabricated.
    #[must_use]
    pub const fn from_pid(pid: u32) -> Self {
        Self {
            pid,
            start_token: None,
            process_name: None,
        }
    }

    /// Validated live key when PID and non-zero start token are both present.
    #[must_use]
    pub fn live_key(&self) -> Option<ProcessLiveKey> {
        self.start_token
            .and_then(|token| ProcessLiveKey::new(self.pid, token))
    }
}

/// One macOS file-lock fact.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MacosFileLockFact {
    /// Locked path or typed redacted/unavailable marker.
    pub path: MacosFilePath,
    /// Lock kind parsed from the source.
    pub kind: MacosFileLockKind,
    /// Holder identity when available.
    #[serde(default)]
    pub holder: Option<MacosFileLockHolder>,
    /// Descriptor carrying the lock when reported.
    #[serde(default)]
    pub fd: Option<u32>,
    /// Source lock identifier when reported.
    #[serde(default)]
    pub lock_id: Option<String>,
    /// First locked byte when reported.
    #[serde(default)]
    pub start: Option<u64>,
    /// Last locked byte when reported; `None` means unspecified/EOF.
    #[serde(default)]
    pub end: Option<u64>,
}

impl MacosFileLockFact {
    /// Project into the shared legacy lock row shape.
    ///
    /// Fields macOS `lsof` does not report (`device`, `inode`, byte range)
    /// stay empty/zero in this lossy compatibility projection; the native
    /// snapshot remains the authority for absent values.
    #[must_use]
    pub fn to_file_lock_entry(&self) -> FileLockEntry {
        let holder_pid = self.holder.as_ref().map(|holder| holder.pid);
        let fd = self.fd.map_or_else(|| "-".to_owned(), |fd| fd.to_string());
        let lock_id = self.lock_id.clone().unwrap_or_else(|| {
            format!(
                "macos:{}:{fd}:{}",
                holder_pid.map_or_else(|| "unknown".to_owned(), |pid| pid.to_string()),
                self.kind.as_str()
            )
        });
        FileLockEntry {
            lock_id,
            lock_type: "MACOS".to_owned(),
            class: "ADVISORY".to_owned(),
            mode: self.kind.mode_token().to_owned(),
            status: FileLockStatus::Held,
            pid: holder_pid,
            device: String::new(),
            inode: 0,
            start: self.start.unwrap_or(0),
            end: self.end,
        }
    }
}
