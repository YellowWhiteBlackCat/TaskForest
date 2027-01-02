//! Linux on-demand diagnostics provider seam and bounded parsers (DIAG-0902).
//!
//! This module owns the Linux side of bounded process sampling: pure parsers
//! for `/proc/<pid>/task/<tid>/wchan` and `stack` text, an identity-pinned
//! collector over a procfs root (the live `/proc` or a fixture directory),
//! and typed IO-error folding into [`DiagnosticEvidenceState`]. It never
//! spawns an external tool and never sleeps. Core owns the sampling limits,
//! report assembly, redaction, and core-dump request validation; this seam
//! only performs bounded reads and returns raw typed thread samples.
//!
//! Non-Linux platforms have no provider seam in this slice; callers use core's
//! [`taskforest_core::core::on_demand_diagnostics::sampling_platform_support`]
//! helper to report typed `Unsupported` instead of fabricating samples.

use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::time::Instant;

#[cfg(target_os = "linux")]
use taskforest_contract::ProviderFailure;
use taskforest_core::core::diagnostic_source::DiagnosticSourceIdentity;
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::on_demand_diagnostics::{
    MAX_SAMPLING_STACK_BYTES, MAX_SAMPLING_STACK_FRAME_CHARS, MAX_SAMPLING_STACK_FRAMES,
    MAX_WCHAN_SYMBOL_CHARS, ProcessDiagnosticReport, ProcessSample, SamplingLimits,
    SamplingRequest, SamplingStatus, ThreadSample, ThreadStack,
};
use taskforest_core::{ThreadState, ThreadWaitKind};

#[cfg(target_os = "linux")]
use super::facets::{read_process_identity, validate_post_collection_identity};
use super::threads::parse_thread_stat;

/// Fold a procfs IO error kind into the shared diagnostic-evidence vocabulary.
///
/// Permission denials, vanished targets, explicit platform unsupported
/// errors, and external/timeout failures stay distinct; any other provider
/// fault folds to `ExternalBlocked` rather than masquerading as missing data.
#[must_use]
pub fn on_demand_state_for_error_kind(kind: io::ErrorKind) -> DiagnosticEvidenceState {
    match kind {
        io::ErrorKind::PermissionDenied => DiagnosticEvidenceState::PermissionDenied,
        io::ErrorKind::NotFound => DiagnosticEvidenceState::MissingObservation,
        io::ErrorKind::Unsupported => DiagnosticEvidenceState::Unsupported,
        _ => DiagnosticEvidenceState::ExternalBlocked,
    }
}

/// Fold a procfs `io::Error` into the shared diagnostic-evidence vocabulary.
#[must_use]
pub fn on_demand_state_for_io_error(error: &io::Error) -> DiagnosticEvidenceState {
    on_demand_state_for_error_kind(error.kind())
}

/// Parse a bounded `/proc/<pid>/task/<tid>/wchan` symbol.
///
/// `0`, empty, and whitespace-only values mean "no kernel wait channel" and
/// yield `None`; control characters become spaces and the symbol is capped to
/// [`MAX_WCHAN_SYMBOL_CHARS`] scalar values.
#[must_use]
pub fn parse_wchan_symbol(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed == "0" {
        return None;
    }
    let cleaned: String = trimmed
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .take(MAX_WCHAN_SYMBOL_CHARS)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_owned())
    }
}

/// Parse bounded `/proc/<pid>/task/<tid>/stack` lines into typed frames.
///
/// Empty lines are skipped; frames beyond `max_frames` or `max_bytes` are
/// omitted and counted, and over-long frame lines are capped with their
/// omitted bytes counted. Limits are clamped to core's hard ceilings.
#[must_use]
pub fn parse_thread_stack_text(text: &str, max_frames: usize, max_bytes: usize) -> ThreadStack {
    let max_frames = max_frames.min(MAX_SAMPLING_STACK_FRAMES);
    let max_bytes = max_bytes.min(MAX_SAMPLING_STACK_BYTES);
    let mut frames = Vec::new();
    let mut truncated_frames = 0_u64;
    let mut truncated_bytes = 0_u64;
    let mut used_bytes = 0_usize;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (frame, excess_bytes) = bounded_stack_frame(line);
        let frame_bytes = frame.len();
        truncated_bytes = truncated_bytes.saturating_add(excess_bytes);
        if frames.len() >= max_frames || used_bytes.saturating_add(frame_bytes) > max_bytes {
            truncated_frames = truncated_frames.saturating_add(1);
            truncated_bytes = truncated_bytes.saturating_add(frame_bytes as u64);
            continue;
        }
        used_bytes = used_bytes.saturating_add(frame_bytes);
        frames.push(frame);
    }
    observed_stack(frames, truncated_frames, truncated_bytes)
}

fn bounded_stack_frame(line: &str) -> (String, u64) {
    let cleaned: String = line
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    if cleaned.chars().count() <= MAX_SAMPLING_STACK_FRAME_CHARS {
        return (cleaned, 0);
    }
    let kept: String = cleaned
        .chars()
        .take(MAX_SAMPLING_STACK_FRAME_CHARS)
        .collect();
    let excess = cleaned.len().saturating_sub(kept.len()) as u64;
    (kept, excess)
}

/// Parse a stack read result, folding a kernel permission/missing error into
/// the typed stack evidence state instead of returning fabricated frames.
#[must_use]
pub fn parse_thread_stack_result(
    result: Result<&str, io::ErrorKind>,
    max_frames: usize,
    max_bytes: usize,
) -> ThreadStack {
    match result {
        Ok(text) => parse_thread_stack_text(text, max_frames, max_bytes),
        Err(kind) => unavailable_stack(on_demand_state_for_error_kind(kind)),
    }
}

/// Parse one thread fixture into a typed per-thread sample.
///
/// Returns `None` when the `stat` line is malformed; wchan/stack read errors
/// become explicit per-section evidence states. `tid` comes from the task
/// directory name, never guessed from the stat text.
#[must_use]
pub fn parse_on_demand_thread_sample(
    tid: u32,
    stat_text: &str,
    wchan_result: Result<&str, io::ErrorKind>,
    stack_result: Result<&str, io::ErrorKind>,
    limits: SamplingLimits,
) -> Option<ThreadSample> {
    let fields = parse_thread_stat(stat_text)?;
    let limits = limits.clamped();
    let state = ThreadState::from_char(fields.state_char);
    let (wchan, wchan_state) = match wchan_result {
        Ok(text) => (parse_wchan_symbol(text), DiagnosticEvidenceState::Observed),
        Err(kind) => (None, on_demand_state_for_error_kind(kind)),
    };
    let stack = parse_thread_stack_result(
        stack_result,
        limits.max_stack_frames,
        limits.max_stack_bytes,
    );
    let wait_kind = ThreadWaitKind::from_observation(state, wchan.as_deref(), None);
    Some(ThreadSample {
        tid,
        comm: fields.comm,
        state,
        wchan,
        wchan_state,
        wait_kind,
        stack,
    })
}

fn observed_stack(frames: Vec<String>, truncated_frames: u64, truncated_bytes: u64) -> ThreadStack {
    ThreadStack {
        state: DiagnosticEvidenceState::Observed,
        frames,
        truncated_frames,
        truncated_bytes,
    }
}

fn unavailable_stack(state: DiagnosticEvidenceState) -> ThreadStack {
    ThreadStack {
        state: if state.is_observed() {
            DiagnosticEvidenceState::MissingObservation
        } else {
            state
        },
        frames: Vec::new(),
        truncated_frames: 0,
        truncated_bytes: 0,
    }
}

fn read_bounded_text(path: &Path, max_bytes: usize) -> Result<(String, bool), io::ErrorKind> {
    let mut file = fs::File::open(path).map_err(|error| error.kind())?;
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 4_096];
    loop {
        let remaining = max_bytes.saturating_sub(buffer.len());
        let limit = remaining.saturating_add(1).min(chunk.len());
        let read = file
            .read(&mut chunk[..limit])
            .map_err(|error| error.kind())?;
        if read == 0 {
            break;
        }
        if buffer.len().saturating_add(read) > max_bytes {
            let take = max_bytes.saturating_sub(buffer.len());
            buffer.extend_from_slice(&chunk[..take]);
            return Ok((String::from_utf8_lossy(&buffer).into_owned(), true));
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    Ok((String::from_utf8_lossy(&buffer).into_owned(), false))
}

struct SamplingDeadline {
    start: Instant,
}

impl SamplingDeadline {
    fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }

    fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// Collect one bounded process sample from a procfs process directory.
///
/// The caller must have already pinned the process identity; this function
/// reads `task/` and each thread's `stat`, `wchan`, and `stack` with the
/// request's row/byte/time budgets. Task-directory IO failures return a typed
/// [`SamplingStatus`]; unreadable thread rows are counted, never fabricated.
pub fn collect_sample_from_proc_dir(
    proc_dir: &Path,
    request: &SamplingRequest,
    captured_at_ms: u64,
) -> Result<ProcessSample, SamplingStatus> {
    if let Some(status) = request.check_deadline(0) {
        return Err(status);
    }
    let limits = request.limits.clamped();
    let deadline = SamplingDeadline::new();
    let task_dir = proc_dir.join("task");
    let entries = fs::read_dir(&task_dir).map_err(|error| {
        SamplingStatus::from_evidence_state(on_demand_state_for_io_error(&error), false)
    })?;
    let mut tids: Vec<u32> = entries
        .flatten()
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
        })
        .collect();
    tids.sort_unstable();
    tids.dedup();
    if tids.is_empty() {
        return Err(SamplingStatus::MissingObservation);
    }
    let total = tids.len();
    let keep = total.min(limits.max_threads);
    let mut truncated_threads = total.saturating_sub(keep) as u64;
    let mut unreadable_threads = 0_u64;
    let mut unreadable_state: Option<DiagnosticEvidenceState> = None;
    let mut threads = Vec::with_capacity(keep);
    for (index, &tid) in tids.iter().take(keep).enumerate() {
        if let Some(status) = request.check_deadline(deadline.elapsed_ms()) {
            match status {
                SamplingStatus::Completed => {
                    truncated_threads = truncated_threads.saturating_add((keep - index) as u64);
                    break;
                }
                SamplingStatus::TimedOut | SamplingStatus::Cancelled => return Err(status),
                _ => {}
            }
        }
        let tid_dir = task_dir.join(tid.to_string());
        let stat_text = match fs::read_to_string(tid_dir.join("stat")) {
            Ok(text) => text,
            Err(error) => {
                unreadable_threads = unreadable_threads.saturating_add(1);
                unreadable_state.get_or_insert_with(|| on_demand_state_for_io_error(&error));
                continue;
            }
        };
        let Some(fields) = parse_thread_stat(&stat_text) else {
            unreadable_threads = unreadable_threads.saturating_add(1);
            continue;
        };
        let state = ThreadState::from_char(fields.state_char);
        let (wchan, wchan_state) =
            match read_bounded_text(&tid_dir.join("wchan"), MAX_WCHAN_SYMBOL_CHARS * 8) {
                Ok((text, _)) => (parse_wchan_symbol(&text), DiagnosticEvidenceState::Observed),
                Err(kind) => (None, on_demand_state_for_error_kind(kind)),
            };
        let stack = match read_bounded_text(&tid_dir.join("stack"), limits.max_stack_bytes) {
            Ok((text, hit_cap)) => {
                let mut parsed =
                    parse_thread_stack_text(&text, limits.max_stack_frames, limits.max_stack_bytes);
                if hit_cap {
                    parsed.truncated_bytes = parsed.truncated_bytes.saturating_add(1);
                }
                parsed
            }
            Err(kind) => unavailable_stack(on_demand_state_for_error_kind(kind)),
        };
        let wait_kind = ThreadWaitKind::from_observation(state, wchan.as_deref(), None);
        threads.push(ThreadSample {
            tid,
            comm: fields.comm,
            state,
            wchan,
            wchan_state,
            wait_kind,
            stack,
        });
    }
    if threads.is_empty() && unreadable_threads > 0 {
        return Err(SamplingStatus::from_evidence_state(
            unreadable_state.unwrap_or(DiagnosticEvidenceState::MissingObservation),
            false,
        ));
    }
    Ok(ProcessSample {
        captured_at_ms,
        threads,
        truncated_threads,
        unreadable_threads,
    })
}

/// Stateful seam for identity-pinned on-demand process diagnostics.
#[derive(Debug, Default)]
pub struct ProcessOnDemandDiagnosticsCollector;

impl ProcessOnDemandDiagnosticsCollector {
    #[cfg(target_os = "linux")]
    pub fn collect(
        &mut self,
        request: &SamplingRequest,
        source: DiagnosticSourceIdentity,
        now_ms: u64,
    ) -> Result<ProcessDiagnosticReport, ProviderFailure> {
        self.collect_from_root(Path::new("/proc"), request, source, now_ms)
    }

    #[cfg(target_os = "linux")]
    pub fn collect_from_root(
        &mut self,
        proc_root: &Path,
        request: &SamplingRequest,
        source: DiagnosticSourceIdentity,
        now_ms: u64,
    ) -> Result<ProcessDiagnosticReport, ProviderFailure> {
        if let Some(status) = request.check_deadline(0) {
            return Ok(ProcessDiagnosticReport::from_sampling(
                source,
                request,
                now_ms,
                status,
                Vec::new(),
            ));
        }
        let identity = read_process_identity(proc_root, request.target.pid())?;
        if !request.target.matches(identity) {
            return Err(ProviderFailure::IdentityChanged);
        }
        let proc_dir = proc_root.join(request.target.pid().to_string());
        let (status, samples) = match collect_sample_from_proc_dir(&proc_dir, request, now_ms) {
            Ok(sample) => (SamplingStatus::Completed, vec![sample]),
            Err(status) => (status, Vec::new()),
        };
        validate_post_collection_identity(proc_root, identity)?;
        Ok(ProcessDiagnosticReport::from_sampling(
            source, request, now_ms, status, samples,
        ))
    }
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_on_demand_diagnostics_tests.rs"]
mod tests;
