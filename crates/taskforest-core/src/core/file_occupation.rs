//! Read-only file-occupation reverse lookup, file locks, and deleted-but-held
//! ghost-file audit (DIAG-0903).
//!
//! The module is a pure projection over facts a platform provider already
//! collected. It never reads procfs, performs an OS write, closes a handle, or
//! kills a process. A reverse lookup can only report a confirmed no-match when
//! the underlying scan was fully observed; permission denials, missing
//! observations, unsupported sources, external blocks, truncated scans, and
//! cancelled or timed-out scans all remain typed and yield an explicit partial
//! (or unavailable) result with the failing process/handle/lock source.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::failure::FailureKind;
use crate::core::process::identity::ProcessLiveKey;

/// Default bound on matches returned by one occupation query.
pub const DEFAULT_FILE_OCCUPATION_QUERY_LIMIT: usize = 256;
/// Hard ceiling on matches returned by one occupation query.
pub const MAX_FILE_OCCUPATION_QUERY_LIMIT: usize = 1_024;
/// Default bound on processes visited by one occupation scan.
pub const DEFAULT_FILE_OCCUPATION_MAX_PROCESSES: usize = 4_096;
/// Hard ceiling on processes visited by one occupation scan.
pub const MAX_FILE_OCCUPATION_MAX_PROCESSES: usize = 16_384;
/// Default bound on handles visited per process.
pub const DEFAULT_FILE_OCCUPATION_MAX_HANDLES_PER_PROCESS: usize = 1_024;
/// Hard ceiling on handles visited per process.
pub const MAX_FILE_OCCUPATION_MAX_HANDLES_PER_PROCESS: usize = 4_096;
/// Default bound on stored readlink target characters.
pub const DEFAULT_FILE_OCCUPATION_MAX_PATH_CHARS: usize = 4_096;
/// Hard ceiling on stored readlink target characters.
pub const MAX_FILE_OCCUPATION_MAX_PATH_CHARS: usize = 16_384;
/// Default wall-clock budget for one occupation scan.
pub const DEFAULT_FILE_OCCUPATION_TIMEOUT_MS: u64 = 2_000;
/// Hard ceiling on the occupation-scan wall-clock budget.
pub const MAX_FILE_OCCUPATION_TIMEOUT_MS: u64 = 10_000;

/// Cooperative cancellation token handed to an occupation scan. The provider
/// polls [`Self::is_cancelled`] between bounded process/handle units and
/// returns a typed cancelled scan with the partial prefix already collected.
#[derive(Clone, Debug, Default)]
pub struct FileOccupationCancelToken {
    cancelled: Arc<AtomicBool>,
}

impl FileOccupationCancelToken {
    /// Create a fresh, uncancelled token.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Request cancellation; safe to call from any thread.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    /// Whether cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}

/// Bounded scan policy. Providers clamp hostile values with [`Self::hardened`]
/// before reading any process or handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOccupationScanBounds {
    /// Maximum process directories visited.
    pub max_processes: usize,
    /// Maximum handles visited per process.
    pub max_handles_per_process: usize,
    /// Maximum characters stored for one readlink target.
    pub max_path_chars: usize,
    /// Wall-clock budget; `0` is an explicit already-expired budget.
    pub timeout_ms: u64,
}

impl Default for FileOccupationScanBounds {
    fn default() -> Self {
        Self {
            max_processes: DEFAULT_FILE_OCCUPATION_MAX_PROCESSES,
            max_handles_per_process: DEFAULT_FILE_OCCUPATION_MAX_HANDLES_PER_PROCESS,
            max_path_chars: DEFAULT_FILE_OCCUPATION_MAX_PATH_CHARS,
            timeout_ms: DEFAULT_FILE_OCCUPATION_TIMEOUT_MS,
        }
    }
}

impl FileOccupationScanBounds {
    /// Clamp every field to the hard ceilings owned by core.
    #[must_use]
    pub fn hardened(self) -> Self {
        Self {
            max_processes: self
                .max_processes
                .clamp(1, MAX_FILE_OCCUPATION_MAX_PROCESSES),
            max_handles_per_process: self
                .max_handles_per_process
                .clamp(1, MAX_FILE_OCCUPATION_MAX_HANDLES_PER_PROCESS),
            max_path_chars: self
                .max_path_chars
                .clamp(1, MAX_FILE_OCCUPATION_MAX_PATH_CHARS),
            timeout_ms: self.timeout_ms.min(MAX_FILE_OCCUPATION_TIMEOUT_MS),
        }
    }
}

/// Whether a query matches one exact path or the subtree below a directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OccupationPathScope {
    /// Match the normalized path exactly.
    Exact,
    /// Match the normalized path or any descendant below it.
    DirectorySubtree,
}

/// Reverse-lookup criteria over an occupation snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOccupationQuery {
    /// Path to look up; a trailing ` (deleted)` marker is ignored.
    pub path: String,
    /// Exact-file or directory-subtree matching.
    pub scope: OccupationPathScope,
    /// Restrict matches to one mount-namespace inode when supplied.
    #[serde(default)]
    pub mount_namespace_inode: Option<u64>,
    /// Whether deleted-but-held ghost handles are included.
    #[serde(default = "default_include_ghosts")]
    pub include_ghosts: bool,
    /// Requested match bound; clamped to [`MAX_FILE_OCCUPATION_QUERY_LIMIT`].
    #[serde(default = "default_query_limit")]
    pub limit: usize,
}

const fn default_include_ghosts() -> bool {
    true
}

const fn default_query_limit() -> usize {
    DEFAULT_FILE_OCCUPATION_QUERY_LIMIT
}

impl FileOccupationQuery {
    /// Effective match bound after clamping.
    #[must_use]
    pub fn effective_limit(&self) -> usize {
        self.limit.min(MAX_FILE_OCCUPATION_QUERY_LIMIT)
    }
}

/// Split a verbatim readlink target into its path and ` (deleted)` marker.
#[must_use]
pub fn split_deleted_suffix(raw: &str) -> (&str, bool) {
    match raw.strip_suffix(" (deleted)") {
        Some(stripped) => (stripped, true),
        None => (raw, false),
    }
}

/// Lexically normalize a path for occupation comparison.
///
/// The helper strips one trailing ` (deleted)` marker, collapses repeated
/// separators, resolves `.` and `..` without touching the filesystem, and
/// preserves absolute versus relative form. Empty input, NUL bytes, and a bare
/// deleted marker yield `None` rather than a fabricated path.
#[must_use]
pub fn normalize_occupation_path(raw: &str) -> Option<String> {
    let (stripped, _) = split_deleted_suffix(raw);
    if stripped.is_empty() || stripped.contains('\0') {
        return None;
    }
    let absolute = stripped.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in stripped.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if matches!(parts.last(), Some(last) if *last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    if absolute {
        Some(format!("/{joined}"))
    } else if joined.is_empty() {
        Some(".".to_owned())
    } else {
        Some(joined)
    }
}

fn matches_normalized(candidate: &str, query: &str, scope: OccupationPathScope) -> bool {
    match scope {
        OccupationPathScope::Exact => candidate == query,
        OccupationPathScope::DirectorySubtree => {
            if query == "/" {
                candidate.starts_with('/')
            } else {
                candidate == query
                    || candidate
                        .strip_prefix(query)
                        .is_some_and(|rest| rest.starts_with('/'))
            }
        }
    }
}

/// Provider-neutral process identity attached to one occupation observation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OccupationProcessIdentity {
    /// Process identifier.
    pub pid: u32,
    /// Provider-issued start token when observed; never fabricated.
    #[serde(default)]
    pub start_token: Option<u64>,
    /// Process display name when available.
    #[serde(default)]
    pub process_name: Option<String>,
}

impl OccupationProcessIdentity {
    /// Build an identity from observed fields.
    #[must_use]
    pub fn new(pid: u32, start_token: Option<u64>, process_name: Option<String>) -> Self {
        Self {
            pid,
            start_token,
            process_name,
        }
    }

    /// Validated live key when both PID and a non-zero start token exist.
    #[must_use]
    pub fn live_key(&self) -> Option<ProcessLiveKey> {
        self.start_token
            .and_then(|token| ProcessLiveKey::new(self.pid, token))
    }
}

/// Relation of one process mount namespace to the host baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MountNamespaceRelation {
    /// Both inodes were observed and match.
    Host,
    /// Both inodes were observed and differ.
    Isolated,
    /// At least one inode was not observed.
    Unknown,
}

/// Mount-namespace and root hints attached to one process observation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub struct ProcessMountView {
    /// Process mount-namespace inode (`/proc/<pid>/ns/mnt`).
    #[serde(default)]
    pub namespace_inode: Option<u64>,
    /// Host PID 1 mount-namespace inode baseline.
    #[serde(default)]
    pub host_namespace_inode: Option<u64>,
    /// `/proc/<pid>/root` symlink target when observed.
    #[serde(default)]
    pub root_path: Option<String>,
    /// Filesystem type of the process root mount from `mountinfo`.
    #[serde(default)]
    pub root_fs_type: Option<String>,
}

impl ProcessMountView {
    /// Compare the observed namespace inode with the host baseline.
    #[must_use]
    pub const fn relation(&self) -> MountNamespaceRelation {
        match (self.namespace_inode, self.host_namespace_inode) {
            (Some(process), Some(host)) if process == host => MountNamespaceRelation::Host,
            (Some(_), Some(_)) => MountNamespaceRelation::Isolated,
            _ => MountNamespaceRelation::Unknown,
        }
    }
}

/// One native handle number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OccupationHandle {
    /// POSIX/Linux file descriptor.
    FileDescriptor(u32),
    /// Windows handle number.
    WindowsHandle(u64),
    /// Any other provider handle family.
    Other(u64),
}

impl OccupationHandle {
    /// The descriptor number when this is a file descriptor.
    #[must_use]
    pub const fn fd(&self) -> Option<u32> {
        match self {
            Self::FileDescriptor(fd) => Some(*fd),
            Self::WindowsHandle(_) | Self::Other(_) => None,
        }
    }
}

/// Coarse classification of one handle target.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum OccupationTargetKind {
    /// Path-like target (file, directory, ...).
    Path,
    /// Kernel socket target.
    Socket,
    /// Pipe or FIFO target.
    Pipe,
    /// Device node path.
    Device,
    /// Anonymous kernel inode (`anon_inode:*`, `memfd:*`).
    Anonymous,
    /// Any other or unclassified target.
    #[default]
    Other,
}

/// One handle observation, including typed per-handle failures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileHandleObservation {
    /// Native handle number.
    pub handle: OccupationHandle,
    /// Observation state for this handle.
    pub state: DiagnosticEvidenceState,
    /// Verbatim readlink target when observed.
    #[serde(default)]
    pub raw_target: Option<String>,
    /// Normalized path (deleted suffix stripped) for path-like targets.
    #[serde(default)]
    pub normalized_path: Option<String>,
    /// Whether the target was unlinked while still held.
    #[serde(default)]
    pub ghost: bool,
    /// Coarse target classification.
    #[serde(default)]
    pub kind: OccupationTargetKind,
}

/// One process's file-occupation observation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessFileObservation {
    /// Identity bound before and after collection.
    pub identity: OccupationProcessIdentity,
    /// Mount-namespace and root hints.
    #[serde(default)]
    pub mount: ProcessMountView,
    /// Process-level observation state (e.g. `PermissionDenied` on `fd`).
    pub state: DiagnosticEvidenceState,
    /// Observed handles (including per-handle failures) in provider order.
    #[serde(default)]
    pub handles: Vec<FileHandleObservation>,
    /// Handles omitted by the per-process bound or cancellation.
    #[serde(default)]
    pub omitted_handles: u64,
}

/// Whether a lock row is held or waiting blocked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileLockStatus {
    /// Lock is currently held.
    Held,
    /// Lock request is blocked waiting for a conflicting lock.
    Blocked,
}

/// One typed file-lock row parsed from `/proc/locks` or supplied by a provider.
/// `lock_type`/`class`/`mode` preserve the kernel tokens verbatim.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FileLockEntry {
    /// Kernel lock id token without its trailing colon.
    pub lock_id: String,
    /// Lock type token (`POSIX`, `FLOCK`, `OFDLCK`, ...).
    pub lock_type: String,
    /// Lock class token (`ADVISORY`, `MANDATORY`).
    pub class: String,
    /// Access mode token (`READ`, `WRITE`).
    pub mode: String,
    /// Held or blocked status.
    pub status: FileLockStatus,
    /// Owning PID; `None` for open-file-description locks (`-1`) or absent.
    #[serde(default)]
    pub pid: Option<u32>,
    /// Device `major:minor` token.
    pub device: String,
    /// Locked inode.
    pub inode: u64,
    /// First locked byte.
    pub start: u64,
    /// Last locked byte; `None` is the kernel's `EOF`.
    #[serde(default)]
    pub end: Option<u64>,
}

/// Lock inventory with its own typed observation state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileLockInventory {
    /// Observation state of the lock source.
    pub state: DiagnosticEvidenceState,
    /// Lock rows, deterministically ordered by the provider.
    #[serde(default)]
    pub entries: Vec<FileLockEntry>,
}

impl Default for FileLockInventory {
    fn default() -> Self {
        Self {
            state: DiagnosticEvidenceState::MissingObservation,
            entries: Vec::new(),
        }
    }
}

/// Terminal status of one bounded scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileOccupationScanStatus {
    /// Scan exhausted its bounded inputs without truncation or cancellation.
    Complete,
    /// Scan stopped at a process, handle, or path bound.
    Truncated,
    /// Scan stopped because the cancellation token was set.
    Cancelled,
    /// Scan stopped because the wall-clock budget expired.
    TimedOut,
}

/// Bounded scan summary carried into every query result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOccupationScanSummary {
    /// Whether a provider actually performed a scan.
    pub performed: bool,
    /// Observation state of the root process table itself.
    #[serde(default = "default_missing_evidence")]
    pub root_state: DiagnosticEvidenceState,
    /// Terminal scan status.
    pub status: FileOccupationScanStatus,
    /// Process directories visited.
    pub processes_scanned: usize,
    /// Handles visited across processes.
    pub handles_scanned: usize,
    /// Processes omitted by the process bound or early stop.
    pub omitted_processes: u64,
    /// Handles omitted by the per-process bound or early stop.
    pub omitted_handles: u64,
    /// Paths omitted because they exceeded the character bound.
    pub truncated_paths: u64,
}

const fn default_missing_evidence() -> DiagnosticEvidenceState {
    DiagnosticEvidenceState::MissingObservation
}

impl Default for FileOccupationScanSummary {
    fn default() -> Self {
        Self {
            performed: false,
            root_state: DiagnosticEvidenceState::MissingObservation,
            status: FileOccupationScanStatus::Complete,
            processes_scanned: 0,
            handles_scanned: 0,
            omitted_processes: 0,
            omitted_handles: 0,
            truncated_paths: 0,
        }
    }
}

impl FileOccupationScanSummary {
    /// Whether the scan was performed and fully observed.
    #[must_use]
    pub const fn is_fully_observed(&self) -> bool {
        self.performed
            && self.root_state.is_observed()
            && self.omitted_processes == 0
            && self.omitted_handles == 0
            && self.truncated_paths == 0
            && matches!(self.status, FileOccupationScanStatus::Complete)
    }
}

/// Input snapshot for one occupation observation instant.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FileOccupationSnapshot {
    /// Caller-supplied observation instant.
    #[serde(default)]
    pub observed_at_ms: Option<u64>,
    /// Per-process handle observations.
    #[serde(default)]
    pub processes: Vec<ProcessFileObservation>,
    /// Kernel lock inventory.
    #[serde(default)]
    pub locks: FileLockInventory,
    /// Bounded scan summary.
    #[serde(default)]
    pub scan: FileOccupationScanSummary,
}

/// Which source produced one typed failure.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FileOccupationFailureSource {
    /// The process's handle directory could not be observed or identity moved.
    Process {
        /// Process identity at the time of failure.
        identity: OccupationProcessIdentity,
    },
    /// One handle inside an otherwise observed process failed.
    Handle {
        /// Owning process identity.
        identity: OccupationProcessIdentity,
        /// Failing handle number.
        handle: OccupationHandle,
    },
    /// The lock source was not observed.
    Locks,
    /// The scan was incomplete, cancelled, timed out, or never performed.
    Scan,
    /// The query path itself was invalid.
    Query,
}

/// One typed failure row explaining a partial or unavailable result.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FileOccupationFailure {
    /// Which source failed.
    pub source: FileOccupationFailureSource,
    /// Honest diagnostic state for that source.
    pub state: DiagnosticEvidenceState,
}

/// One confirmed handle holding a matching path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOccupationMatch {
    /// Owning process identity.
    pub process: OccupationProcessIdentity,
    /// Owning process mount-namespace view.
    pub mount: ProcessMountView,
    /// Handle number.
    pub handle: OccupationHandle,
    /// Verbatim readlink target.
    pub raw_target: String,
    /// Normalized path with any deleted suffix removed.
    pub normalized_path: String,
    /// Whether the target was unlinked while still held.
    pub ghost: bool,
    /// Coarse target classification.
    pub kind: OccupationTargetKind,
    /// Locks owned by the same process, when the lock source was observed.
    #[serde(default)]
    pub locks: Vec<FileLockEntry>,
}

/// Overall completeness verdict of one occupation query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileOccupationQueryAvailability {
    /// Every consulted source was observed and the scan completed.
    Complete,
    /// Some sources were observed and at least one failed or was truncated.
    Partial,
    /// No process source could be observed, so even an empty match list is
    /// not a confirmed no-match.
    Unavailable,
}

/// Bounded query result with typed availability, failures, and scan summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOccupationQueryResult {
    /// Matching handles in deterministic order, truncated to `limit_applied`.
    pub matches: Vec<FileOccupationMatch>,
    /// Number of matching handles before the limit was applied.
    pub total_matched: usize,
    /// Effective match bound applied.
    pub limit_applied: usize,
    /// Whether matches were omitted by the query limit.
    pub truncated: bool,
    /// Overall completeness verdict.
    pub availability: FileOccupationQueryAvailability,
    /// Dominant evidence state (`Observed` only when complete).
    pub evidence: DiagnosticEvidenceState,
    /// Typed failures from processes, handles, locks, scan, or query.
    pub failures: Vec<FileOccupationFailure>,
    /// Bounded scan summary of the underlying snapshot.
    pub scan: FileOccupationScanSummary,
}

impl FileOccupationQueryResult {
    /// Whether the result is a confirmed no-match: an empty observed scan with
    /// no failures, no truncation, and complete availability.
    #[must_use]
    pub fn is_confirmed_no_match(&self) -> bool {
        self.matches.is_empty()
            && self.total_matched == 0
            && !self.truncated
            && self.availability == FileOccupationQueryAvailability::Complete
            && self.evidence == DiagnosticEvidenceState::Observed
    }
}

enum MatchFilter {
    Path {
        normalized: Option<String>,
        scope: OccupationPathScope,
        mount_namespace_inode: Option<u64>,
        include_ghosts: bool,
    },
    Ghosts,
}

impl MatchFilter {
    fn matches(&self, path: Option<&str>, ghost: bool, mount: &ProcessMountView) -> bool {
        match self {
            Self::Ghosts => ghost && path.is_some(),
            Self::Path {
                normalized,
                scope,
                mount_namespace_inode,
                include_ghosts,
            } => {
                if ghost && !include_ghosts {
                    return false;
                }
                if !mount_namespace_inode.is_none_or(|inode| mount.namespace_inode == Some(inode)) {
                    return false;
                }
                let (Some(candidate), Some(query)) = (path, normalized.as_deref()) else {
                    return false;
                };
                matches_normalized(candidate, query, *scope)
            }
        }
    }

    fn is_invalid_query(&self) -> bool {
        matches!(
            self,
            Self::Path {
                normalized: None,
                ..
            }
        )
    }
}

impl FileOccupationSnapshot {
    /// Reverse-lookup handles holding a file or a directory subtree.
    #[must_use]
    pub fn reverse_lookup(&self, query: &FileOccupationQuery) -> FileOccupationQueryResult {
        let normalized = normalize_occupation_path(&query.path);
        self.evaluate(
            MatchFilter::Path {
                normalized,
                scope: query.scope,
                mount_namespace_inode: query.mount_namespace_inode,
                include_ghosts: query.include_ghosts,
            },
            query.effective_limit(),
        )
    }

    /// Convenience reverse lookup by path, scope, and match limit.
    #[must_use]
    pub fn lookup_path(
        &self,
        path: &str,
        scope: OccupationPathScope,
        limit: usize,
    ) -> FileOccupationQueryResult {
        self.reverse_lookup(&FileOccupationQuery {
            path: path.to_owned(),
            scope,
            mount_namespace_inode: None,
            include_ghosts: true,
            limit,
        })
    }

    /// Audit every observed deleted-but-held ghost handle in the snapshot.
    #[must_use]
    pub fn ghost_audit(&self, limit: usize) -> FileOccupationQueryResult {
        self.evaluate(
            MatchFilter::Ghosts,
            limit.min(MAX_FILE_OCCUPATION_QUERY_LIMIT),
        )
    }

    fn locks_for_pid(&self, pid: u32) -> Vec<FileLockEntry> {
        if self.locks.state != DiagnosticEvidenceState::Observed {
            return Vec::new();
        }
        let mut locks: Vec<FileLockEntry> = self
            .locks
            .entries
            .iter()
            .filter(|lock| lock.pid == Some(pid))
            .cloned()
            .collect();
        locks.sort();
        locks
    }

    fn evaluate(&self, filter: MatchFilter, limit: usize) -> FileOccupationQueryResult {
        let mut failures: Vec<FileOccupationFailure> = Vec::new();
        let mut matches: Vec<FileOccupationMatch> = Vec::new();
        let mut observed_processes = 0_usize;

        if !self.scan.is_fully_observed() {
            let state = if !self.scan.performed {
                DiagnosticEvidenceState::MissingObservation
            } else if self.scan.status == FileOccupationScanStatus::TimedOut {
                DiagnosticEvidenceState::ExternalBlocked
            } else if self.scan.root_state != DiagnosticEvidenceState::Observed {
                self.scan.root_state
            } else {
                DiagnosticEvidenceState::MissingObservation
            };
            failures.push(FileOccupationFailure {
                source: FileOccupationFailureSource::Scan,
                state,
            });
        }
        if filter.is_invalid_query() {
            failures.push(FileOccupationFailure {
                source: FileOccupationFailureSource::Query,
                state: DiagnosticEvidenceState::MissingObservation,
            });
        }
        if self.locks.state != DiagnosticEvidenceState::Observed {
            failures.push(FileOccupationFailure {
                source: FileOccupationFailureSource::Locks,
                state: self.locks.state,
            });
        }

        for process in &self.processes {
            if process.state == DiagnosticEvidenceState::Observed {
                observed_processes += 1;
            } else {
                failures.push(FileOccupationFailure {
                    source: FileOccupationFailureSource::Process {
                        identity: process.identity.clone(),
                    },
                    state: process.state,
                });
            }
            for handle in &process.handles {
                if handle.state != DiagnosticEvidenceState::Observed {
                    failures.push(FileOccupationFailure {
                        source: FileOccupationFailureSource::Handle {
                            identity: process.identity.clone(),
                            handle: handle.handle,
                        },
                        state: handle.state,
                    });
                    continue;
                }
                let path = handle.normalized_path.as_deref();
                if !filter.matches(path, handle.ghost, &process.mount) {
                    continue;
                }
                let (Some(raw_target), Some(normalized_path)) =
                    (handle.raw_target.as_deref(), path)
                else {
                    continue;
                };
                matches.push(FileOccupationMatch {
                    process: process.identity.clone(),
                    mount: process.mount.clone(),
                    handle: handle.handle,
                    raw_target: raw_target.to_owned(),
                    normalized_path: normalized_path.to_owned(),
                    ghost: handle.ghost,
                    kind: handle.kind,
                    locks: self.locks_for_pid(process.identity.pid),
                });
            }
        }

        matches.sort_by(|left, right| {
            left.normalized_path
                .cmp(&right.normalized_path)
                .then_with(|| left.ghost.cmp(&right.ghost))
                .then_with(|| left.process.cmp(&right.process))
                .then_with(|| left.mount.cmp(&right.mount))
                .then_with(|| left.handle.cmp(&right.handle))
                .then_with(|| left.raw_target.cmp(&right.raw_target))
                .then_with(|| left.locks.cmp(&right.locks))
        });
        failures.sort();
        failures.dedup();

        let total_matched = matches.len();
        matches.truncate(limit);
        let truncated = total_matched > limit;

        let zero_process_complete = self.processes.is_empty()
            && self.scan.performed
            && self.scan.root_state.is_observed()
            && self.scan.status == FileOccupationScanStatus::Complete
            && self.scan.omitted_processes == 0;
        let process_source_observed = observed_processes > 0 || zero_process_complete;
        let complete = failures.is_empty()
            && self.scan.is_fully_observed()
            && self.locks.state == DiagnosticEvidenceState::Observed;
        let (availability, evidence) = if complete {
            (
                FileOccupationQueryAvailability::Complete,
                DiagnosticEvidenceState::Observed,
            )
        } else {
            let state = dominant_failure_state(&failures)
                .unwrap_or(DiagnosticEvidenceState::MissingObservation);
            if process_source_observed {
                (FileOccupationQueryAvailability::Partial, state)
            } else {
                (FileOccupationQueryAvailability::Unavailable, state)
            }
        };

        FileOccupationQueryResult {
            matches,
            total_matched,
            limit_applied: limit,
            truncated,
            availability,
            evidence,
            failures,
            scan: self.scan,
        }
    }
}

fn dominant_failure_state(failures: &[FileOccupationFailure]) -> Option<DiagnosticEvidenceState> {
    let representative = |state: DiagnosticEvidenceState| match state {
        DiagnosticEvidenceState::Observed => None,
        DiagnosticEvidenceState::MissingObservation => Some(FailureKind::IdentityChanged),
        DiagnosticEvidenceState::PermissionDenied => Some(FailureKind::PermissionDenied),
        DiagnosticEvidenceState::Unsupported => Some(FailureKind::Unsupported),
        DiagnosticEvidenceState::ExternalBlocked => Some(FailureKind::TemporarilyUnavailable),
    };
    failures
        .iter()
        .filter_map(|failure| representative(failure.state))
        .fold(None, |current, candidate| {
            Some(FailureKind::strongest(current, candidate))
        })
        .map(DiagnosticEvidenceState::from_failure_kind)
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_file_occupation_tests.rs"]
mod tests;
