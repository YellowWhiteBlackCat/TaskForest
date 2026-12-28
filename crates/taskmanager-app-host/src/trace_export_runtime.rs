//! Bounded background owner for Chrome Trace document encoding and publication.

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, TrySendError, bounded, select_biased};
use taskforest_core::core::trace_export::{TraceSampleRef, build_chrome_trace};
use taskmanager_application::trace_export::{
    TraceExportCompletion, TraceExportError, TraceExportErrorKind, TraceExportOutcome,
    TraceExportPort, TraceExportRequest, TraceExportTarget,
};

use crate::worker_fault::catch_worker_panic;

pub const TRACE_EXPORT_COMMAND_CAPACITY: usize = 4;
const TRACE_EXPORT_COMPLETION_CAPACITY: usize = 4;
const TRACE_EXPORT_SHUTDOWN_WAIT: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceExportRuntimeStartError {
    detail: Arc<str>,
}

impl TraceExportRuntimeStartError {
    #[must_use]
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for TraceExportRuntimeStartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("trace export worker failed to start")
    }
}

struct ExportCommand {
    request: TraceExportRequest,
    completion_tx: Sender<TraceExportCompletion>,
}

struct TraceExportRuntimeInner {
    command_tx: Sender<ExportCommand>,
    start_receivers: Mutex<Option<(Receiver<ExportCommand>, Receiver<()>)>>,
    exporter: Arc<dyn Fn(&TraceExportRequest) -> TraceExportOutcome + Send + Sync>,
    start_result: OnceLock<Result<(), Arc<str>>>,
    shutdown_tx: Sender<()>,
    done_tx: Sender<()>,
    done_rx: Receiver<()>,
    worker_exited: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl TraceExportRuntimeInner {
    fn ensure_started(&self) -> Result<(), TraceExportRuntimeStartError> {
        let result = self.start_result.get_or_init(|| {
            let Some((command_rx, shutdown_rx)) = self
                .start_receivers
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
            else {
                return Err(Arc::from("trace export worker start state was consumed"));
            };
            let exporter = Arc::clone(&self.exporter);
            let worker_exited = Arc::clone(&self.worker_exited);
            let done_tx = self.done_tx.clone();
            let join = std::thread::Builder::new()
                .name("taskforest-trace-export".to_owned())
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
            .map_err(|detail| TraceExportRuntimeStartError { detail })
    }
}

impl Drop for TraceExportRuntimeInner {
    fn drop(&mut self) {
        let join = self.join.get_mut().ok().and_then(Option::take);
        if let Some(join) = join {
            let _ = self.shutdown_tx.try_send(());
            if self
                .done_rx
                .recv_timeout(TRACE_EXPORT_SHUTDOWN_WAIT)
                .is_ok()
            {
                let _ = join.join();
            }
        }
    }
}

pub struct TraceExportCoordinator {
    inner: Arc<TraceExportRuntimeInner>,
}

impl fmt::Debug for TraceExportCoordinator {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TraceExportCoordinator")
            .finish_non_exhaustive()
    }
}

impl TraceExportCoordinator {
    pub(crate) fn start() -> Result<Self, TraceExportRuntimeStartError> {
        Self::start_with_exporter(Arc::new(export_request))
    }

    fn start_with_exporter(
        exporter: Arc<dyn Fn(&TraceExportRequest) -> TraceExportOutcome + Send + Sync>,
    ) -> Result<Self, TraceExportRuntimeStartError> {
        let (command_tx, command_rx) = bounded(TRACE_EXPORT_COMMAND_CAPACITY);
        let (shutdown_tx, shutdown_rx) = bounded(1);
        let (done_tx, done_rx) = bounded(1);
        Ok(Self {
            inner: Arc::new(TraceExportRuntimeInner {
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
    pub fn client(&self) -> TraceExportClient {
        let (completion_tx, completion_rx) = bounded(TRACE_EXPORT_COMPLETION_CAPACITY);
        TraceExportClient {
            inner: Arc::clone(&self.inner),
            completion_tx,
            completion_rx,
            outstanding: 0,
        }
    }
}

pub struct TraceExportClient {
    inner: Arc<TraceExportRuntimeInner>,
    completion_tx: Sender<TraceExportCompletion>,
    completion_rx: Receiver<TraceExportCompletion>,
    outstanding: usize,
}

impl fmt::Debug for TraceExportClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TraceExportClient")
            .field("outstanding", &self.outstanding)
            .finish_non_exhaustive()
    }
}

impl TraceExportClient {
    pub fn try_submit(&mut self, request: TraceExportRequest) -> Result<(), TraceExportError> {
        TraceExportPort::try_submit(self, request)
    }

    pub fn drain(&mut self) -> Vec<TraceExportCompletion> {
        TraceExportPort::drain(self)
    }
}

impl TraceExportPort for TraceExportClient {
    fn try_submit(&mut self, request: TraceExportRequest) -> Result<(), TraceExportError> {
        if self.inner.ensure_started().is_err() {
            return Err(runtime_error(
                TraceExportErrorKind::WorkerStopped,
                "trace export worker failed to start",
            ));
        }
        if self.inner.worker_exited.load(Ordering::Acquire) {
            return Err(runtime_error(
                TraceExportErrorKind::WorkerStopped,
                "trace export worker stopped",
            ));
        }
        if self.outstanding >= TRACE_EXPORT_COMPLETION_CAPACITY {
            return Err(runtime_error(
                TraceExportErrorKind::Backpressure,
                "trace export client completion lane is full",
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
                TraceExportErrorKind::Backpressure,
                "trace export command lane is full",
            )),
            Err(TrySendError::Disconnected(_)) => Err(runtime_error(
                TraceExportErrorKind::WorkerStopped,
                "trace export worker stopped",
            )),
        }
    }

    fn drain(&mut self) -> Vec<TraceExportCompletion> {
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
    exporter: Arc<dyn Fn(&TraceExportRequest) -> TraceExportOutcome + Send + Sync>,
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
    exporter: &Arc<dyn Fn(&TraceExportRequest) -> TraceExportOutcome + Send + Sync>,
) -> bool {
    let (outcome, faulted) = match catch_worker_panic(|| exporter(&command.request)) {
        Ok(outcome) => (outcome, false),
        Err(detail) => (
            TraceExportOutcome::Failed(runtime_error(TraceExportErrorKind::WorkerStopped, &detail)),
            true,
        ),
    };
    let _ = command.completion_tx.try_send(TraceExportCompletion {
        request: command.request.id(),
        outcome,
    });
    faulted
}

fn export_request(request: &TraceExportRequest) -> TraceExportOutcome {
    match write_trace(request) {
        Ok(path) => TraceExportOutcome::Ready {
            path: Arc::from(path.to_string_lossy().into_owned()),
        },
        Err(error) => TraceExportOutcome::Failed(error),
    }
}

fn resolve_target(target: &TraceExportTarget) -> Result<PathBuf, TraceExportError> {
    if !target.is_valid() {
        return Err(runtime_error(
            TraceExportErrorKind::Inspect,
            "trace export target is invalid",
        ));
    }
    match target {
        TraceExportTarget::CurrentDirectory { stem } => {
            let directory = std::env::current_dir().map_err(|error| {
                runtime_error(
                    TraceExportErrorKind::Inspect,
                    &format!("resolve current export directory: {error}"),
                )
            })?;
            Ok(directory.join(format!("{}.json", stem.as_ref())))
        }
        TraceExportTarget::FilePath(path) => Ok(path.clone()),
    }
}

fn write_trace(request: &TraceExportRequest) -> Result<PathBuf, TraceExportError> {
    let payload = request.payload();
    let destination = resolve_target(payload.target())?;
    let samples: Vec<TraceSampleRef<'_>> = payload
        .samples()
        .iter()
        .map(|sample| {
            TraceSampleRef::new(sample.timestamp_ms(), sample.snapshot(), sample.processes())
        })
        .collect();
    let document = build_chrome_trace(payload.source(), &samples);
    let encoded = document.encode_json().map_err(|error| {
        runtime_error(
            TraceExportErrorKind::Stage,
            &format!("encode chrome trace: {error}"),
        )
    })?;
    publish_trace(&destination, &encoded)
}

static NEXT_TRACE_TRANSACTION: AtomicU64 = AtomicU64::new(0);

fn publish_trace(destination: &Path, contents: &str) -> Result<PathBuf, TraceExportError> {
    match fs::symlink_metadata(destination) {
        Ok(metadata) if metadata.file_type().is_file() => {}
        Ok(_) => {
            return Err(runtime_error(
                TraceExportErrorKind::Inspect,
                &format!(
                    "refuse to replace non-regular trace path {}",
                    destination.display()
                ),
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(runtime_error(
                TraceExportErrorKind::Inspect,
                &format!("inspect trace path {}: {error}", destination.display()),
            ));
        }
    }
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = destination
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "trace.json".to_owned());
    let (staged, backup) = stage_trace(parent, &file_name, contents)?;
    let mut backup_moved = false;
    match fs::rename(destination, &backup) {
        Ok(()) => backup_moved = true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            let _ = fs::remove_file(&staged);
            return Err(runtime_error(
                TraceExportErrorKind::Commit,
                &format!("back up {}: {error}", destination.display()),
            ));
        }
    }
    if let Err(error) = fs::rename(&staged, destination) {
        let _ = fs::remove_file(&staged);
        let mut detail = format!("commit {}: {error}", destination.display());
        if backup_moved && fs::rename(&backup, destination).is_err() {
            detail.push_str("; backup retained");
        }
        return Err(runtime_error(TraceExportErrorKind::Rollback, &detail));
    }
    if backup_moved
        && let Err(error) = fs::remove_file(&backup)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(runtime_error(
            TraceExportErrorKind::Rollback,
            &format!("remove backup {}: {error}", backup.display()),
        ));
    }
    Ok(destination.to_path_buf())
}

fn stage_trace(
    parent: &Path,
    file_name: &str,
    contents: &str,
) -> Result<(PathBuf, PathBuf), TraceExportError> {
    loop {
        let sequence = NEXT_TRACE_TRANSACTION.fetch_add(1, Ordering::Relaxed);
        let staged = parent.join(format!(
            ".{file_name}.trace-{}-{sequence}.tmp",
            std::process::id()
        ));
        let backup = parent.join(format!(
            ".{file_name}.trace-{}-{sequence}.bak",
            std::process::id()
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)
        {
            Ok(mut file) => {
                if let Err(error) = file.write_all(contents.as_bytes()) {
                    drop(file);
                    let _ = fs::remove_file(&staged);
                    return Err(runtime_error(
                        TraceExportErrorKind::Stage,
                        &format!("write {}: {error}", staged.display()),
                    ));
                }
                return Ok((staged, backup));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(runtime_error(
                    TraceExportErrorKind::Stage,
                    &format!("stage {}: {error}", staged.display()),
                ));
            }
        }
    }
}

fn runtime_error(kind: TraceExportErrorKind, detail: &str) -> TraceExportError {
    TraceExportError::new(kind, Arc::<str>::from(detail))
}

#[cfg(test)]
#[path = "../tests/headless/trace_export_runtime_tests.rs"]
mod tests;
