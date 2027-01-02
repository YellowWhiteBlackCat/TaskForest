//! Scheduled snapshots and reports (OPS-0902).
//!
//! Pure, clock-free schedule model and deterministic due-run planner. A
//! schedule is disabled by default, references an existing `DIAG-0801/0802/0809`
//! report schema and redaction policy instead of inventing report content, and
//! carries an explicit retention count that this model never shrinks by hidden
//! cleanup. Cadences support fixed intervals and daily/weekly local wall-clock
//! times over an explicit-offset timezone with bounded DST transitions and
//! typed skipped/duplicated local-time policies. Missed windows, failure
//! retries, failures and per-run receipts are all typed; planning uses only the
//! caller-supplied `now_ms`.

mod planner;
mod timezone;
mod types;

pub use planner::{
    SnapshotScheduleLocalDayResolution, complete_snapshot_run_failure,
    complete_snapshot_run_success, plan_due_runs, plan_failure_retry, resolve_schedule_local_date,
};
pub use timezone::{
    LocalWallTimeResolution, ScheduleTimezoneTransition, SnapshotScheduleTimezone,
    schedule_local_wall_ms,
};
pub use types::{
    MAX_SCHEDULE_ID_CHARS, MAX_SCHEDULE_RETENTION_COUNT, MAX_SCHEDULE_RETRY_ATTEMPTS,
    MAX_SCHEDULE_RETRY_BACKOFF_MS, MAX_SCHEDULE_TIMEZONE_OFFSET_MINUTES,
    MAX_SCHEDULE_TIMEZONE_TRANSITIONS, MissedWindowPolicy, RepeatedLocalTimePolicy,
    ScheduleWeekday, SkippedLocalTimePolicy, SnapshotRedactionPolicy, SnapshotRedactionReference,
    SnapshotReportKind, SnapshotReportReference, SnapshotRetryDecision, SnapshotRetryPolicy,
    SnapshotRetryStopReason, SnapshotRunFailure, SnapshotRunOutcome, SnapshotRunReceipt,
    SnapshotRunSkipReason, SnapshotRunTrigger, SnapshotSchedule, SnapshotScheduleCadence,
    SnapshotScheduleError, SnapshotSchedulePlan, SnapshotScheduleState,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_snapshot_schedule_tests.rs"]
mod tests;
