//! Typed snapshot/report schedule vocabulary, validation, retry and receipts
//! (OPS-0902).
//!
//! A schedule is disabled by default, references an existing diagnostic report
//! schema and redaction policy (`DIAG-0801/0802/0809`) without inventing report
//! content, and carries an explicit retention count. Planning is a pure
//! function over a supplied `now_ms`; nothing here reads a clock or deletes a
//! file.

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::REDACTION_MANIFEST_SCHEMA;
use crate::core::failure::FailureKind;
use crate::core::snapshot_diff::{SNAPSHOT_DIFF_SCHEMA_ID, SNAPSHOT_DIFF_SCHEMA_VERSION};
use crate::core::trace_export::{TRACE_EXPORT_SCHEMA_ID, TRACE_EXPORT_SCHEMA_VERSION};

use super::timezone::SnapshotScheduleTimezone;

/// Maximum character length of a schedule identifier.
pub const MAX_SCHEDULE_ID_CHARS: usize = 128;
/// Maximum absolute UTC offset modeled by the schedule timezone (±14 hours).
pub const MAX_SCHEDULE_TIMEZONE_OFFSET_MINUTES: i16 = 14 * 60;
/// Maximum explicit timezone transitions stored on one schedule.
pub const MAX_SCHEDULE_TIMEZONE_TRANSITIONS: usize = 64;
/// Maximum explicit report retention count accepted.
pub const MAX_SCHEDULE_RETENTION_COUNT: u32 = 10_000;
/// Maximum retry attempts (including the first attempt).
pub const MAX_SCHEDULE_RETRY_ATTEMPTS: u8 = 5;
/// Maximum allowed retry backoff ceiling (24 hours).
pub const MAX_SCHEDULE_RETRY_BACKOFF_MS: u64 = 24 * 60 * 60 * 1_000;

/// Weekday for weekly local-time cadences (Monday = 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleWeekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl ScheduleWeekday {
    /// Every weekday in calendar order.
    pub const ALL: [Self; 7] = [
        Self::Monday,
        Self::Tuesday,
        Self::Wednesday,
        Self::Thursday,
        Self::Friday,
        Self::Saturday,
        Self::Sunday,
    ];

    /// Calendar index (`Monday` = 0 … `Sunday` = 6).
    #[must_use]
    pub const fn index(self) -> u8 {
        match self {
            Self::Monday => 0,
            Self::Tuesday => 1,
            Self::Wednesday => 2,
            Self::Thursday => 3,
            Self::Friday => 4,
            Self::Saturday => 5,
            Self::Sunday => 6,
        }
    }

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Monday => "monday",
            Self::Tuesday => "tuesday",
            Self::Wednesday => "wednesday",
            Self::Thursday => "thursday",
            Self::Friday => "friday",
            Self::Saturday => "saturday",
            Self::Sunday => "sunday",
        }
    }

    /// Build from a Monday-zero index.
    #[must_use]
    pub const fn from_index(index: u8) -> Option<Self> {
        match index {
            0 => Some(Self::Monday),
            1 => Some(Self::Tuesday),
            2 => Some(Self::Wednesday),
            3 => Some(Self::Thursday),
            4 => Some(Self::Friday),
            5 => Some(Self::Saturday),
            6 => Some(Self::Sunday),
            _ => None,
        }
    }
}

/// Fixed interval or simple daily/weekly local-time cadence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotScheduleCadence {
    /// Fixed cadence anchored at `SnapshotSchedule::start_ms`.
    Interval { interval_ms: u64 },
    /// One local wall-clock time each day.
    Daily { local_hour: u8, local_minute: u8 },
    /// One local wall-clock time on a fixed weekday each week.
    Weekly {
        weekday: ScheduleWeekday,
        local_hour: u8,
        local_minute: u8,
    },
}

impl SnapshotScheduleCadence {
    /// Validate interval bounds and local wall-clock components.
    pub fn validate(self) -> Result<(), SnapshotScheduleError> {
        match self {
            Self::Interval { interval_ms: 0 } => Err(SnapshotScheduleError::InvalidInterval),
            Self::Interval { .. } => Ok(()),
            Self::Daily {
                local_hour,
                local_minute,
            }
            | Self::Weekly {
                local_hour,
                local_minute,
                ..
            } => validate_local_time_components(local_hour, local_minute),
        }
    }

    /// Stable machine-readable cadence kind.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Interval { .. } => "interval",
            Self::Daily { .. } => "daily",
            Self::Weekly { .. } => "weekly",
        }
    }
}

/// Which existing diagnostic report contract a schedule references.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotReportKind {
    /// `DIAG-0801` typed snapshot diff.
    SnapshotDiff,
    /// `DIAG-0802` Chrome trace / Perfetto export.
    ChromeTrace,
    /// `DIAG-0809` redaction manifest / compliance receipt.
    RedactionManifest,
}

impl SnapshotReportKind {
    #[must_use]
    pub const fn schema_id(self) -> &'static str {
        match self {
            Self::SnapshotDiff => SNAPSHOT_DIFF_SCHEMA_ID,
            Self::ChromeTrace => TRACE_EXPORT_SCHEMA_ID,
            Self::RedactionManifest => REDACTION_MANIFEST_SCHEMA.id,
        }
    }

    #[must_use]
    pub const fn schema_version(self) -> u32 {
        match self {
            Self::SnapshotDiff => SNAPSHOT_DIFF_SCHEMA_VERSION,
            Self::ChromeTrace => TRACE_EXPORT_SCHEMA_VERSION,
            Self::RedactionManifest => REDACTION_MANIFEST_SCHEMA.version,
        }
    }

    /// The diagnostic task identifier this report kind belongs to.
    #[must_use]
    pub const fn diagnostic_task_id(self) -> &'static str {
        match self {
            Self::SnapshotDiff => "DIAG-0801",
            Self::ChromeTrace => "DIAG-0802",
            Self::RedactionManifest => "DIAG-0809",
        }
    }

    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::SnapshotDiff => "snapshot_diff",
            Self::ChromeTrace => "chrome_trace",
            Self::RedactionManifest => "redaction_manifest",
        }
    }
}

/// Redaction policy reference carried by a scheduled report. `DiagnosticBundle`
/// is the `DIAG-0809` field-level redaction manifest contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotRedactionPolicy {
    DiagnosticBundle,
}

impl SnapshotRedactionPolicy {
    #[must_use]
    pub const fn schema_id(self) -> &'static str {
        match self {
            Self::DiagnosticBundle => REDACTION_MANIFEST_SCHEMA.id,
        }
    }

    #[must_use]
    pub const fn schema_version(self) -> u32 {
        match self {
            Self::DiagnosticBundle => REDACTION_MANIFEST_SCHEMA.version,
        }
    }

    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::DiagnosticBundle => "diagnostic_bundle",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotRedactionReference {
    pub policy: SnapshotRedactionPolicy,
    pub schema_id: String,
    pub schema_version: u32,
}

impl SnapshotRedactionReference {
    #[must_use]
    pub fn diagnostic_bundle() -> Self {
        let policy = SnapshotRedactionPolicy::DiagnosticBundle;
        Self {
            policy,
            schema_id: policy.schema_id().to_owned(),
            schema_version: policy.schema_version(),
        }
    }

    pub fn validate(&self) -> Result<(), SnapshotScheduleError> {
        if self.schema_id != self.policy.schema_id() {
            return Err(SnapshotScheduleError::InvalidRedactionSchema {
                expected_id: self.policy.schema_id().to_owned(),
                actual_id: self.schema_id.clone(),
            });
        }
        if self.schema_version != self.policy.schema_version() {
            return Err(SnapshotScheduleError::InvalidRedactionVersion {
                expected_version: self.policy.schema_version(),
                actual_version: self.schema_version,
            });
        }
        Ok(())
    }
}

/// Typed report format/schema reference; the schedule never carries content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotReportReference {
    pub kind: SnapshotReportKind,
    pub schema_id: String,
    pub schema_version: u32,
    pub redaction: SnapshotRedactionReference,
}

impl SnapshotReportReference {
    #[must_use]
    pub fn for_kind(kind: SnapshotReportKind) -> Self {
        Self {
            kind,
            schema_id: kind.schema_id().to_owned(),
            schema_version: kind.schema_version(),
            redaction: SnapshotRedactionReference::diagnostic_bundle(),
        }
    }

    #[must_use]
    pub fn snapshot_diff() -> Self {
        Self::for_kind(SnapshotReportKind::SnapshotDiff)
    }

    #[must_use]
    pub fn chrome_trace() -> Self {
        Self::for_kind(SnapshotReportKind::ChromeTrace)
    }

    #[must_use]
    pub fn redaction_manifest() -> Self {
        Self::for_kind(SnapshotReportKind::RedactionManifest)
    }

    pub fn validate(&self) -> Result<(), SnapshotScheduleError> {
        if self.schema_id != self.kind.schema_id() {
            return Err(SnapshotScheduleError::InvalidReportSchema {
                kind: self.kind,
                expected_id: self.kind.schema_id().to_owned(),
                actual_id: self.schema_id.clone(),
            });
        }
        if self.schema_version != self.kind.schema_version() {
            return Err(SnapshotScheduleError::InvalidReportVersion {
                kind: self.kind,
                expected_version: self.kind.schema_version(),
                actual_version: self.schema_version,
            });
        }
        self.redaction.validate()
    }
}

/// Policy for a local wall-clock time skipped by a spring-forward transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkippedLocalTimePolicy {
    /// Emit a typed skipped-receipt and wait for the next real occurrence.
    Skip,
    /// Run at the transition instant when the local clock jumps forward.
    RunAtTransition,
}

impl SkippedLocalTimePolicy {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::RunAtTransition => "run_at_transition",
        }
    }
}

/// Policy for a local wall-clock time that occurs twice on fall-back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatedLocalTimePolicy {
    /// Run once at the earlier (pre-transition) UTC occurrence.
    RunOnceAtEarlierOccurrence,
    /// Run once at the later (post-transition) UTC occurrence.
    RunOnceAtLaterOccurrence,
    /// Run at both real UTC occurrences.
    RunTwice,
}

impl RepeatedLocalTimePolicy {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::RunOnceAtEarlierOccurrence => "run_once_at_earlier_occurrence",
            Self::RunOnceAtLaterOccurrence => "run_once_at_later_occurrence",
            Self::RunTwice => "run_twice",
        }
    }
}

/// Policy for multiple scheduled windows elapsed before the planner runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissedWindowPolicy {
    /// Do not run missed windows; emit a typed skipped receipt.
    Skip,
    /// Run exactly one catch-up for the latest missed window.
    CatchUpOnce,
}

impl MissedWindowPolicy {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::CatchUpOnce => "catch_up_once",
        }
    }
}

/// Bounded retry policy with capped exponential backoff.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotRetryPolicy {
    /// Total attempts including the first, `1..=MAX_SCHEDULE_RETRY_ATTEMPTS`.
    pub max_attempts: u8,
    pub initial_backoff_ms: u64,
    pub max_backoff_ms: u64,
}

impl Default for SnapshotRetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            initial_backoff_ms: 60_000,
            max_backoff_ms: 3_600_000,
        }
    }
}

impl SnapshotRetryPolicy {
    pub fn validate(self) -> Result<(), SnapshotScheduleError> {
        if self.max_attempts == 0 || self.max_attempts > MAX_SCHEDULE_RETRY_ATTEMPTS {
            return Err(SnapshotScheduleError::InvalidRetryAttempts {
                max_attempts: self.max_attempts,
                max_allowed: MAX_SCHEDULE_RETRY_ATTEMPTS,
            });
        }
        if self.initial_backoff_ms == 0 {
            return Err(SnapshotScheduleError::ZeroRetryBackoff);
        }
        if self.max_backoff_ms < self.initial_backoff_ms {
            return Err(SnapshotScheduleError::InvalidRetryBackoff {
                initial_backoff_ms: self.initial_backoff_ms,
                max_backoff_ms: self.max_backoff_ms,
            });
        }
        if self.max_backoff_ms > MAX_SCHEDULE_RETRY_BACKOFF_MS {
            return Err(SnapshotScheduleError::RetryBackoffTooLarge {
                max_backoff_ms: self.max_backoff_ms,
                limit_ms: MAX_SCHEDULE_RETRY_BACKOFF_MS,
            });
        }
        Ok(())
    }

    /// Backoff after one-based `failed_attempt` (1 → initial, 2 → 2×initial,
    /// …), capped at `max_backoff_ms`.
    #[must_use]
    pub fn backoff_delay_ms(self, failed_attempt: u8) -> Option<u64> {
        if failed_attempt == 0 {
            return None;
        }
        let exponent = failed_attempt.saturating_sub(1).min(31);
        let factor = 1u64.checked_shl(u32::from(exponent)).unwrap_or(u64::MAX);
        Some(
            self.initial_backoff_ms
                .saturating_mul(factor)
                .min(self.max_backoff_ms),
        )
    }
}

/// Typed run failure categories, including disk-full and permission-denied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotRunFailure {
    PermissionDenied,
    DiskFull,
    TimedOut,
    ProviderFault,
    Other(FailureKind),
}

impl SnapshotRunFailure {
    #[must_use]
    pub const fn is_retryable(self) -> bool {
        match self {
            Self::PermissionDenied | Self::DiskFull => false,
            Self::TimedOut | Self::ProviderFault => true,
            Self::Other(kind) => matches!(
                kind,
                FailureKind::TimedOut
                    | FailureKind::TemporarilyUnavailable
                    | FailureKind::ProviderFault
            ),
        }
    }

    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::PermissionDenied => "permission_denied",
            Self::DiskFull => "disk_full",
            Self::TimedOut => "timed_out",
            Self::ProviderFault => "provider_fault",
            Self::Other(_) => "other",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotRetryStopReason {
    NonRetryableFailure,
    AttemptsExhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotRetryDecision {
    RetryScheduled {
        next_attempt: u8,
        delay_ms: u64,
        retry_at_ms: u64,
    },
    NoRetry {
        reason: SnapshotRetryStopReason,
    },
}

/// Why a scheduled run was due or caught up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotRunTrigger {
    Scheduled,
    CatchUpOnce {
        first_missed_due_ms: u64,
        latest_missed_due_ms: u64,
    },
}

/// Typed explanation for a skipped run (DST gap or missed-window policy).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotRunSkipReason {
    DstSkippedLocalTime {
        local_wall_ms: i64,
        next_valid_utc_ms: Option<u64>,
        policy: SkippedLocalTimePolicy,
    },
    MissedWindowsSkipped {
        first_missed_due_ms: u64,
        latest_missed_due_ms: u64,
    },
}

/// Per-run typed outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotRunOutcome {
    /// Planner emitted a due/catch-up run that an adapter should execute.
    Started,
    Succeeded,
    Skipped {
        reason: SnapshotRunSkipReason,
    },
    Failed {
        failure: SnapshotRunFailure,
        retry: SnapshotRetryDecision,
    },
}

/// Deterministic per-run receipt carrying due/started/outcome/skip reason and
/// the explicit retention reference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotRunReceipt {
    pub schedule_id: String,
    pub report: SnapshotReportReference,
    /// Scheduled due instant; `None` when a DST-skipped local time has no UTC
    /// occurrence to attach a false timestamp to.
    pub due_ms: Option<u64>,
    /// Evaluation/start instant supplied by the caller for this run attempt.
    pub started_at_ms: u64,
    pub trigger: SnapshotRunTrigger,
    pub outcome: SnapshotRunOutcome,
    pub retention_count: u32,
}

/// Pure planner cursor state: the last handled due instant (exclusive lower
/// bound for the next scheduled window).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SnapshotScheduleState {
    pub cursor_ms: Option<u64>,
}

/// Result of one pure due-run planning call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotSchedulePlan {
    pub schedule_id: String,
    pub now_ms: u64,
    pub receipts: Vec<SnapshotRunReceipt>,
    pub next_due_ms: Option<u64>,
    pub next_state: SnapshotScheduleState,
    pub retention_count: u32,
}

/// A complete typed snapshot/report schedule. `enabled` is false by default,
/// and `retention_count` is explicit and never cleaned up implicitly.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotSchedule {
    pub id: String,
    #[serde(default)]
    pub enabled: bool,
    pub report: SnapshotReportReference,
    pub cadence: SnapshotScheduleCadence,
    pub timezone: SnapshotScheduleTimezone,
    pub skipped_local_time_policy: SkippedLocalTimePolicy,
    pub repeated_local_time_policy: RepeatedLocalTimePolicy,
    pub missed_window_policy: MissedWindowPolicy,
    pub retry_policy: SnapshotRetryPolicy,
    /// Explicit number of latest reports an external owner should retain. This
    /// model never deletes reports on its own.
    pub retention_count: u32,
    /// First eligible UTC instant and interval anchor.
    pub start_ms: u64,
}

impl SnapshotSchedule {
    /// Create a disabled schedule with explicit report/retention references.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        report: SnapshotReportReference,
        cadence: SnapshotScheduleCadence,
        timezone: SnapshotScheduleTimezone,
        start_ms: u64,
        retention_count: u32,
    ) -> Self {
        Self {
            id: id.into(),
            enabled: false,
            report,
            cadence,
            timezone,
            skipped_local_time_policy: SkippedLocalTimePolicy::Skip,
            repeated_local_time_policy: RepeatedLocalTimePolicy::RunOnceAtEarlierOccurrence,
            missed_window_policy: MissedWindowPolicy::Skip,
            retry_policy: SnapshotRetryPolicy::default(),
            retention_count,
            start_ms,
        }
    }

    /// Validate identity, schema references, timezone, cadence, retention and
    /// retry policy before planning.
    pub fn validate(&self) -> Result<(), SnapshotScheduleError> {
        if self.id.trim().is_empty() {
            return Err(SnapshotScheduleError::EmptyScheduleId);
        }
        if self.id.trim() != self.id {
            return Err(SnapshotScheduleError::ScheduleIdNotTrimmed);
        }
        if self.id.chars().count() > MAX_SCHEDULE_ID_CHARS {
            return Err(SnapshotScheduleError::ScheduleIdTooLong {
                max_chars: MAX_SCHEDULE_ID_CHARS,
            });
        }
        self.report.validate()?;
        self.cadence.validate()?;
        self.timezone.validate()?;
        if self.retention_count == 0 {
            return Err(SnapshotScheduleError::ZeroRetentionCount);
        }
        if self.retention_count > MAX_SCHEDULE_RETENTION_COUNT {
            return Err(SnapshotScheduleError::RetentionCountTooLarge {
                count: self.retention_count,
                max: MAX_SCHEDULE_RETENTION_COUNT,
            });
        }
        self.retry_policy.validate()?;
        Ok(())
    }
}

fn validate_local_time_components(
    local_hour: u8,
    local_minute: u8,
) -> Result<(), SnapshotScheduleError> {
    if local_hour > 23 || local_minute > 59 {
        return Err(SnapshotScheduleError::InvalidLocalTimeComponents {
            hour: local_hour,
            minute: local_minute,
        });
    }
    Ok(())
}

/// Structured schedule validation, local-time resolution and retry errors.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapshotScheduleError {
    EmptyScheduleId,
    ScheduleIdNotTrimmed,
    ScheduleIdTooLong {
        max_chars: usize,
    },
    InvalidReportSchema {
        kind: SnapshotReportKind,
        expected_id: String,
        actual_id: String,
    },
    InvalidReportVersion {
        kind: SnapshotReportKind,
        expected_version: u32,
        actual_version: u32,
    },
    InvalidRedactionSchema {
        expected_id: String,
        actual_id: String,
    },
    InvalidRedactionVersion {
        expected_version: u32,
        actual_version: u32,
    },
    InvalidInterval,
    InvalidLocalTimeComponents {
        hour: u8,
        minute: u8,
    },
    InvalidLocalDate {
        year: i32,
        month: u8,
        day: u8,
    },
    InvalidTimezoneOffset {
        offset_minutes: i16,
    },
    TooManyTimezoneTransitions {
        count: usize,
        max: usize,
    },
    TimezoneTransitionOrder {
        index: usize,
    },
    TimezoneTransitionDiscontinuity {
        index: usize,
    },
    TimezoneTransitionNoChange {
        index: usize,
    },
    ZeroRetentionCount,
    RetentionCountTooLarge {
        count: u32,
        max: u32,
    },
    InvalidRetryAttempts {
        max_attempts: u8,
        max_allowed: u8,
    },
    ZeroRetryBackoff,
    InvalidRetryBackoff {
        initial_backoff_ms: u64,
        max_backoff_ms: u64,
    },
    RetryBackoffTooLarge {
        max_backoff_ms: u64,
        limit_ms: u64,
    },
    InvalidAttemptNumber {
        attempt: u8,
    },
    ReceiptNotStarted,
    TimestampOutOfRange,
}
