//! Typed Chrome Trace / Perfetto export intent, reducer, and non-blocking port.
//!
//! The frontend owns only this controller plus a [`TraceExportPort`]; document
//! construction, JSON encoding, and filesystem publication belong to the
//! app-host worker. Request identity and terminal authority stay in one
//! reducer so a late or duplicate completion cannot overwrite a newer state.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::{ProcessItem, SystemSnapshot};

use crate::path_contract::is_single_filename;
use crate::session_slot::SessionClose;

/// Maximum detail characters retained in a typed export error.
pub const MAX_TRACE_EXPORT_ERROR_CHARS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TraceExportRequestId(u64);

impl TraceExportRequestId {
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Renderer-neutral destination for one Chrome Trace JSON document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TraceExportTarget {
    /// One portable filename component written with a `.json` extension below
    /// the host worker's current directory.
    CurrentDirectory { stem: Arc<str> },
    /// An explicit user-selected file path used verbatim.
    FilePath(PathBuf),
}

impl TraceExportTarget {
    #[must_use]
    pub fn current_directory(stem: impl Into<Arc<str>>) -> Self {
        Self::CurrentDirectory { stem: stem.into() }
    }

    #[must_use]
    pub fn file_path(path: impl Into<PathBuf>) -> Self {
        Self::FilePath(path.into())
    }

    #[must_use]
    pub fn explicit_path(&self) -> Option<&Path> {
        match self {
            Self::CurrentDirectory { .. } => None,
            Self::FilePath(path) => Some(path),
        }
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::CurrentDirectory { stem } => is_single_filename(stem),
            Self::FilePath(path) => path.file_name().is_some_and(|name| !name.is_empty()),
        }
    }
}

/// One recorded sample retained for export.
#[derive(Clone, Debug)]
pub struct TraceExportSample {
    timestamp_ms: u64,
    snapshot: Arc<SystemSnapshot>,
    processes: Arc<[ProcessItem]>,
}

impl TraceExportSample {
    #[must_use]
    pub fn new(
        timestamp_ms: u64,
        snapshot: SystemSnapshot,
        processes: impl Into<Arc<[ProcessItem]>>,
    ) -> Self {
        Self {
            timestamp_ms,
            snapshot: Arc::new(snapshot),
            processes: processes.into(),
        }
    }

    #[must_use]
    pub const fn timestamp_ms(&self) -> u64 {
        self.timestamp_ms
    }

    #[must_use]
    pub fn snapshot(&self) -> &SystemSnapshot {
        &self.snapshot
    }

    #[must_use]
    pub fn processes(&self) -> &[ProcessItem] {
        &self.processes
    }
}

/// Immutable bounded work envelope handed to the app-host worker.
#[derive(Clone, Debug)]
pub struct TraceExportPayload {
    source: DiagnosticSourceIdentity,
    samples: Arc<[TraceExportSample]>,
    target: TraceExportTarget,
}

impl TraceExportPayload {
    #[must_use]
    pub fn new(
        source: DiagnosticSourceIdentity,
        samples: impl Into<Arc<[TraceExportSample]>>,
        target: TraceExportTarget,
    ) -> Self {
        Self {
            source,
            samples: samples.into(),
            target,
        }
    }

    #[must_use]
    pub const fn source(&self) -> &DiagnosticSourceIdentity {
        &self.source
    }

    #[must_use]
    pub fn samples(&self) -> &[TraceExportSample] {
        &self.samples
    }

    #[must_use]
    pub const fn target(&self) -> &TraceExportTarget {
        &self.target
    }
}

/// Stable failure partition across admission, worker lifetime and publication.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TraceExportErrorKind {
    Backpressure,
    WorkerStopped,
    Inspect,
    Stage,
    Commit,
    Rollback,
}

impl TraceExportErrorKind {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Backpressure => "backpressure",
            Self::WorkerStopped => "worker_stopped",
            Self::Inspect => "inspect",
            Self::Stage => "stage",
            Self::Commit => "commit",
            Self::Rollback => "rollback",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceExportError {
    kind: TraceExportErrorKind,
    detail: Arc<str>,
}

impl TraceExportError {
    #[must_use]
    pub fn new(kind: TraceExportErrorKind, detail: impl Into<Arc<str>>) -> Self {
        let detail = detail.into();
        let detail = if detail.chars().count() > MAX_TRACE_EXPORT_ERROR_CHARS {
            Arc::from(
                detail
                    .chars()
                    .take(MAX_TRACE_EXPORT_ERROR_CHARS)
                    .collect::<String>(),
            )
        } else {
            detail
        };
        Self { kind, detail }
    }

    #[must_use]
    pub const fn kind(&self) -> TraceExportErrorKind {
        self.kind
    }

    #[must_use]
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for TraceExportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.detail)
    }
}

impl std::error::Error for TraceExportError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TraceExportOutcome {
    Ready { path: Arc<str> },
    Failed(TraceExportError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceExportCompletion {
    pub request: TraceExportRequestId,
    pub outcome: TraceExportOutcome,
}

#[derive(Clone, Debug, Default)]
pub enum TraceExportState {
    #[default]
    Closed,
    Queued(TraceExportRequest),
    Running(TraceExportRequest),
    Ready {
        request: TraceExportRequestId,
        path: Arc<str>,
    },
    Failed {
        request: TraceExportRequestId,
        error: TraceExportError,
    },
}

impl TraceExportState {
    #[must_use]
    pub const fn request_id(&self) -> Option<TraceExportRequestId> {
        match self {
            Self::Closed => None,
            Self::Queued(request) | Self::Running(request) => Some(request.id()),
            Self::Ready { request, .. } | Self::Failed { request, .. } => Some(*request),
        }
    }

    #[must_use]
    pub const fn is_active(&self) -> bool {
        matches!(self, Self::Queued(_) | Self::Running(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceExportStartError {
    Busy(TraceExportRequestId),
    RequestSpaceExhausted,
    InvalidTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceExportDisposition {
    Applied,
    LateIgnored,
    DuplicateIgnored,
}

/// Non-blocking application port implemented by the app-host client.
pub trait TraceExportPort {
    fn try_submit(&mut self, request: TraceExportRequest) -> Result<(), TraceExportError>;
    fn drain(&mut self) -> Vec<TraceExportCompletion>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TraceExportSubmitError {
    Busy(TraceExportRequestId),
    RequestSpaceExhausted,
    Rejected(TraceExportError),
}

#[derive(Clone, Debug)]
pub struct TraceExportRequest {
    id: TraceExportRequestId,
    payload: TraceExportPayload,
}

impl TraceExportRequest {
    #[must_use]
    pub const fn id(&self) -> TraceExportRequestId {
        self.id
    }

    #[must_use]
    pub const fn payload(&self) -> &TraceExportPayload {
        &self.payload
    }
}

/// Couples a port to the reducer so no frontend can submit work without
/// advancing `Queued -> Running`, or forget to fold a synchronous rejection.
#[derive(Debug)]
pub struct TraceExportSession<P> {
    controller: TraceExportController,
    port: P,
}

impl<P: TraceExportPort> TraceExportSession<P> {
    #[must_use]
    pub fn new(port: P) -> Self {
        Self {
            controller: TraceExportController::new(),
            port,
        }
    }

    #[must_use]
    pub const fn state(&self) -> &TraceExportState {
        self.controller.state()
    }

    pub fn submit(
        &mut self,
        payload: TraceExportPayload,
    ) -> Result<TraceExportRequestId, TraceExportSubmitError> {
        let request = self
            .controller
            .begin(payload)
            .map_err(|error| match error {
                TraceExportStartError::Busy(request) => TraceExportSubmitError::Busy(request),
                TraceExportStartError::RequestSpaceExhausted => {
                    TraceExportSubmitError::RequestSpaceExhausted
                }
                TraceExportStartError::InvalidTarget => {
                    TraceExportSubmitError::Rejected(TraceExportError::new(
                        TraceExportErrorKind::Inspect,
                        "trace export target must be one portable filename component or a file path",
                    ))
                }
            })?;
        let id = request.id();
        if let Err(error) = self.port.try_submit(request) {
            let _ = self.controller.fail_submission(id, error.clone());
            return Err(TraceExportSubmitError::Rejected(error));
        }
        let _ = self.controller.mark_running(id);
        Ok(id)
    }

    /// Drain every available completion. Returns the number of terminals that
    /// became authoritative; stale and duplicate completions remain inert.
    pub fn drain(&mut self) -> usize {
        self.port
            .drain()
            .into_iter()
            .filter(|completion| {
                self.controller.complete(completion.clone()) == TraceExportDisposition::Applied
            })
            .count()
    }

    pub fn close(&mut self) {
        self.controller.close();
    }
}

impl<P: TraceExportPort> SessionClose for TraceExportSession<P> {
    fn close_session(&mut self) {
        self.close();
    }
}

/// Sole reducer for export request identity and terminal authority.
#[derive(Debug)]
pub struct TraceExportController {
    state: TraceExportState,
    next_request: Option<u64>,
}

impl Default for TraceExportController {
    fn default() -> Self {
        Self::new()
    }
}

impl TraceExportController {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: TraceExportState::Closed,
            next_request: Some(1),
        }
    }

    #[must_use]
    pub const fn state(&self) -> &TraceExportState {
        &self.state
    }

    pub fn begin(
        &mut self,
        payload: TraceExportPayload,
    ) -> Result<TraceExportRequest, TraceExportStartError> {
        if let Some(request) = self.state.request_id().filter(|_| self.state.is_active()) {
            return Err(TraceExportStartError::Busy(request));
        }
        if !payload.target().is_valid() {
            return Err(TraceExportStartError::InvalidTarget);
        }
        let Some(next) = self.next_request else {
            return Err(TraceExportStartError::RequestSpaceExhausted);
        };
        self.next_request = next.checked_add(1);
        let request = TraceExportRequest {
            id: TraceExportRequestId(next),
            payload,
        };
        self.state = TraceExportState::Queued(request.clone());
        Ok(request)
    }

    pub fn mark_running(&mut self, request: TraceExportRequestId) -> TraceExportDisposition {
        match &self.state {
            TraceExportState::Queued(queued) if queued.id() == request => {
                self.state = TraceExportState::Running(queued.clone());
                TraceExportDisposition::Applied
            }
            TraceExportState::Running(running) if running.id() == request => {
                TraceExportDisposition::DuplicateIgnored
            }
            _ => TraceExportDisposition::LateIgnored,
        }
    }

    pub fn fail_submission(
        &mut self,
        request: TraceExportRequestId,
        error: TraceExportError,
    ) -> TraceExportDisposition {
        if !matches!(&self.state, TraceExportState::Queued(queued) if queued.id() == request) {
            return TraceExportDisposition::LateIgnored;
        }
        self.state = TraceExportState::Failed { request, error };
        TraceExportDisposition::Applied
    }

    pub fn complete(&mut self, completion: TraceExportCompletion) -> TraceExportDisposition {
        let current = match &self.state {
            TraceExportState::Queued(request) | TraceExportState::Running(request) => {
                Some(request.id())
            }
            TraceExportState::Ready { request, .. } | TraceExportState::Failed { request, .. } => {
                if *request == completion.request {
                    return TraceExportDisposition::DuplicateIgnored;
                }
                None
            }
            TraceExportState::Closed => None,
        };
        if current != Some(completion.request) {
            return TraceExportDisposition::LateIgnored;
        }
        self.state = match completion.outcome {
            TraceExportOutcome::Ready { path } => TraceExportState::Ready {
                request: completion.request,
                path,
            },
            TraceExportOutcome::Failed(error) => TraceExportState::Failed {
                request: completion.request,
                error,
            },
        };
        TraceExportDisposition::Applied
    }

    pub fn close(&mut self) {
        self.state = TraceExportState::Closed;
    }
}

#[cfg(test)]
#[path = "../tests/headless/trace_export.rs"]
mod tests;
