//! Bounded background owner for snapshot-differential JSON publication.

use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, TrySendError, bounded, select_biased};
use taskmanager_application::snapshot_diff_export::{
    SnapshotDiffExportCompletion, SnapshotDiffExportError, SnapshotDiffExportErrorKind,
    SnapshotDiffExportOutcome, SnapshotDiffExportPort, SnapshotDiffExportRequest,
    SnapshotDiffExportTarget,
};

use crate::document_publish::{PublishFailureKind, publish_text_file};
use crate::worker_fault::catch_worker_panic;

pub const SNAPSHOT_DIFF_EXPORT_COMMAND_CAPACITY: usize = 4;
const SNAPSHOT_DIFF_EXPORT_COMPLETION_CAPACITY: usize = 4;
const SNAPSHOT_DIFF_EXPORT_SHUTDOWN_WAIT: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotDiffExportRuntimeStartError {
    detail: Arc<str>,
}

impl SnapshotDiffExportRuntimeStartError {
    #[must_use]
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for SnapshotDiffExportRuntimeStartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("snapshot diff export worker failed to start")
    }
}

struct ExportCommand {
    request: SnapshotDiffExportRequest,
    completion_tx: Sender<SnapshotDiffExportCompletion>,
}

struct SnapshotDiffExportRuntimeInner {
    command_tx: Sender<ExportCommand>,
    start_receivers: Mutex<Option<(Receiver<ExportCommand>, Receiver<()>)>>,
    exporter: Arc<dyn Fn(&SnapshotDiffExportRequest) -> SnapshotDiffExportOutcome + Send + Sync>,
    start_result: OnceLock<Result<(), Arc<str>>>,
    shutdown_tx: Sender<()>,
    done_tx: Sender<()>,
    done_rx: Receiver<()>,
    worker_exited: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl SnapshotDiffExportRuntimeInner {
    fn ensure_started(&self) -> Result<(), SnapshotDiffExportRuntimeStartError> {
        let result = self.start_result.get_or_init(|| {
            let Some((command_rx, shutdown_rx)) = self
                .start_receivers
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
            else {
                return Err(Arc::from(
                    "snapshot diff export worker start state was consumed",
                ));
            };
            let exporter = Arc::clone(&self.exporter);
            let worker_exited = Arc::clone(&self.worker_exited);
            let done_tx = self.done_tx.clone();
            let join = std::thread::Builder::new()
                .name("taskforest-diff-export".to_owned())
                .stack_size(1024 * 1024)
                .spawn(move || {
                    let _ = catch_worker_panic(|| worker_loop(command_rx, shutdown_rx, exporter));
                    worker_exited.store(true, Ordering::Release);
                    let _ = done_tx.try_send(());
                })
                .map_err(|error| Arc::<str>::from(error.to_string()));
            match join {
                Ok(join) => {
                    *self
                        .join
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(join);
                    Ok(())
                }
                Err(error) => Err(error),
            }
        });
        result
            .clone()
            .map_err(|detail| SnapshotDiffExportRuntimeStartError { detail })
    }
}

impl Drop for SnapshotDiffExportRuntimeInner {
    fn drop(&mut self) {
        let join = self.join.get_mut().ok().and_then(Option::take);
        if let Some(join) = join {
            let _ = self.shutdown_tx.try_send(());
            if self
                .done_rx
                .recv_timeout(SNAPSHOT_DIFF_EXPORT_SHUTDOWN_WAIT)
                .is_ok()
            {
                let _ = join.join();
            }
        }
    }
}

pub struct SnapshotDiffExportCoordinator {
    inner: Arc<SnapshotDiffExportRuntimeInner>,
}

impl fmt::Debug for SnapshotDiffExportCoordinator {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SnapshotDiffExportCoordinator")
            .finish_non_exhaustive()
    }
}

impl SnapshotDiffExportCoordinator {
    pub(crate) fn start() -> Result<Self, SnapshotDiffExportRuntimeStartError> {
        Self::start_with_exporter(Arc::new(export_request))
    }

    fn start_with_exporter(
        exporter: Arc<
            dyn Fn(&SnapshotDiffExportRequest) -> SnapshotDiffExportOutcome + Send + Sync,
        >,
    ) -> Result<Self, SnapshotDiffExportRuntimeStartError> {
        let (command_tx, command_rx) = bounded(SNAPSHOT_DIFF_EXPORT_COMMAND_CAPACITY);
        let (shutdown_tx, shutdown_rx) = bounded(1);
        let (done_tx, done_rx) = bounded(1);
        Ok(Self {
            inner: Arc::new(SnapshotDiffExportRuntimeInner {
                command_tx,
                start_receivers: Mutex::new(Some((command_rx, shutdown_rx))),
                exporter,
                start_result: OnceLock::new(),
                shutdown_tx,
                done_tx,
                done_rx,
                worker_exited: Arc::new(AtomicBool::new(false)),
                join: Mutex::new(None),
            }),
        })
    }

    #[must_use]
    pub fn client(&self) -> SnapshotDiffExportClient {
        let (completion_tx, completion_rx) = bounded(SNAPSHOT_DIFF_EXPORT_COMPLETION_CAPACITY);
        SnapshotDiffExportClient {
            inner: Arc::clone(&self.inner),
            completion_tx,
            completion_rx,
            outstanding: 0,
        }
    }
}

pub struct SnapshotDiffExportClient {
    inner: Arc<SnapshotDiffExportRuntimeInner>,
    completion_tx: Sender<SnapshotDiffExportCompletion>,
    completion_rx: Receiver<SnapshotDiffExportCompletion>,
    outstanding: usize,
}

impl fmt::Debug for SnapshotDiffExportClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SnapshotDiffExportClient")
            .field("outstanding", &self.outstanding)
            .finish_non_exhaustive()
    }
}

impl SnapshotDiffExportClient {
    pub fn try_submit(
        &mut self,
        request: SnapshotDiffExportRequest,
    ) -> Result<(), SnapshotDiffExportError> {
        SnapshotDiffExportPort::try_submit(self, request)
    }

    pub fn drain(&mut self) -> Vec<SnapshotDiffExportCompletion> {
        SnapshotDiffExportPort::drain(self)
    }
}

impl SnapshotDiffExportPort for SnapshotDiffExportClient {
    fn try_submit(
        &mut self,
        request: SnapshotDiffExportRequest,
    ) -> Result<(), SnapshotDiffExportError> {
        if self.inner.ensure_started().is_err() {
            return Err(runtime_error(
                SnapshotDiffExportErrorKind::WorkerStopped,
                "snapshot diff export worker failed to start",
            ));
        }
        if self.inner.worker_exited.load(Ordering::Acquire) {
            return Err(runtime_error(
                SnapshotDiffExportErrorKind::WorkerStopped,
                "snapshot diff export worker stopped",
            ));
        }
        if self.outstanding >= SNAPSHOT_DIFF_EXPORT_COMPLETION_CAPACITY {
            return Err(runtime_error(
                SnapshotDiffExportErrorKind::Backpressure,
                "snapshot diff export client completion lane is full",
            ));
        }
        match self.inner.command_tx.try_send(ExportCommand {
            request,
            completion_tx: self.completion_tx.clone(),
        }) {
            Ok(()) => {
                self.outstanding = self.outstanding.saturating_add(1);
                Ok(())
            }
            Err(TrySendError::Full(_)) => Err(runtime_error(
                SnapshotDiffExportErrorKind::Backpressure,
                "snapshot diff export command lane is full",
            )),
            Err(TrySendError::Disconnected(_)) => Err(runtime_error(
                SnapshotDiffExportErrorKind::WorkerStopped,
                "snapshot diff export worker stopped",
            )),
        }
    }

    fn drain(&mut self) -> Vec<SnapshotDiffExportCompletion> {
        let mut completions = Vec::with_capacity(self.outstanding);
        while let Ok(completion) = self.completion_rx.try_recv() {
            self.outstanding = self.outstanding.saturating_sub(1);
            completions.push(completion);
        }
        if self.inner.worker_exited.load(Ordering::Acquire) {
            self.outstanding = 0;
        }
        completions
    }
}

fn worker_loop(
    command_rx: Receiver<ExportCommand>,
    shutdown_rx: Receiver<()>,
    exporter: Arc<dyn Fn(&SnapshotDiffExportRequest) -> SnapshotDiffExportOutcome + Send + Sync>,
) {
    loop {
        select_biased! {
            recv(shutdown_rx) -> _ => return,
            recv(command_rx) -> command => {
                let Ok(command) = command else { return };
                if run_one_export(&command, &exporter) {
                    return;
                }
            }
        }
    }
}

fn run_one_export(
    command: &ExportCommand,
    exporter: &Arc<dyn Fn(&SnapshotDiffExportRequest) -> SnapshotDiffExportOutcome + Send + Sync>,
) -> bool {
    let (outcome, faulted) = match catch_worker_panic(|| exporter(&command.request)) {
        Ok(outcome) => (outcome, false),
        Err(detail) => (
            SnapshotDiffExportOutcome::Failed(runtime_error(
                SnapshotDiffExportErrorKind::WorkerStopped,
                &detail,
            )),
            true,
        ),
    };
    let _ = command
        .completion_tx
        .try_send(SnapshotDiffExportCompletion {
            request: command.request.id(),
            outcome,
        });
    faulted
}

fn export_request(request: &SnapshotDiffExportRequest) -> SnapshotDiffExportOutcome {
    match write_diff(request) {
        Ok(path) => SnapshotDiffExportOutcome::Ready {
            path: Arc::from(path.to_string_lossy().into_owned()),
        },
        Err(error) => SnapshotDiffExportOutcome::Failed(error),
    }
}

fn resolve_target(target: &SnapshotDiffExportTarget) -> Result<PathBuf, SnapshotDiffExportError> {
    if !target.is_valid() {
        return Err(runtime_error(
            SnapshotDiffExportErrorKind::Inspect,
            "snapshot diff export target is invalid",
        ));
    }
    match target {
        SnapshotDiffExportTarget::CurrentDirectory { stem } => {
            let directory = std::env::current_dir().map_err(|error| {
                runtime_error(
                    SnapshotDiffExportErrorKind::Inspect,
                    &format!("resolve current export directory: {error}"),
                )
            })?;
            Ok(directory.join(format!("{}.json", stem.as_ref())))
        }
        SnapshotDiffExportTarget::FilePath(path) => Ok(path.clone()),
    }
}

fn write_diff(request: &SnapshotDiffExportRequest) -> Result<PathBuf, SnapshotDiffExportError> {
    let payload = request.payload();
    let destination = resolve_target(payload.target())?;
    let encoded = payload.document().encode_json().map_err(|error| {
        runtime_error(
            SnapshotDiffExportErrorKind::Stage,
            &format!("encode snapshot diff: {error}"),
        )
    })?;
    publish_diff(&destination, &encoded)
}

fn publish_diff(
    destination: &std::path::Path,
    contents: &str,
) -> Result<PathBuf, SnapshotDiffExportError> {
    publish_text_file(destination, contents, "diff").map_err(|failure| {
        let kind = match failure.kind {
            PublishFailureKind::Inspect => SnapshotDiffExportErrorKind::Inspect,
            PublishFailureKind::Stage => SnapshotDiffExportErrorKind::Stage,
            PublishFailureKind::Commit => SnapshotDiffExportErrorKind::Commit,
            PublishFailureKind::Rollback => SnapshotDiffExportErrorKind::Rollback,
        };
        runtime_error(kind, &failure.detail)
    })
}

fn runtime_error(kind: SnapshotDiffExportErrorKind, detail: &str) -> SnapshotDiffExportError {
    SnapshotDiffExportError::new(kind, Arc::<str>::from(detail))
}

#[cfg(test)]
#[path = "../tests/headless/snapshot_diff_export_runtime_tests.rs"]
mod tests;
