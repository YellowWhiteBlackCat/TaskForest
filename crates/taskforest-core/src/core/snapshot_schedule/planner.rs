//! Pure deterministic due-run planner, local-time policy application and
//! bounded retry decisions for snapshot/report schedules (OPS-0902).

use serde::{Deserialize, Serialize};

use super::timezone::{
    DAY_MS, LocalWallTimeResolution, local_day_serial_at, local_wall_ms_for_day,
    schedule_local_wall_ms, weekday_for_day_serial,
};
use super::types::{
    MissedWindowPolicy, RepeatedLocalTimePolicy, SkippedLocalTimePolicy, SnapshotRetryDecision,
    SnapshotRetryPolicy, SnapshotRetryStopReason, SnapshotRunFailure, SnapshotRunOutcome,
    SnapshotRunReceipt, SnapshotRunSkipReason, SnapshotRunTrigger, SnapshotSchedule,
    SnapshotScheduleCadence, SnapshotScheduleError, SnapshotSchedulePlan, SnapshotScheduleState,
};

const MAX_SCHEDULE_LOOKBACK_DAYS: i64 = 64;
const MAX_SKIPPED_SCAN_STEPS: u8 = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
enum DayResolution {
    Occurrences(Vec<u64>),
    Skipped {
        local_wall_ms: i64,
        next_valid_utc_ms: Option<u64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ScheduledEvent {
    Occurrence(u64),
    Skipped {
        local_wall_ms: i64,
        next_valid_utc_ms: Option<u64>,
    },
}

/// Pure due-run planning over a caller-supplied `now_ms`.
///
/// A disabled schedule produces no receipts and no next due time. An enabled
/// schedule emits at most one deterministic receipt per call: a started run
/// for one due window or capped catch-up, a typed skipped receipt for a missed
/// window policy or DST-skipped local time, or no receipt when the next window
/// is still in the future.
pub fn plan_due_runs(
    schedule: &SnapshotSchedule,
    state: &SnapshotScheduleState,
    now_ms: u64,
) -> Result<SnapshotSchedulePlan, SnapshotScheduleError> {
    schedule.validate()?;
    if !schedule.enabled {
        return Ok(SnapshotSchedulePlan {
            schedule_id: schedule.id.clone(),
            now_ms,
            receipts: Vec::new(),
            next_due_ms: None,
            next_state: state.clone(),
            retention_count: schedule.retention_count,
        });
    }
    let search_from = match state.cursor_ms {
        Some(cursor) => cursor.checked_add(1),
        None => Some(schedule.start_ms),
    };
    let Some(search_from) = search_from else {
        return Ok(empty_plan(schedule, state, now_ms));
    };
    let Some(event) = first_event_at_or_after(schedule, search_from)? else {
        return Ok(empty_plan(schedule, state, now_ms));
    };
    match event {
        ScheduledEvent::Skipped {
            local_wall_ms,
            next_valid_utc_ms,
        } => {
            let anchor = next_valid_utc_ms
                .unwrap_or_else(|| u64::try_from(local_wall_ms.max(0)).unwrap_or(0));
            if now_ms < anchor {
                let next_due_ms = next_due_occurrence_at_or_after(schedule, search_from)?;
                return Ok(SnapshotSchedulePlan {
                    schedule_id: schedule.id.clone(),
                    now_ms,
                    receipts: Vec::new(),
                    next_due_ms,
                    next_state: state.clone(),
                    retention_count: schedule.retention_count,
                });
            }
            let resume_cursor = next_valid_utc_ms.unwrap_or(now_ms);
            let receipt = SnapshotRunReceipt {
                schedule_id: schedule.id.clone(),
                report: schedule.report.clone(),
                due_ms: None,
                started_at_ms: now_ms,
                trigger: SnapshotRunTrigger::Scheduled,
                outcome: SnapshotRunOutcome::Skipped {
                    reason: SnapshotRunSkipReason::DstSkippedLocalTime {
                        local_wall_ms,
                        next_valid_utc_ms,
                        policy: schedule.skipped_local_time_policy,
                    },
                },
                retention_count: schedule.retention_count,
            };
            let next_due_ms =
                next_due_occurrence_at_or_after(schedule, resume_cursor.saturating_add(1))?;
            Ok(SnapshotSchedulePlan {
                schedule_id: schedule.id.clone(),
                now_ms,
                receipts: vec![receipt],
                next_due_ms,
                next_state: SnapshotScheduleState {
                    cursor_ms: Some(resume_cursor),
                },
                retention_count: schedule.retention_count,
            })
        }
        ScheduledEvent::Occurrence(first_due) => {
            if first_due > now_ms {
                return Ok(SnapshotSchedulePlan {
                    schedule_id: schedule.id.clone(),
                    now_ms,
                    receipts: Vec::new(),
                    next_due_ms: Some(first_due),
                    next_state: state.clone(),
                    retention_count: schedule.retention_count,
                });
            }
            let next_after_first =
                next_due_occurrence_at_or_after(schedule, first_due.saturating_add(1))?;
            let multiple_due = next_after_first.filter(|due| *due <= now_ms);
            if let Some(second_due) = multiple_due {
                let latest_due = latest_occurrence_at_or_before(schedule, now_ms, first_due)?
                    .unwrap_or(second_due);
                let next_due_ms =
                    next_due_occurrence_at_or_after(schedule, latest_due.saturating_add(1))?;
                let (trigger, outcome) = match schedule.missed_window_policy {
                    MissedWindowPolicy::Skip => (
                        SnapshotRunTrigger::Scheduled,
                        SnapshotRunOutcome::Skipped {
                            reason: SnapshotRunSkipReason::MissedWindowsSkipped {
                                first_missed_due_ms: first_due,
                                latest_missed_due_ms: latest_due,
                            },
                        },
                    ),
                    MissedWindowPolicy::CatchUpOnce => (
                        SnapshotRunTrigger::CatchUpOnce {
                            first_missed_due_ms: first_due,
                            latest_missed_due_ms: latest_due,
                        },
                        SnapshotRunOutcome::Started,
                    ),
                };
                let receipt = SnapshotRunReceipt {
                    schedule_id: schedule.id.clone(),
                    report: schedule.report.clone(),
                    due_ms: Some(latest_due),
                    started_at_ms: now_ms,
                    trigger,
                    outcome,
                    retention_count: schedule.retention_count,
                };
                return Ok(SnapshotSchedulePlan {
                    schedule_id: schedule.id.clone(),
                    now_ms,
                    receipts: vec![receipt],
                    next_due_ms,
                    next_state: SnapshotScheduleState {
                        cursor_ms: Some(latest_due),
                    },
                    retention_count: schedule.retention_count,
                });
            }
            let receipt = SnapshotRunReceipt {
                schedule_id: schedule.id.clone(),
                report: schedule.report.clone(),
                due_ms: Some(first_due),
                started_at_ms: now_ms,
                trigger: SnapshotRunTrigger::Scheduled,
                outcome: SnapshotRunOutcome::Started,
                retention_count: schedule.retention_count,
            };
            Ok(SnapshotSchedulePlan {
                schedule_id: schedule.id.clone(),
                now_ms,
                receipts: vec![receipt],
                next_due_ms: next_after_first,
                next_state: SnapshotScheduleState {
                    cursor_ms: Some(first_due),
                },
                retention_count: schedule.retention_count,
            })
        }
    }
}

fn empty_plan(
    schedule: &SnapshotSchedule,
    state: &SnapshotScheduleState,
    now_ms: u64,
) -> SnapshotSchedulePlan {
    SnapshotSchedulePlan {
        schedule_id: schedule.id.clone(),
        now_ms,
        receipts: Vec::new(),
        next_due_ms: None,
        next_state: state.clone(),
        retention_count: schedule.retention_count,
    }
}

fn first_event_at_or_after(
    schedule: &SnapshotSchedule,
    from_inclusive: u64,
) -> Result<Option<ScheduledEvent>, SnapshotScheduleError> {
    match schedule.cadence {
        SnapshotScheduleCadence::Interval { interval_ms } => {
            if interval_ms == 0 {
                return Err(SnapshotScheduleError::InvalidInterval);
            }
            let start = schedule.start_ms;
            if from_inclusive <= start {
                return Ok(Some(ScheduledEvent::Occurrence(start)));
            }
            let diff = from_inclusive - start;
            let steps = diff.div_ceil(interval_ms);
            let offset = steps
                .checked_mul(interval_ms)
                .ok_or(SnapshotScheduleError::TimestampOutOfRange)?;
            let due = start
                .checked_add(offset)
                .ok_or(SnapshotScheduleError::TimestampOutOfRange)?;
            Ok(Some(ScheduledEvent::Occurrence(due)))
        }
        SnapshotScheduleCadence::Daily { .. } | SnapshotScheduleCadence::Weekly { .. } => {
            let start_day = local_day_serial_at(&schedule.timezone, from_inclusive)?;
            for offset in 0..=MAX_SCHEDULE_LOOKBACK_DAYS {
                let day = start_day
                    .checked_add(offset)
                    .ok_or(SnapshotScheduleError::TimestampOutOfRange)?;
                if !cadence_matches_day(schedule, day) {
                    continue;
                }
                match resolve_schedule_day(schedule, day)? {
                    DayResolution::Occurrences(occurrences) => {
                        if let Some(due) =
                            occurrences.into_iter().find(|due| *due >= from_inclusive)
                        {
                            return Ok(Some(ScheduledEvent::Occurrence(due)));
                        }
                    }
                    DayResolution::Skipped {
                        local_wall_ms,
                        next_valid_utc_ms,
                    } => {
                        let anchor = next_valid_utc_ms
                            .map(i128::from)
                            .unwrap_or_else(|| i128::from(local_wall_ms));
                        if anchor >= i128::from(from_inclusive) {
                            return Ok(Some(ScheduledEvent::Skipped {
                                local_wall_ms,
                                next_valid_utc_ms,
                            }));
                        }
                    }
                }
            }
            Ok(None)
        }
    }
}

fn next_due_occurrence_at_or_after(
    schedule: &SnapshotSchedule,
    from_inclusive: u64,
) -> Result<Option<u64>, SnapshotScheduleError> {
    let mut cursor = from_inclusive;
    for _ in 0..MAX_SKIPPED_SCAN_STEPS {
        match first_event_at_or_after(schedule, cursor)? {
            Some(ScheduledEvent::Occurrence(due)) => return Ok(Some(due)),
            Some(ScheduledEvent::Skipped {
                local_wall_ms,
                next_valid_utc_ms,
            }) => {
                let anchor = next_valid_utc_ms
                    .unwrap_or_else(|| u64::try_from(local_wall_ms.max(0)).unwrap_or(0));
                let next = anchor.saturating_add(1);
                if next <= cursor {
                    return Ok(None);
                }
                cursor = next;
            }
            None => return Ok(None),
        }
    }
    Ok(None)
}

fn latest_occurrence_at_or_before(
    schedule: &SnapshotSchedule,
    now_ms: u64,
    min_ms: u64,
) -> Result<Option<u64>, SnapshotScheduleError> {
    match schedule.cadence {
        SnapshotScheduleCadence::Interval { interval_ms } => {
            if interval_ms == 0 {
                return Err(SnapshotScheduleError::InvalidInterval);
            }
            let start = schedule.start_ms;
            if now_ms < start {
                return Ok(None);
            }
            let steps = (now_ms - start) / interval_ms;
            let offset = steps
                .checked_mul(interval_ms)
                .ok_or(SnapshotScheduleError::TimestampOutOfRange)?;
            let due = start
                .checked_add(offset)
                .ok_or(SnapshotScheduleError::TimestampOutOfRange)?;
            Ok((due >= min_ms).then_some(due))
        }
        SnapshotScheduleCadence::Daily { .. } | SnapshotScheduleCadence::Weekly { .. } => {
            let now_day = local_day_serial_at(&schedule.timezone, now_ms)?;
            for offset in 0..=MAX_SCHEDULE_LOOKBACK_DAYS {
                let day = now_day
                    .checked_sub(offset)
                    .ok_or(SnapshotScheduleError::TimestampOutOfRange)?;
                if !cadence_matches_day(schedule, day) {
                    continue;
                }
                if let DayResolution::Occurrences(occurrences) =
                    resolve_schedule_day(schedule, day)?
                    && let Some(due) = occurrences
                        .into_iter()
                        .filter(|due| *due <= now_ms && *due >= min_ms)
                        .max()
                {
                    return Ok(Some(due));
                }
            }
            Ok(None)
        }
    }
}

fn cadence_matches_day(schedule: &SnapshotSchedule, day_serial: i64) -> bool {
    match schedule.cadence {
        SnapshotScheduleCadence::Interval { .. } => false,
        SnapshotScheduleCadence::Daily { .. } => true,
        SnapshotScheduleCadence::Weekly { weekday, .. } => {
            weekday_for_day_serial(day_serial) == weekday
        }
    }
}

fn local_time_parts(cadence: SnapshotScheduleCadence) -> Option<(u8, u8)> {
    match cadence {
        SnapshotScheduleCadence::Interval { .. } => None,
        SnapshotScheduleCadence::Daily {
            local_hour,
            local_minute,
        }
        | SnapshotScheduleCadence::Weekly {
            local_hour,
            local_minute,
            ..
        } => Some((local_hour, local_minute)),
    }
}

fn resolve_schedule_day(
    schedule: &SnapshotSchedule,
    day_serial: i64,
) -> Result<DayResolution, SnapshotScheduleError> {
    let Some((hour, minute)) = local_time_parts(schedule.cadence) else {
        return Ok(DayResolution::Occurrences(Vec::new()));
    };
    let local_wall_ms = local_wall_ms_for_day(day_serial, hour, minute)?;
    let resolution = schedule.timezone.resolve_local_wall_time(local_wall_ms);
    match resolution {
        LocalWallTimeResolution::Unique { utc_ms } => Ok(DayResolution::Occurrences(vec![utc_ms])),
        LocalWallTimeResolution::Skipped { next_valid_utc_ms } => {
            match schedule.skipped_local_time_policy {
                SkippedLocalTimePolicy::Skip => Ok(DayResolution::Skipped {
                    local_wall_ms,
                    next_valid_utc_ms,
                }),
                SkippedLocalTimePolicy::RunAtTransition => match next_valid_utc_ms {
                    Some(utc_ms) => Ok(DayResolution::Occurrences(vec![utc_ms])),
                    None => Ok(DayResolution::Skipped {
                        local_wall_ms,
                        next_valid_utc_ms: None,
                    }),
                },
            }
        }
        LocalWallTimeResolution::Ambiguous { occurrences_utc_ms } => {
            let mut occurrences_utc_ms = occurrences_utc_ms;
            occurrences_utc_ms.sort_unstable();
            occurrences_utc_ms.dedup();
            let selected = match schedule.repeated_local_time_policy {
                RepeatedLocalTimePolicy::RunOnceAtEarlierOccurrence => occurrences_utc_ms
                    .first()
                    .copied()
                    .into_iter()
                    .collect::<Vec<_>>(),
                RepeatedLocalTimePolicy::RunOnceAtLaterOccurrence => occurrences_utc_ms
                    .last()
                    .copied()
                    .into_iter()
                    .collect::<Vec<_>>(),
                RepeatedLocalTimePolicy::RunTwice => occurrences_utc_ms,
            };
            if selected.is_empty() {
                Ok(DayResolution::Skipped {
                    local_wall_ms,
                    next_valid_utc_ms: None,
                })
            } else {
                Ok(DayResolution::Occurrences(selected))
            }
        }
    }
}

/// Resolve one local civil date's scheduled occurrences under the schedule's
/// typed DST policies. Exposed for direct clock-free inspection of skipped or
/// duplicated local times.
pub fn resolve_schedule_local_date(
    schedule: &SnapshotSchedule,
    year: i32,
    month: u8,
    day: u8,
) -> Result<SnapshotScheduleLocalDayResolution, SnapshotScheduleError> {
    schedule.validate()?;
    let midnight = schedule_local_wall_ms(year, month, day, 0, 0)?;
    let day_serial = midnight.div_euclid(DAY_MS);
    match resolve_schedule_day(schedule, day_serial)? {
        DayResolution::Occurrences(utc_ms) => {
            Ok(SnapshotScheduleLocalDayResolution::Due { utc_ms })
        }
        DayResolution::Skipped {
            local_wall_ms,
            next_valid_utc_ms,
        } => Ok(SnapshotScheduleLocalDayResolution::Skipped {
            local_wall_ms,
            next_valid_utc_ms,
        }),
    }
}

/// Public typed view of one local scheduled date under DST policies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotScheduleLocalDayResolution {
    Due {
        utc_ms: Vec<u64>,
    },
    Skipped {
        local_wall_ms: i64,
        next_valid_utc_ms: Option<u64>,
    },
}

/// Bounded failure retry decision with capped exponential backoff.
pub fn plan_failure_retry(
    policy: &SnapshotRetryPolicy,
    failed_attempt: u8,
    failed_at_ms: u64,
    failure: SnapshotRunFailure,
) -> Result<SnapshotRetryDecision, SnapshotScheduleError> {
    policy.validate()?;
    if failed_attempt == 0 {
        return Err(SnapshotScheduleError::InvalidAttemptNumber {
            attempt: failed_attempt,
        });
    }
    if !failure.is_retryable() {
        return Ok(SnapshotRetryDecision::NoRetry {
            reason: SnapshotRetryStopReason::NonRetryableFailure,
        });
    }
    if failed_attempt >= policy.max_attempts {
        return Ok(SnapshotRetryDecision::NoRetry {
            reason: SnapshotRetryStopReason::AttemptsExhausted,
        });
    }
    let next_attempt = failed_attempt.saturating_add(1);
    let delay_ms = policy
        .backoff_delay_ms(failed_attempt)
        .unwrap_or(policy.max_backoff_ms);
    Ok(SnapshotRetryDecision::RetryScheduled {
        next_attempt,
        delay_ms,
        retry_at_ms: failed_at_ms.saturating_add(delay_ms),
    })
}

/// Mark a started receipt as successfully completed.
pub fn complete_snapshot_run_success(
    receipt: &mut SnapshotRunReceipt,
) -> Result<(), SnapshotScheduleError> {
    if !matches!(receipt.outcome, SnapshotRunOutcome::Started) {
        return Err(SnapshotScheduleError::ReceiptNotStarted);
    }
    receipt.outcome = SnapshotRunOutcome::Succeeded;
    Ok(())
}

/// Mark a started receipt as failed and attach the bounded retry decision.
pub fn complete_snapshot_run_failure(
    schedule: &SnapshotSchedule,
    receipt: &mut SnapshotRunReceipt,
    failed_attempt: u8,
    failed_at_ms: u64,
    failure: SnapshotRunFailure,
) -> Result<SnapshotRetryDecision, SnapshotScheduleError> {
    schedule.validate()?;
    if !matches!(receipt.outcome, SnapshotRunOutcome::Started) {
        return Err(SnapshotScheduleError::ReceiptNotStarted);
    }
    let retry = plan_failure_retry(
        &schedule.retry_policy,
        failed_attempt,
        failed_at_ms,
        failure,
    )?;
    receipt.outcome = SnapshotRunOutcome::Failed { failure, retry };
    Ok(retry)
}
