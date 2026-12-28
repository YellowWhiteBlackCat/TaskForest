//! Typed snapshot-differential export intent, reducer, and non-blocking port.
//!
//! The frontend owns only this controller plus a [`SnapshotDiffExportPort`];
//! JSON encoding and filesystem publication belong to the app-host worker.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use taskforest_core::core::snapshot_diff::SnapshotDiffDocument;

use crate::path_contract::is_single_filename;
use crate::session_slot::SessionClose;

/// Maximum detail characters retained in a typed export error.
pub const MAX_SNAPSHOT_DIFF_EXPORT_ERROR_CHARS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SnapshotDiffExportRequestId(u64);

impl SnapshotDiffExportRequestId {
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Renderer-neutral destination for one snapshot-differential JSON document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnapshotDiffExportTarget {
    CurrentDirectory { stem: Arc<str> },
    FilePath(PathBuf),
}

impl SnapshotDiffExportTarget {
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

/// Immutable bounded work envelope handed to the app-host worker.
#[derive(Clone, Debug)]
pub struct SnapshotDiffExportPayload {
    document: SnapshotDiffDocument,
    target: SnapshotDiffExportTarget,
}

impl SnapshotDiffExportPayload {
    #[must_use]
    pub fn new(document: SnapshotDiffDocument, target: SnapshotDiffExportTarget) -> Self {
        Self { document, target }
    }

    #[must_use]
    pub const fn document(&self) -> &SnapshotDiffDocument {
        &self.document
    }

    #[must_use]
    pub const fn target(&self) -> &SnapshotDiffExportTarget {
        &self.target
    }
}

/// Stable failure partition across admission, worker lifetime and publication.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnapshotDiffExportErrorKind {
    Backpressure,
    WorkerStopped,
    Inspect,
    Stage,
    Commit,
    Rollback,
}

impl SnapshotDiffExportErrorKind {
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
pub struct SnapshotDiffExportError {
    kind: SnapshotDiffExportErrorKind,
    detail: Arc<str>,
}

impl SnapshotDiffExportError {
    #[must_use]
    pub fn new(kind: SnapshotDiffExportErrorKind, detail: impl Into<Arc<str>>) -> Self {
        let detail = detail.into();
        let detail = if detail.chars().count() > MAX_SNAPSHOT_DIFF_EXPORT_ERROR_CHARS {
            Arc::from(
                detail
                    .chars()
                    .take(MAX_SNAPSHOT_DIFF_EXPORT_ERROR_CHARS)
                    .collect::<String>(),
            )
        } else {
            detail
        };
        Self { kind, detail }
    }

    #[must_use]
    pub const fn kind(&self) -> SnapshotDiffExportErrorKind {
        self.kind
    }

    #[must_use]
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for SnapshotDiffExportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.detail)
    }
}

impl std::error::Error for SnapshotDiffExportError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnapshotDiffExportOutcome {
    Ready { path: Arc<str> },
    Failed(SnapshotDiffExportError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotDiffExportCompletion {
    pub request: SnapshotDiffExportRequestId,
    pub outcome: SnapshotDiffExportOutcome,
}

#[derive(Clone, Debug, Default)]
pub enum SnapshotDiffExportState {
    #[default]
    Closed,
    Queued(SnapshotDiffExportRequest),
    Running(SnapshotDiffExportRequest),
    Ready {
        request: SnapshotDiffExportRequestId,
        path: Arc<str>,
    },
    Failed {
        request: SnapshotDiffExportRequestId,
        error: SnapshotDiffExportError,
    },
}

impl SnapshotDiffExportState {
    #[must_use]
    pub const fn request_id(&self) -> Option<SnapshotDiffExportRequestId> {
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
pub enum SnapshotDiffExportStartError {
    Busy(SnapshotDiffExportRequestId),
    RequestSpaceExhausted,
    InvalidTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapshotDiffExportDisposition {
    Applied,
    LateIgnored,
    DuplicateIgnored,
}

/// Non-blocking application port implemented by the app-host client.
pub trait SnapshotDiffExportPort {
    fn try_submit(
        &mut self,
        request: SnapshotDiffExportRequest,
    ) -> Result<(), SnapshotDiffExportError>;
    fn drain(&mut self) -> Vec<SnapshotDiffExportCompletion>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnapshotDiffExportSubmitError {
    Busy(SnapshotDiffExportRequestId),
    RequestSpaceExhausted,
    Rejected(SnapshotDiffExportError),
}

#[derive(Clone, Debug)]
pub struct SnapshotDiffExportRequest {
    id: SnapshotDiffExportRequestId,
    payload: SnapshotDiffExportPayload,
}

impl SnapshotDiffExportRequest {
    #[must_use]
    pub const fn id(&self) -> SnapshotDiffExportRequestId {
        self.id
    }

    #[must_use]
    pub const fn payload(&self) -> &SnapshotDiffExportPayload {
        &self.payload
    }
}

/// Couples a port to the reducer so no frontend can submit work without
/// advancing `Queued -> Running`, or forget to fold a synchronous rejection.
#[derive(Debug)]
pub struct SnapshotDiffExportSession<P> {
    controller: SnapshotDiffExportController,
    port: P,
}

impl<P: SnapshotDiffExportPort> SnapshotDiffExportSession<P> {
    #[must_use]
    pub fn new(port: P) -> Self {
        Self {
            controller: SnapshotDiffExportController::new(),
            port,
        }
    }

    #[must_use]
    pub const fn state(&self) -> &SnapshotDiffExportState {
        self.controller.state()
    }

    pub fn submit(
        &mut self,
        payload: SnapshotDiffExportPayload,
    ) -> Result<SnapshotDiffExportRequestId, SnapshotDiffExportSubmitError> {
        let request = self.controller.begin(payload).map_err(|error| match error {
            SnapshotDiffExportStartError::Busy(request) => SnapshotDiffExportSubmitError::Busy(request),
            SnapshotDiffExportStartError::RequestSpaceExhausted => {
                SnapshotDiffExportSubmitError::RequestSpaceExhausted
            }
            SnapshotDiffExportStartError::InvalidTarget => {
                SnapshotDiffExportSubmitError::Rejected(SnapshotDiffExportError::new(
                    SnapshotDiffExportErrorKind::Inspect,
                    "snapshot diff export target must be one portable filename component or a file path",
                ))
            }
        })?;
        let id = request.id();
        if let Err(error) = self.port.try_submit(request) {
            let _ = self.controller.fail_submission(id, error.clone());
            return Err(SnapshotDiffExportSubmitError::Rejected(error));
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
                self.controller.complete(completion.clone())
                    == SnapshotDiffExportDisposition::Applied
            })
            .count()
    }

    pub fn close(&mut self) {
        self.controller.close();
    }
}

impl<P: SnapshotDiffExportPort> SessionClose for SnapshotDiffExportSession<P> {
    fn close_session(&mut self) {
        self.close();
    }
}

/// Sole reducer for export request identity and terminal authority.
#[derive(Debug)]
pub struct SnapshotDiffExportController {
    state: SnapshotDiffExportState,
    next_request: Option<u64>,
}

impl Default for SnapshotDiffExportController {
    fn default() -> Self {
        Self::new()
    }
}

impl SnapshotDiffExportController {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: SnapshotDiffExportState::Closed,
            next_request: Some(1),
        }
    }

    #[must_use]
    pub const fn state(&self) -> &SnapshotDiffExportState {
        &self.state
    }

    pub fn begin(
        &mut self,
        payload: SnapshotDiffExportPayload,
    ) -> Result<SnapshotDiffExportRequest, SnapshotDiffExportStartError> {
        if let Some(request) = self.state.request_id().filter(|_| self.state.is_active()) {
            return Err(SnapshotDiffExportStartError::Busy(request));
        }
        if !payload.target().is_valid() {
            return Err(SnapshotDiffExportStartError::InvalidTarget);
        }
        let Some(next) = self.next_request else {
            return Err(SnapshotDiffExportStartError::RequestSpaceExhausted);
        };
        self.next_request = next.checked_add(1);
        let request = SnapshotDiffExportRequest {
            id: SnapshotDiffExportRequestId(next),
            payload,
        };
        self.state = SnapshotDiffExportState::Queued(request.clone());
        Ok(request)
    }

    pub fn mark_running(
        &mut self,
        request: SnapshotDiffExportRequestId,
    ) -> SnapshotDiffExportDisposition {
        match &self.state {
            SnapshotDiffExportState::Queued(queued) if queued.id() == request => {
                self.state = SnapshotDiffExportState::Running(queued.clone());
                SnapshotDiffExportDisposition::Applied
            }
            SnapshotDiffExportState::Running(running) if running.id() == request => {
                SnapshotDiffExportDisposition::DuplicateIgnored
            }
            _ => SnapshotDiffExportDisposition::LateIgnored,
        }
    }

    pub fn fail_submission(
        &mut self,
        request: SnapshotDiffExportRequestId,
        error: SnapshotDiffExportError,
    ) -> SnapshotDiffExportDisposition {
        if !matches!(&self.state, SnapshotDiffExportState::Queued(queued) if queued.id() == request)
        {
            return SnapshotDiffExportDisposition::LateIgnored;
        }
        self.state = SnapshotDiffExportState::Failed { request, error };
        SnapshotDiffExportDisposition::Applied
    }

    pub fn complete(
        &mut self,
        completion: SnapshotDiffExportCompletion,
    ) -> SnapshotDiffExportDisposition {
        let current = match &self.state {
            SnapshotDiffExportState::Queued(request)
            | SnapshotDiffExportState::Running(request) => Some(request.id()),
            SnapshotDiffExportState::Ready { request, .. }
            | SnapshotDiffExportState::Failed { request, .. } => {
                if *request == completion.request {
                    return SnapshotDiffExportDisposition::DuplicateIgnored;
                }
                None
            }
            SnapshotDiffExportState::Closed => None,
        };
        if current != Some(completion.request) {
            return SnapshotDiffExportDisposition::LateIgnored;
        }
        self.state = match completion.outcome {
            SnapshotDiffExportOutcome::Ready { path } => SnapshotDiffExportState::Ready {
                request: completion.request,
                path,
            },
            SnapshotDiffExportOutcome::Failed(error) => SnapshotDiffExportState::Failed {
                request: completion.request,
                error,
            },
        };
        SnapshotDiffExportDisposition::Applied
    }

    pub fn close(&mut self) {
        self.state = SnapshotDiffExportState::Closed;
    }
}

#[cfg(test)]
#[path = "../tests/headless/snapshot_diff_export.rs"]
mod tests;
