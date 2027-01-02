//! On-demand process diagnostics: bounded sampling, report assembly and
//! confirmed core-dump request models (DIAG-0902).
//!
//! This module is pure: it never reads a clock, filesystem, procfs, or
//! operating system. A provider supplies bounded raw samples and timestamps;
//! the rules here clamp limits, sanitize/redact text, mark truncation, and
//! refuse stale or unconfirmed core-dump requests. Reports reuse the shared
//! [`DiagnosticSourceIdentity`], [`DiagnosticEvidenceState`] and
//! [`DiagnosticSchema`] vocabulary and never carry raw environment or secret
//! values. The core-dump plan is validation-only; no OS write happens here.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_source::DiagnosticSourceIdentity;
use crate::core::diagnostic_workbench::{DiagnosticEvidenceState, DiagnosticSchema};
use crate::core::process::identity::ProcessLiveKey;
use crate::core::process_telemetry::{
    ProcessIdentity, ThreadState, ThreadWaitKind, is_sensitive_environment_key,
};

/// Stable identifier of the exported on-demand process diagnostic report.
pub const PROCESS_DIAGNOSTIC_SCHEMA_ID: &str = "taskforest.process-diagnostic.v1";
/// Numeric schema revision mirrored into the report header.
pub const PROCESS_DIAGNOSTIC_SCHEMA_VERSION: u32 = 1;
/// Shared schema descriptor for on-demand process diagnostic reports.
pub const PROCESS_DIAGNOSTIC_SCHEMA: DiagnosticSchema = DiagnosticSchema::new(
    PROCESS_DIAGNOSTIC_SCHEMA_ID,
    PROCESS_DIAGNOSTIC_SCHEMA_VERSION,
);

/// Hard ceiling on one sampling window.
pub const MAX_SAMPLING_DURATION_MS: u64 = 30_000;
/// Minimum accepted sampling interval.
pub const MIN_SAMPLING_INTERVAL_MS: u64 = 10;
/// Maximum accepted sampling interval.
pub const MAX_SAMPLING_INTERVAL_MS: u64 = 5_000;
/// Hard ceiling on samples retained in one report.
pub const MAX_SAMPLING_SAMPLES: usize = 512;
/// Hard ceiling on thread rows read per sample.
pub const MAX_SAMPLING_THREADS: usize = 2_048;
/// Hard ceiling on stack frames per thread.
pub const MAX_SAMPLING_STACK_FRAMES: usize = 256;
/// Hard ceiling on stack bytes per thread.
pub const MAX_SAMPLING_STACK_BYTES: usize = 64 * 1024;
/// Hard ceiling on total report text bytes.
pub const MAX_SAMPLING_TOTAL_BYTES: usize = 4 * 1024 * 1024;
/// Hard ceiling on the sampling timeout.
pub const MAX_SAMPLING_TIMEOUT_MS: u64 = 30_000;
/// Hard ceiling on a caller-scheduled cancellation offset.
pub const MAX_SAMPLING_CANCEL_AFTER_MS: u64 = MAX_SAMPLING_DURATION_MS;
/// Maximum characters retained for one thread command name.
pub const MAX_SAMPLING_COMM_CHARS: usize = 128;
/// Maximum characters retained for one wait-channel symbol.
pub const MAX_WCHAN_SYMBOL_CHARS: usize = 128;
/// Maximum characters retained for one stack frame line.
pub const MAX_SAMPLING_STACK_FRAME_CHARS: usize = 512;

/// Bounds encoded for one on-demand sampling request.
///
/// Providers must call [`Self::clamped`] before reading a target. A zero
/// duration or timeout is an explicit already-expired budget and yields a
/// typed timeout instead of an empty successful observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SamplingLimits {
    pub duration_ms: u64,
    pub interval_ms: u64,
    pub max_samples: usize,
    pub max_threads: usize,
    pub max_stack_frames: usize,
    pub max_stack_bytes: usize,
    pub max_total_bytes: usize,
    pub timeout_ms: u64,
}

impl Default for SamplingLimits {
    fn default() -> Self {
        Self {
            duration_ms: 3_000,
            interval_ms: 100,
            max_samples: 64,
            max_threads: 256,
            max_stack_frames: 64,
            max_stack_bytes: 16 * 1024,
            max_total_bytes: 1024 * 1024,
            timeout_ms: 5_000,
        }
    }
}

impl SamplingLimits {
    /// Clamp every field to the hard ceiling owned by core.
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            duration_ms: self.duration_ms.min(MAX_SAMPLING_DURATION_MS),
            interval_ms: self
                .interval_ms
                .clamp(MIN_SAMPLING_INTERVAL_MS, MAX_SAMPLING_INTERVAL_MS),
            max_samples: self.max_samples.min(MAX_SAMPLING_SAMPLES),
            max_threads: self.max_threads.min(MAX_SAMPLING_THREADS),
            max_stack_frames: self.max_stack_frames.min(MAX_SAMPLING_STACK_FRAMES),
            max_stack_bytes: self.max_stack_bytes.min(MAX_SAMPLING_STACK_BYTES),
            max_total_bytes: self.max_total_bytes.min(MAX_SAMPLING_TOTAL_BYTES),
            timeout_ms: self.timeout_ms.min(MAX_SAMPLING_TIMEOUT_MS),
        }
    }

    /// Number of samples the duration/interval window and sample budget allow.
    ///
    /// A zero duration yields zero samples; callers must not turn that into a
    /// fabricated completed observation.
    #[must_use]
    pub fn scheduled_sample_count(self) -> usize {
        let limits = self.clamped();
        if limits.duration_ms == 0 {
            return 0;
        }
        let count = limits.duration_ms / limits.interval_ms + 1;
        usize::try_from(count)
            .unwrap_or(usize::MAX)
            .min(limits.max_samples)
    }
}

/// One bounded, identity-pinned on-demand sampling request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SamplingRequest {
    /// Exact PID plus provider start token; a PID alone never targets a sample.
    pub target: ProcessLiveKey,
    /// Bounds and timeout applied before any read.
    pub limits: SamplingLimits,
    /// Optional scheduled cancellation offset from the request start.
    #[serde(default)]
    pub cancel_after_ms: Option<u64>,
}

impl SamplingRequest {
    /// Evaluate the sampling deadline at `elapsed_ms` from request start.
    ///
    /// Cancellation wins when it fires no later than the effective deadline,
    /// a hard timeout wins over a longer window, and a completed window
    /// reports [`SamplingStatus::Completed`]. `None` means still running.
    #[must_use]
    pub fn check_deadline(&self, elapsed_ms: u64) -> Option<SamplingStatus> {
        let limits = self.limits.clamped();
        let timeout_ms = limits.timeout_ms;
        let duration_ms = limits.duration_ms;
        let effective_ms = timeout_ms.min(duration_ms);
        let cancel_at = self
            .cancel_after_ms
            .map(|ms| ms.min(MAX_SAMPLING_CANCEL_AFTER_MS));
        if cancel_at.is_some_and(|at| at <= effective_ms && elapsed_ms >= at) {
            return Some(SamplingStatus::Cancelled);
        }
        if effective_ms == 0 {
            return Some(SamplingStatus::TimedOut);
        }
        if elapsed_ms >= effective_ms {
            return Some(if timeout_ms <= duration_ms {
                SamplingStatus::TimedOut
            } else {
                SamplingStatus::Completed
            });
        }
        None
    }
}

/// Terminal state of one on-demand sampling request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SamplingStatus {
    Completed,
    Partial,
    TimedOut,
    Cancelled,
    IdentityMismatch,
    PermissionDenied,
    Unsupported,
    ExternalBlocked,
    MissingObservation,
}

impl SamplingStatus {
    /// Fold a provider evidence state and truncation flag into a status.
    #[must_use]
    pub const fn from_evidence_state(state: DiagnosticEvidenceState, truncated: bool) -> Self {
        match state {
            DiagnosticEvidenceState::Observed if truncated => Self::Partial,
            DiagnosticEvidenceState::Observed => Self::Completed,
            DiagnosticEvidenceState::MissingObservation => Self::MissingObservation,
            DiagnosticEvidenceState::PermissionDenied => Self::PermissionDenied,
            DiagnosticEvidenceState::Unsupported => Self::Unsupported,
            DiagnosticEvidenceState::ExternalBlocked => Self::ExternalBlocked,
        }
    }

    /// Workbench evidence state for this sampling status.
    ///
    /// Cancellation and identity mismatch have no current observation, so they
    /// fold to `MissingObservation`; timeout is an external block.
    #[must_use]
    pub const fn evidence_state(self) -> DiagnosticEvidenceState {
        match self {
            Self::Completed | Self::Partial => DiagnosticEvidenceState::Observed,
            Self::TimedOut | Self::ExternalBlocked => DiagnosticEvidenceState::ExternalBlocked,
            Self::Cancelled | Self::IdentityMismatch | Self::MissingObservation => {
                DiagnosticEvidenceState::MissingObservation
            }
            Self::PermissionDenied => DiagnosticEvidenceState::PermissionDenied,
            Self::Unsupported => DiagnosticEvidenceState::Unsupported,
        }
    }
}

/// Bounded stack frames for one thread, with explicit evidence state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadStack {
    pub state: DiagnosticEvidenceState,
    pub frames: Vec<String>,
    #[serde(default)]
    pub truncated_frames: u64,
    #[serde(default)]
    pub truncated_bytes: u64,
}

/// One typed per-thread sample inside a process sample.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadSample {
    pub tid: u32,
    pub comm: String,
    pub state: ThreadState,
    pub wchan: Option<String>,
    pub wchan_state: DiagnosticEvidenceState,
    pub wait_kind: Option<ThreadWaitKind>,
    pub stack: ThreadStack,
}

/// One bounded process sampling pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessSample {
    pub captured_at_ms: u64,
    pub threads: Vec<ThreadSample>,
    #[serde(default)]
    pub truncated_threads: u64,
    #[serde(default)]
    pub unreadable_threads: u64,
}

/// Redaction policy applied to every assembled diagnostic report.
///
/// Only the fully redacted policy exists; reports never carry an environment
/// section or raw secret values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticRedactionPolicy {
    #[default]
    Redacted,
}

/// Sanitize and redact one bounded diagnostic text field.
///
/// Control characters become spaces, whitespace collapses, sensitive
/// `KEY=VALUE` tokens are masked, and the result is capped to `max_chars`
/// Unicode scalar values with an ellipsis when truncated.
#[must_use]
pub fn redact_diagnostic_text(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let cleaned: String = text
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let joined = cleaned
        .split_whitespace()
        .map(|token| match token.split_once('=') {
            Some((key, _)) if is_sensitive_environment_key(key.trim_start_matches('-')) => {
                format!("{}=[redacted]", key.trim_start_matches('-'))
            }
            _ => token.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    if joined.chars().count() <= max_chars {
        return joined;
    }
    let mut bounded: String = joined.chars().take(max_chars - 1).collect();
    bounded.push('…');
    bounded
}

/// Assembled on-demand process diagnostic report.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProcessDiagnosticReport {
    pub schema: DiagnosticSchema,
    pub source: DiagnosticSourceIdentity,
    pub identity: ProcessLiveKey,
    pub collected_at_ms: u64,
    pub status: SamplingStatus,
    pub redaction: DiagnosticRedactionPolicy,
    pub limits: SamplingLimits,
    pub samples: Vec<ProcessSample>,
    pub truncated_samples: u64,
    pub truncated_threads: u64,
    pub unreadable_threads: u64,
    pub truncated_stack_frames: u64,
    pub truncated_bytes: u64,
    pub total_bytes: usize,
}

impl ProcessDiagnosticReport {
    /// Assemble a bounded, redacted report from provider samples.
    ///
    /// Limits are clamped; non-observed statuses drop any samples instead of
    /// fabricating observations; empty results become `MissingObservation`;
    /// every truncation or unavailable nested section marks the report
    /// `Partial`. Redaction is always the mandatory redacted policy.
    #[must_use]
    pub fn from_sampling(
        source: DiagnosticSourceIdentity,
        request: &SamplingRequest,
        collected_at_ms: u64,
        status: SamplingStatus,
        samples: Vec<ProcessSample>,
    ) -> Self {
        let limits = request.limits.clamped();
        let mut report = Self {
            schema: PROCESS_DIAGNOSTIC_SCHEMA,
            source,
            identity: request.target,
            collected_at_ms,
            status,
            redaction: DiagnosticRedactionPolicy::Redacted,
            limits,
            samples: Vec::new(),
            truncated_samples: 0,
            truncated_threads: 0,
            unreadable_threads: 0,
            truncated_stack_frames: 0,
            truncated_bytes: 0,
            total_bytes: 0,
        };
        if !status.evidence_state().is_observed() {
            return report;
        }
        let mut remaining_total = limits.max_total_bytes;
        for sample in samples {
            if report.samples.len() >= limits.max_samples {
                report.truncated_samples = report.truncated_samples.saturating_add(1);
                continue;
            }
            let ProcessSample {
                captured_at_ms,
                threads,
                truncated_threads: sample_truncated,
                unreadable_threads: sample_unreadable,
            } = sample;
            let total = threads.len();
            let keep = total.min(limits.max_threads);
            let extra = (total - keep) as u64;
            let mut sample_truncated = sample_truncated.saturating_add(extra);
            report.truncated_threads = report.truncated_threads.saturating_add(sample_truncated);
            report.unreadable_threads = report.unreadable_threads.saturating_add(sample_unreadable);
            let mut bounded_threads = Vec::with_capacity(keep);
            for thread in threads.into_iter().take(keep) {
                let comm = redact_diagnostic_text(&thread.comm, MAX_SAMPLING_COMM_CHARS);
                let wchan_state = thread.wchan_state;
                let wchan = if wchan_state.is_observed() {
                    thread
                        .wchan
                        .map(|value| redact_diagnostic_text(&value, MAX_WCHAN_SYMBOL_CHARS))
                } else {
                    None
                };
                let base_bytes = comm.len() + wchan.as_deref().map_or(0, str::len);
                if base_bytes > remaining_total {
                    report.truncated_threads = report.truncated_threads.saturating_add(1);
                    report.truncated_bytes =
                        report.truncated_bytes.saturating_add(base_bytes as u64);
                    sample_truncated = sample_truncated.saturating_add(1);
                    continue;
                }
                remaining_total -= base_bytes;
                let mut stack = thread.stack;
                if !stack.state.is_observed() {
                    stack.frames.clear();
                    stack.truncated_frames = 0;
                    stack.truncated_bytes = 0;
                } else {
                    let original_frames = stack.truncated_frames;
                    let original_bytes = stack.truncated_bytes;
                    let total_frames = stack.frames.len();
                    let keep_frames = total_frames.min(limits.max_stack_frames);
                    let mut dropped_frames = (total_frames - keep_frames) as u64;
                    let mut dropped_bytes = 0_u64;
                    let mut used_thread_bytes = 0_usize;
                    let mut frames = Vec::with_capacity(keep_frames);
                    for frame in stack.frames.into_iter().take(keep_frames) {
                        let frame = redact_diagnostic_text(&frame, MAX_SAMPLING_STACK_FRAME_CHARS);
                        let frame_bytes = frame.len();
                        if used_thread_bytes.saturating_add(frame_bytes) > limits.max_stack_bytes
                            || frame_bytes > remaining_total
                        {
                            dropped_frames = dropped_frames.saturating_add(1);
                            dropped_bytes = dropped_bytes.saturating_add(frame_bytes as u64);
                            continue;
                        }
                        used_thread_bytes += frame_bytes;
                        remaining_total -= frame_bytes;
                        frames.push(frame);
                    }
                    let frames_truncated = original_frames.saturating_add(dropped_frames);
                    let bytes_truncated = original_bytes.saturating_add(dropped_bytes);
                    report.truncated_stack_frames = report
                        .truncated_stack_frames
                        .saturating_add(frames_truncated);
                    report.truncated_bytes = report.truncated_bytes.saturating_add(bytes_truncated);
                    stack.frames = frames;
                    stack.truncated_frames = frames_truncated;
                    stack.truncated_bytes = bytes_truncated;
                }
                bounded_threads.push(ThreadSample {
                    tid: thread.tid,
                    comm,
                    state: thread.state,
                    wchan,
                    wchan_state,
                    wait_kind: thread.wait_kind,
                    stack,
                });
            }
            report.samples.push(ProcessSample {
                captured_at_ms,
                threads: bounded_threads,
                truncated_threads: sample_truncated,
                unreadable_threads: sample_unreadable,
            });
        }
        report.total_bytes = limits.max_total_bytes - remaining_total;
        let kept_threads: usize = report
            .samples
            .iter()
            .map(|sample| sample.threads.len())
            .sum();
        let nested_unavailable = report.samples.iter().any(|sample| {
            sample.threads.iter().any(|thread| {
                !thread.stack.state.is_observed() || !thread.wchan_state.is_observed()
            })
        });
        let truncated = report.truncated_samples > 0
            || report.truncated_threads > 0
            || report.unreadable_threads > 0
            || report.truncated_stack_frames > 0
            || report.truncated_bytes > 0;
        if kept_threads == 0 {
            report.samples.clear();
            report.status = SamplingStatus::MissingObservation;
            report.total_bytes = 0;
        } else if truncated || nested_unavailable || status == SamplingStatus::Partial {
            report.status = SamplingStatus::Partial;
        } else {
            report.status = SamplingStatus::Completed;
        }
        report
    }

    /// Pretty-print the report as an externally parseable JSON document.
    pub fn encode_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

/// Prefix required for a file name inside the controlled temp destination.
pub const CONTROLLED_CORE_DUMP_PREFIX: &str = "taskforest-coredump-";
/// Maximum length of a core-dump confirmation token.
pub const MAX_CORE_DUMP_CONFIRMATION_TOKEN_CHARS: usize = 128;
/// Maximum length of one core-dump audit text field.
pub const MAX_CORE_DUMP_AUDIT_TEXT_CHARS: usize = 256;
/// Hard ceiling on a core-dump artifact size.
pub const MAX_CORE_DUMP_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Hard ceiling on a core-dump timeout.
pub const MAX_CORE_DUMP_TIMEOUT_MS: u64 = 120_000;

/// Platform axis for pure on-demand diagnostic support decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticPlatform {
    Linux,
    Windows,
    MacOs,
}

/// Pure sampling support state; only the Linux provider seam ships here.
#[must_use]
pub const fn sampling_platform_support(platform: DiagnosticPlatform) -> DiagnosticEvidenceState {
    match platform {
        DiagnosticPlatform::Linux => DiagnosticEvidenceState::Observed,
        _ => DiagnosticEvidenceState::Unsupported,
    }
}

/// Pure core-dump support state; macOS is deferred and typed unsupported.
#[must_use]
pub const fn core_dump_platform_support(platform: DiagnosticPlatform) -> DiagnosticEvidenceState {
    match platform {
        DiagnosticPlatform::Linux | DiagnosticPlatform::Windows => {
            DiagnosticEvidenceState::Observed
        }
        DiagnosticPlatform::MacOs => DiagnosticEvidenceState::Unsupported,
    }
}

/// Size and time bounds for one core-dump request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreDumpLimits {
    pub max_size_bytes: u64,
    pub timeout_ms: u64,
}

impl Default for CoreDumpLimits {
    fn default() -> Self {
        Self {
            max_size_bytes: 256 * 1024 * 1024,
            timeout_ms: 30_000,
        }
    }
}

/// Which destination policy a core-dump request follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreDumpDestinationKind {
    UserSelected,
    ControlledTemp,
}

/// Validated-shape destination path plus its policy kind.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CoreDumpDestination {
    pub path: PathBuf,
    pub kind: CoreDumpDestinationKind,
}

/// Typed destination-policy violation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreDumpDestinationIssue {
    Empty,
    NotAbsolute,
    MissingFileName,
    ParentTraversal,
    ControlCharacter,
    NonUtf8,
    ControlledTempPrefix,
}

fn validate_destination_path(
    path: &Path,
    kind: CoreDumpDestinationKind,
) -> Result<(), CoreDumpDestinationIssue> {
    if path.as_os_str().is_empty() {
        return Err(CoreDumpDestinationIssue::Empty);
    }
    let text = path.to_str().ok_or(CoreDumpDestinationIssue::NonUtf8)?;
    if text.chars().any(char::is_control) {
        return Err(CoreDumpDestinationIssue::ControlCharacter);
    }
    if !path.is_absolute() {
        return Err(CoreDumpDestinationIssue::NotAbsolute);
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(CoreDumpDestinationIssue::ParentTraversal);
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty() && *name != "." && *name != "..")
        .ok_or(CoreDumpDestinationIssue::MissingFileName)?;
    if kind == CoreDumpDestinationKind::ControlledTemp
        && !file_name.starts_with(CONTROLLED_CORE_DUMP_PREFIX)
    {
        return Err(CoreDumpDestinationIssue::ControlledTempPrefix);
    }
    Ok(())
}

/// Typed confirmation token bound to one exact process identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CoreDumpConfirmationToken(String);

impl CoreDumpConfirmationToken {
    /// Deterministic expected token for the exact target identity.
    #[must_use]
    pub fn expected_for(target: ProcessLiveKey) -> Self {
        Self(format!(
            "coredump-confirm:{}:{}",
            target.pid(),
            target.start_token()
        ))
    }
}

/// Typed confirmation bound to the exact target the operator confirmed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreDumpConfirmation {
    pub acknowledged: bool,
    pub target: ProcessLiveKey,
    pub token: CoreDumpConfirmationToken,
}

/// Explicit permission gate for a core-dump request; default is not granted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreDumpPermissionGate {
    #[default]
    NotGranted,
    Granted,
    Denied,
}

/// Audit metadata carried by a core-dump request and plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreDumpAudit {
    pub request_id: String,
    pub requested_by: String,
    pub requested_at_ms: u64,
    #[serde(default)]
    pub reason: Option<String>,
}

impl CoreDumpAudit {
    fn validate(&self) -> Result<(), CoreDumpValidationError> {
        let check = |text: &str, field: CoreDumpAuditField| {
            if text.trim().is_empty()
                || text.trim().chars().count() > MAX_CORE_DUMP_AUDIT_TEXT_CHARS
            {
                Err(CoreDumpValidationError::InvalidAuditField { field })
            } else {
                Ok(())
            }
        };
        check(&self.request_id, CoreDumpAuditField::RequestId)?;
        check(&self.requested_by, CoreDumpAuditField::RequestedBy)?;
        if let Some(reason) = &self.reason {
            check(reason, CoreDumpAuditField::Reason)?;
        }
        Ok(())
    }
}

/// Audit field that failed request validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreDumpAuditField {
    RequestId,
    RequestedBy,
    Reason,
}

/// Rollback policy fields carried into the core-dump plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreDumpRollbackPolicy {
    pub remove_partial_on_failure: bool,
    pub remove_on_cancel: bool,
}

/// Feature policy for core-dump requests; default is off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreDumpPolicy {
    pub enabled: bool,
}

/// Request to plan one confirmed core dump; validation-only, no OS write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreDumpRequest {
    pub target: ProcessLiveKey,
    pub confirmation: CoreDumpConfirmation,
    pub destination: CoreDumpDestination,
    pub limits: CoreDumpLimits,
    pub audit: CoreDumpAudit,
    pub permission: CoreDumpPermissionGate,
    pub rollback: CoreDumpRollbackPolicy,
}

/// Validated core-dump plan; a native adapter must still revalidate identity,
/// permission, and destination before any OS write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreDumpPlan {
    pub target: ProcessLiveKey,
    pub destination: PathBuf,
    pub destination_kind: CoreDumpDestinationKind,
    pub limits: CoreDumpLimits,
    pub audit: CoreDumpAudit,
    pub rollback: CoreDumpRollbackPolicy,
    pub platform: DiagnosticPlatform,
    pub permission: CoreDumpPermissionGate,
}

/// Typed limit field that failed core-dump request validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreDumpLimitField {
    MaxSizeBytes,
    TimeoutMs,
}

/// Typed fail-closed reason a core-dump request was rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum CoreDumpValidationError {
    FeatureDisabled,
    PlatformUnsupported { platform: DiagnosticPlatform },
    PermissionNotGranted,
    ConfirmationRequired,
    ConfirmationTargetMismatch,
    ConfirmationTokenMismatch,
    IdentityUnverified,
    IdentityMismatch,
    InvalidAuditField { field: CoreDumpAuditField },
    InvalidDestination { issue: CoreDumpDestinationIssue },
    InvalidLimits { field: CoreDumpLimitField },
}

/// Validate a core-dump request into a pure plan (no OS write).
///
/// Fails closed when the feature is off, the platform is unsupported,
/// permission was not explicitly granted, confirmation is missing or not
/// bound to the exact target/token, the current identity is missing or
/// mismatched, audit fields are invalid, the destination violates policy, or
/// limits are zero.
pub fn plan_core_dump(
    request: &CoreDumpRequest,
    policy: &CoreDumpPolicy,
    platform: DiagnosticPlatform,
    current_identity: Option<ProcessIdentity>,
) -> Result<CoreDumpPlan, CoreDumpValidationError> {
    if !policy.enabled {
        return Err(CoreDumpValidationError::FeatureDisabled);
    }
    if core_dump_platform_support(platform) != DiagnosticEvidenceState::Observed {
        return Err(CoreDumpValidationError::PlatformUnsupported { platform });
    }
    if request.permission != CoreDumpPermissionGate::Granted {
        return Err(CoreDumpValidationError::PermissionNotGranted);
    }
    if !request.confirmation.acknowledged {
        return Err(CoreDumpValidationError::ConfirmationRequired);
    }
    if request.confirmation.target != request.target {
        return Err(CoreDumpValidationError::ConfirmationTargetMismatch);
    }
    if request.confirmation.token != CoreDumpConfirmationToken::expected_for(request.target) {
        return Err(CoreDumpValidationError::ConfirmationTokenMismatch);
    }
    let Some(identity) = current_identity else {
        return Err(CoreDumpValidationError::IdentityUnverified);
    };
    if !request.target.matches(identity) {
        return Err(CoreDumpValidationError::IdentityMismatch);
    }
    request.audit.validate()?;
    validate_destination_path(&request.destination.path, request.destination.kind)
        .map_err(|issue| CoreDumpValidationError::InvalidDestination { issue })?;
    let limits = CoreDumpLimits {
        max_size_bytes: request.limits.max_size_bytes.min(MAX_CORE_DUMP_MAX_BYTES),
        timeout_ms: request.limits.timeout_ms.min(MAX_CORE_DUMP_TIMEOUT_MS),
    };
    if limits.max_size_bytes == 0 {
        return Err(CoreDumpValidationError::InvalidLimits {
            field: CoreDumpLimitField::MaxSizeBytes,
        });
    }
    if limits.timeout_ms == 0 {
        return Err(CoreDumpValidationError::InvalidLimits {
            field: CoreDumpLimitField::TimeoutMs,
        });
    }
    Ok(CoreDumpPlan {
        target: request.target,
        destination: request.destination.path.clone(),
        destination_kind: request.destination.kind,
        limits,
        audit: request.audit.clone(),
        rollback: request.rollback,
        platform,
        permission: request.permission,
    })
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_on_demand_diagnostics_tests.rs"]
mod tests;
