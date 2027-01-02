//! Behavior tests for scheduled snapshots and reports (OPS-0902).

use super::*;
use crate::core::FailureKind;
use crate::core::diagnostic_workbench::REDACTION_MANIFEST_SCHEMA;
use crate::core::snapshot_diff::{SNAPSHOT_DIFF_SCHEMA_ID, SNAPSHOT_DIFF_SCHEMA_VERSION};
use crate::core::trace_export::{TRACE_EXPORT_SCHEMA_ID, TRACE_EXPORT_SCHEMA_VERSION};

fn utc(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> u64 {
    let ms = schedule_local_wall_ms(year, month, day, hour, minute).expect("valid civil time");
    u64::try_from(ms).expect("post-epoch fixture")
}

fn fixed_tz(offset_minutes: i16) -> SnapshotScheduleTimezone {
    SnapshotScheduleTimezone::fixed(offset_minutes).expect("valid offset")
}

fn interval_schedule(id: &str, start_ms: u64, interval_ms: u64) -> SnapshotSchedule {
    let mut schedule = SnapshotSchedule::new(
        id,
        SnapshotReportReference::snapshot_diff(),
        SnapshotScheduleCadence::Interval { interval_ms },
        fixed_tz(0),
        start_ms,
        7,
    );
    schedule.enabled = true;
    schedule
}

fn daily_schedule(
    id: &str,
    timezone: SnapshotScheduleTimezone,
    hour: u8,
    minute: u8,
    start_ms: u64,
) -> SnapshotSchedule {
    let mut schedule = SnapshotSchedule::new(
        id,
        SnapshotReportReference::chrome_trace(),
        SnapshotScheduleCadence::Daily {
            local_hour: hour,
            local_minute: minute,
        },
        timezone,
        start_ms,
        4,
    );
    schedule.enabled = true;
    schedule
}

fn spring_timezone() -> SnapshotScheduleTimezone {
    SnapshotScheduleTimezone {
        base_offset_minutes: -300,
        transitions: vec![ScheduleTimezoneTransition {
            at_utc_ms: utc(2026, 3, 8, 7, 0),
            offset_before_minutes: -300,
            offset_after_minutes: -240,
        }],
    }
}

fn fall_timezone() -> SnapshotScheduleTimezone {
    SnapshotScheduleTimezone {
        base_offset_minutes: -240,
        transitions: vec![ScheduleTimezoneTransition {
            at_utc_ms: utc(2026, 11, 1, 6, 0),
            offset_before_minutes: -240,
            offset_after_minutes: -300,
        }],
    }
}

#[test]
fn report_references_bind_existing_diagnostic_schemas() {
    let diff = SnapshotReportReference::snapshot_diff();
    assert_eq!(diff.kind, SnapshotReportKind::SnapshotDiff);
    assert_eq!(diff.schema_id, SNAPSHOT_DIFF_SCHEMA_ID);
    assert_eq!(diff.schema_version, SNAPSHOT_DIFF_SCHEMA_VERSION);
    assert_eq!(diff.redaction.schema_id, REDACTION_MANIFEST_SCHEMA.id);
    assert_eq!(
        diff.redaction.schema_version,
        REDACTION_MANIFEST_SCHEMA.version
    );
    assert_eq!(
        SnapshotReportKind::SnapshotDiff.diagnostic_task_id(),
        "DIAG-0801"
    );
    diff.validate().expect("valid diff reference");

    let trace = SnapshotReportReference::chrome_trace();
    assert_eq!(trace.schema_id, TRACE_EXPORT_SCHEMA_ID);
    assert_eq!(trace.schema_version, TRACE_EXPORT_SCHEMA_VERSION);
    assert_eq!(
        SnapshotReportKind::ChromeTrace.diagnostic_task_id(),
        "DIAG-0802"
    );
    trace.validate().expect("valid trace reference");

    let manifest = SnapshotReportReference::redaction_manifest();
    assert_eq!(manifest.schema_id, REDACTION_MANIFEST_SCHEMA.id);
    assert_eq!(manifest.schema_version, REDACTION_MANIFEST_SCHEMA.version);
    assert_eq!(
        SnapshotReportKind::RedactionManifest.diagnostic_task_id(),
        "DIAG-0809"
    );
    manifest.validate().expect("valid manifest reference");

    let mut wrong_schema = diff.clone();
    wrong_schema.schema_id = "taskforest.invented.v1".into();
    assert_eq!(
        wrong_schema.validate(),
        Err(SnapshotScheduleError::InvalidReportSchema {
            kind: SnapshotReportKind::SnapshotDiff,
            expected_id: SNAPSHOT_DIFF_SCHEMA_ID.into(),
            actual_id: "taskforest.invented.v1".into(),
        })
    );
    let mut wrong_version = diff.clone();
    wrong_version.schema_version = 99;
    assert_eq!(
        wrong_version.validate(),
        Err(SnapshotScheduleError::InvalidReportVersion {
            kind: SnapshotReportKind::SnapshotDiff,
            expected_version: SNAPSHOT_DIFF_SCHEMA_VERSION,
            actual_version: 99,
        })
    );
    let mut wrong_redaction = diff;
    wrong_redaction.redaction.schema_id = "other.redaction".into();
    assert_eq!(
        wrong_redaction.validate(),
        Err(SnapshotScheduleError::InvalidRedactionSchema {
            expected_id: REDACTION_MANIFEST_SCHEMA.id.into(),
            actual_id: "other.redaction".into(),
        })
    );
    for reference in [
        SnapshotReportReference::snapshot_diff(),
        SnapshotReportReference::chrome_trace(),
        SnapshotReportReference::redaction_manifest(),
    ] {
        let json = serde_json::to_string(&reference).expect("serialize report");
        assert_eq!(
            serde_json::from_str::<SnapshotReportReference>(&json).expect("report"),
            reference
        );
    }
}

#[test]
fn disabled_by_default_never_schedules() {
    let schedule = SnapshotSchedule::new(
        "default-off",
        SnapshotReportReference::snapshot_diff(),
        SnapshotScheduleCadence::Interval { interval_ms: 1_000 },
        fixed_tz(0),
        1_000,
        3,
    );
    assert!(!schedule.enabled);
    schedule.validate().expect("valid disabled schedule");
    let state = SnapshotScheduleState::default();
    let plan = plan_due_runs(&schedule, &state, 1_000_000).expect("plan");
    assert!(plan.receipts.is_empty());
    assert_eq!(plan.next_due_ms, None);
    assert_eq!(plan.next_state, state);
    assert_eq!(plan.retention_count, 3);

    let mut value = serde_json::to_value(&schedule).expect("schedule json");
    if let Some(object) = value.as_object_mut() {
        object.remove("enabled");
    }
    let reloaded: SnapshotSchedule = serde_json::from_value(value).expect("reload schedule");
    assert!(!reloaded.enabled);
    assert_eq!(reloaded, schedule);
}

#[test]
fn fixed_cadence_due_and_missed_window_policies() {
    let mut schedule = interval_schedule("fixed", 1_000, 1_000);
    let state = SnapshotScheduleState::default();
    let first = plan_due_runs(&schedule, &state, 1_500).expect("first plan");
    assert_eq!(first.receipts.len(), 1);
    let receipt = &first.receipts[0];
    assert_eq!(receipt.due_ms, Some(1_000));
    assert_eq!(receipt.started_at_ms, 1_500);
    assert_eq!(receipt.trigger, SnapshotRunTrigger::Scheduled);
    assert_eq!(receipt.outcome, SnapshotRunOutcome::Started);
    assert_eq!(receipt.schedule_id, "fixed");
    assert_eq!(receipt.report, schedule.report);
    assert_eq!(receipt.retention_count, 7);
    assert_eq!(first.next_due_ms, Some(2_000));
    assert_eq!(
        first.next_state,
        SnapshotScheduleState {
            cursor_ms: Some(1_000)
        }
    );

    let second = plan_due_runs(&schedule, &first.next_state, 2_000).expect("second plan");
    assert_eq!(second.receipts[0].due_ms, Some(2_000));
    assert_eq!(second.next_due_ms, Some(3_000));

    schedule.missed_window_policy = MissedWindowPolicy::CatchUpOnce;
    let state = SnapshotScheduleState {
        cursor_ms: Some(1_000),
    };
    let catch_up = plan_due_runs(&schedule, &state, 4_500).expect("catch-up");
    assert_eq!(catch_up.receipts.len(), 1);
    assert_eq!(catch_up.receipts[0].due_ms, Some(4_000));
    assert_eq!(
        catch_up.receipts[0].trigger,
        SnapshotRunTrigger::CatchUpOnce {
            first_missed_due_ms: 2_000,
            latest_missed_due_ms: 4_000,
        }
    );
    assert_eq!(catch_up.receipts[0].outcome, SnapshotRunOutcome::Started);
    assert_eq!(catch_up.next_due_ms, Some(5_000));
    assert_eq!(catch_up.next_state.cursor_ms, Some(4_000));

    schedule.missed_window_policy = MissedWindowPolicy::Skip;
    let skipped = plan_due_runs(&schedule, &state, 4_500).expect("skip");
    assert_eq!(skipped.receipts.len(), 1);
    assert_eq!(skipped.receipts[0].due_ms, Some(4_000));
    assert_eq!(
        skipped.receipts[0].outcome,
        SnapshotRunOutcome::Skipped {
            reason: SnapshotRunSkipReason::MissedWindowsSkipped {
                first_missed_due_ms: 2_000,
                latest_missed_due_ms: 4_000,
            },
        }
    );
    assert_eq!(skipped.receipts[0].trigger, SnapshotRunTrigger::Scheduled);
    assert_eq!(skipped.next_due_ms, Some(5_000));
    assert_eq!(skipped.next_state.cursor_ms, Some(4_000));

    let future = plan_due_runs(&schedule, &state, 1_500).expect("future");
    assert!(future.receipts.is_empty());
    assert_eq!(future.next_due_ms, Some(2_000));
    assert_eq!(future.next_state, state);
}

#[test]
fn weekly_and_daily_local_time_with_timezone_offset() {
    let mut weekly = SnapshotSchedule::new(
        "weekly",
        SnapshotReportReference::snapshot_diff(),
        SnapshotScheduleCadence::Weekly {
            weekday: ScheduleWeekday::Monday,
            local_hour: 8,
            local_minute: 0,
        },
        fixed_tz(0),
        utc(2026, 1, 1, 0, 0),
        2,
    );
    weekly.enabled = true;
    weekly.validate().expect("valid weekly");
    let plan = plan_due_runs(
        &weekly,
        &SnapshotScheduleState::default(),
        utc(2026, 1, 7, 0, 0),
    )
    .expect("weekly plan");
    assert_eq!(plan.receipts.len(), 1);
    assert_eq!(plan.receipts[0].due_ms, Some(utc(2026, 1, 5, 8, 0)));
    assert_eq!(plan.next_due_ms, Some(utc(2026, 1, 12, 8, 0)));

    let timezone = fixed_tz(8 * 60);
    let local_nine = schedule_local_wall_ms(2026, 1, 1, 9, 0).expect("local wall");
    assert_eq!(
        timezone.resolve_local_wall_time(local_nine),
        LocalWallTimeResolution::Unique {
            utc_ms: utc(2026, 1, 1, 1, 0)
        }
    );
    let mut daily = daily_schedule("asia-daily", timezone, 9, 0, utc(2026, 1, 1, 0, 0));
    daily.report = SnapshotReportReference::snapshot_diff();
    let plan = plan_due_runs(
        &daily,
        &SnapshotScheduleState::default(),
        utc(2026, 1, 1, 2, 0),
    )
    .expect("offset plan");
    assert_eq!(plan.receipts[0].due_ms, Some(utc(2026, 1, 1, 1, 0)));
    assert_eq!(plan.next_due_ms, Some(utc(2026, 1, 2, 1, 0)));
}

#[test]
fn dst_spring_forward_skipped_local_time_is_typed() {
    let timezone = spring_timezone();
    timezone.validate().expect("valid spring timezone");
    let local_wall = schedule_local_wall_ms(2026, 3, 8, 2, 30).expect("local wall");
    assert_eq!(
        timezone.resolve_local_wall_time(local_wall),
        LocalWallTimeResolution::Skipped {
            next_valid_utc_ms: Some(utc(2026, 3, 8, 7, 0))
        }
    );

    let mut skip_schedule = daily_schedule(
        "spring-skip",
        timezone.clone(),
        2,
        30,
        utc(2026, 3, 8, 0, 0),
    );
    skip_schedule.skipped_local_time_policy = SkippedLocalTimePolicy::Skip;
    let plan = plan_due_runs(
        &skip_schedule,
        &SnapshotScheduleState::default(),
        utc(2026, 3, 8, 8, 0),
    )
    .expect("spring skip plan");
    assert_eq!(plan.receipts.len(), 1);
    assert_eq!(plan.receipts[0].due_ms, None);
    assert_eq!(plan.receipts[0].started_at_ms, utc(2026, 3, 8, 8, 0));
    assert_eq!(
        plan.receipts[0].outcome,
        SnapshotRunOutcome::Skipped {
            reason: SnapshotRunSkipReason::DstSkippedLocalTime {
                local_wall_ms: local_wall,
                next_valid_utc_ms: Some(utc(2026, 3, 8, 7, 0)),
                policy: SkippedLocalTimePolicy::Skip,
            },
        }
    );
    assert_eq!(plan.next_state.cursor_ms, Some(utc(2026, 3, 8, 7, 0)));
    assert_eq!(plan.next_due_ms, Some(utc(2026, 3, 9, 6, 30)));
    assert_eq!(
        resolve_schedule_local_date(&skip_schedule, 2026, 3, 8).expect("day resolution"),
        SnapshotScheduleLocalDayResolution::Skipped {
            local_wall_ms: local_wall,
            next_valid_utc_ms: Some(utc(2026, 3, 8, 7, 0)),
        }
    );

    let mut transition_schedule = skip_schedule.clone();
    transition_schedule.skipped_local_time_policy = SkippedLocalTimePolicy::RunAtTransition;
    assert_eq!(
        resolve_schedule_local_date(&transition_schedule, 2026, 3, 8).expect("transition day"),
        SnapshotScheduleLocalDayResolution::Due {
            utc_ms: vec![utc(2026, 3, 8, 7, 0)]
        }
    );
    let plan = plan_due_runs(
        &transition_schedule,
        &SnapshotScheduleState::default(),
        utc(2026, 3, 8, 8, 0),
    )
    .expect("transition plan");
    assert_eq!(plan.receipts.len(), 1);
    assert_eq!(plan.receipts[0].due_ms, Some(utc(2026, 3, 8, 7, 0)));
    assert_eq!(plan.receipts[0].outcome, SnapshotRunOutcome::Started);
    assert_eq!(plan.next_due_ms, Some(utc(2026, 3, 9, 6, 30)));
}

#[test]
fn dst_fall_back_duplicate_local_time_policies_are_typed() {
    let timezone = fall_timezone();
    timezone.validate().expect("valid fall timezone");
    let local_wall = schedule_local_wall_ms(2026, 11, 1, 1, 30).expect("local wall");
    assert_eq!(
        timezone.resolve_local_wall_time(local_wall),
        LocalWallTimeResolution::Ambiguous {
            occurrences_utc_ms: vec![utc(2026, 11, 1, 5, 30), utc(2026, 11, 1, 6, 30),],
        }
    );

    let mut earlier = daily_schedule(
        "fall-earlier",
        timezone.clone(),
        1,
        30,
        utc(2026, 11, 1, 0, 0),
    );
    earlier.repeated_local_time_policy = RepeatedLocalTimePolicy::RunOnceAtEarlierOccurrence;
    assert_eq!(
        resolve_schedule_local_date(&earlier, 2026, 11, 1).expect("earlier day"),
        SnapshotScheduleLocalDayResolution::Due {
            utc_ms: vec![utc(2026, 11, 1, 5, 30)]
        }
    );
    let plan = plan_due_runs(
        &earlier,
        &SnapshotScheduleState::default(),
        utc(2026, 11, 1, 8, 0),
    )
    .expect("earlier plan");
    assert_eq!(plan.receipts.len(), 1);
    assert_eq!(plan.receipts[0].due_ms, Some(utc(2026, 11, 1, 5, 30)));
    assert_eq!(plan.next_due_ms, Some(utc(2026, 11, 2, 6, 30)));

    let mut later = earlier.clone();
    later.id = "fall-later".into();
    later.repeated_local_time_policy = RepeatedLocalTimePolicy::RunOnceAtLaterOccurrence;
    assert_eq!(
        resolve_schedule_local_date(&later, 2026, 11, 1).expect("later day"),
        SnapshotScheduleLocalDayResolution::Due {
            utc_ms: vec![utc(2026, 11, 1, 6, 30)]
        }
    );
    let plan = plan_due_runs(
        &later,
        &SnapshotScheduleState::default(),
        utc(2026, 11, 1, 8, 0),
    )
    .expect("later plan");
    assert_eq!(plan.receipts.len(), 1);
    assert_eq!(plan.receipts[0].due_ms, Some(utc(2026, 11, 1, 6, 30)));

    let mut twice = earlier;
    twice.id = "fall-twice".into();
    twice.repeated_local_time_policy = RepeatedLocalTimePolicy::RunTwice;
    assert_eq!(
        resolve_schedule_local_date(&twice, 2026, 11, 1).expect("twice day"),
        SnapshotScheduleLocalDayResolution::Due {
            utc_ms: vec![utc(2026, 11, 1, 5, 30), utc(2026, 11, 1, 6, 30),],
        }
    );
    let first = plan_due_runs(
        &twice,
        &SnapshotScheduleState::default(),
        utc(2026, 11, 1, 6, 0),
    )
    .expect("first occurrence");
    assert_eq!(first.receipts.len(), 1);
    assert_eq!(first.receipts[0].due_ms, Some(utc(2026, 11, 1, 5, 30)));
    assert_eq!(first.next_due_ms, Some(utc(2026, 11, 1, 6, 30)));
    let second = plan_due_runs(&twice, &first.next_state, utc(2026, 11, 1, 7, 0))
        .expect("second occurrence");
    assert_eq!(second.receipts.len(), 1);
    assert_eq!(second.receipts[0].due_ms, Some(utc(2026, 11, 1, 6, 30)));
    assert_eq!(second.next_due_ms, Some(utc(2026, 11, 2, 6, 30)));
}

#[test]
fn retry_is_bounded_with_capped_backoff_and_typed_failure_outcomes() {
    let policy = SnapshotRetryPolicy {
        max_attempts: 3,
        initial_backoff_ms: 1_000,
        max_backoff_ms: 3_000,
    };
    policy.validate().expect("valid retry policy");
    assert_eq!(policy.backoff_delay_ms(0), None);
    assert_eq!(policy.backoff_delay_ms(1), Some(1_000));
    assert_eq!(policy.backoff_delay_ms(2), Some(2_000));
    assert_eq!(policy.backoff_delay_ms(3), Some(3_000));
    assert_eq!(
        plan_failure_retry(&policy, 1, 10_000, SnapshotRunFailure::TimedOut).expect("retry 1"),
        SnapshotRetryDecision::RetryScheduled {
            next_attempt: 2,
            delay_ms: 1_000,
            retry_at_ms: 11_000,
        }
    );
    assert_eq!(
        plan_failure_retry(&policy, 2, 10_000, SnapshotRunFailure::ProviderFault).expect("retry 2"),
        SnapshotRetryDecision::RetryScheduled {
            next_attempt: 3,
            delay_ms: 2_000,
            retry_at_ms: 12_000,
        }
    );
    assert_eq!(
        plan_failure_retry(&policy, 3, 10_000, SnapshotRunFailure::TimedOut).expect("exhausted"),
        SnapshotRetryDecision::NoRetry {
            reason: SnapshotRetryStopReason::AttemptsExhausted,
        }
    );
    for non_retryable in [
        SnapshotRunFailure::PermissionDenied,
        SnapshotRunFailure::DiskFull,
        SnapshotRunFailure::Other(FailureKind::PermissionDenied),
    ] {
        assert_eq!(
            plan_failure_retry(&policy, 1, 10_000, non_retryable).expect("non-retryable"),
            SnapshotRetryDecision::NoRetry {
                reason: SnapshotRetryStopReason::NonRetryableFailure,
            }
        );
    }
    assert!(matches!(
        plan_failure_retry(
            &policy,
            1,
            10_000,
            SnapshotRunFailure::Other(FailureKind::TemporarilyUnavailable)
        ),
        Ok(SnapshotRetryDecision::RetryScheduled {
            next_attempt: 2,
            ..
        })
    ));
    assert_eq!(
        plan_failure_retry(&policy, 0, 10_000, SnapshotRunFailure::TimedOut),
        Err(SnapshotScheduleError::InvalidAttemptNumber { attempt: 0 })
    );

    let mut schedule = interval_schedule("receipts", 1_000, 1_000);
    let planned =
        plan_due_runs(&schedule, &SnapshotScheduleState::default(), 1_000).expect("planned");
    let mut success = planned.receipts[0].clone();
    complete_snapshot_run_success(&mut success).expect("complete success");
    assert_eq!(success.outcome, SnapshotRunOutcome::Succeeded);
    assert_eq!(
        complete_snapshot_run_success(&mut success),
        Err(SnapshotScheduleError::ReceiptNotStarted)
    );

    let mut denied = planned.receipts[0].clone();
    assert_eq!(
        complete_snapshot_run_failure(
            &schedule,
            &mut denied,
            1,
            1_000,
            SnapshotRunFailure::PermissionDenied
        )
        .expect("denied failure"),
        SnapshotRetryDecision::NoRetry {
            reason: SnapshotRetryStopReason::NonRetryableFailure,
        }
    );
    assert_eq!(
        denied.outcome,
        SnapshotRunOutcome::Failed {
            failure: SnapshotRunFailure::PermissionDenied,
            retry: SnapshotRetryDecision::NoRetry {
                reason: SnapshotRetryStopReason::NonRetryableFailure,
            },
        }
    );

    let mut disk_full = planned.receipts[0].clone();
    assert_eq!(
        complete_snapshot_run_failure(
            &schedule,
            &mut disk_full,
            1,
            1_000,
            SnapshotRunFailure::DiskFull
        )
        .expect("disk full"),
        SnapshotRetryDecision::NoRetry {
            reason: SnapshotRetryStopReason::NonRetryableFailure,
        }
    );
    assert_eq!(
        disk_full.outcome,
        SnapshotRunOutcome::Failed {
            failure: SnapshotRunFailure::DiskFull,
            retry: SnapshotRetryDecision::NoRetry {
                reason: SnapshotRetryStopReason::NonRetryableFailure,
            },
        }
    );

    let mut retryable = planned.receipts[0].clone();
    schedule.retry_policy = policy;
    let decision = complete_snapshot_run_failure(
        &schedule,
        &mut retryable,
        1,
        1_000,
        SnapshotRunFailure::TimedOut,
    )
    .expect("retryable");
    assert_eq!(
        decision,
        SnapshotRetryDecision::RetryScheduled {
            next_attempt: 2,
            delay_ms: 1_000,
            retry_at_ms: 2_000,
        }
    );
    assert!(matches!(
        retryable.outcome,
        SnapshotRunOutcome::Failed {
            failure: SnapshotRunFailure::TimedOut,
            ..
        }
    ));
    let json = serde_json::to_string(&retryable).expect("serialize failed receipt");
    assert_eq!(
        serde_json::from_str::<SnapshotRunReceipt>(&json).expect("receipt"),
        retryable
    );
    assert_eq!(
        complete_snapshot_run_failure(
            &schedule,
            &mut success,
            1,
            1_000,
            SnapshotRunFailure::TimedOut
        ),
        Err(SnapshotScheduleError::ReceiptNotStarted)
    );
}

#[test]
fn retention_count_is_explicit_and_never_cleaned_up_hiddenly() {
    let mut schedule = interval_schedule("keep", 1_000, 1_000);
    schedule.retention_count = 5;
    schedule.validate().expect("valid retention");
    let mut state = SnapshotScheduleState::default();
    let mut now = 1_000;
    for _ in 0..10 {
        let plan = plan_due_runs(&schedule, &state, now).expect("plan");
        assert_eq!(plan.retention_count, 5);
        assert_eq!(plan.receipts.len(), 1);
        for receipt in &plan.receipts {
            assert_eq!(receipt.retention_count, 5);
        }
        state = plan.next_state;
        now += 1_000;
    }
    assert_eq!(schedule.retention_count, 5);

    schedule.retention_count = 0;
    assert_eq!(
        schedule.validate(),
        Err(SnapshotScheduleError::ZeroRetentionCount)
    );
    schedule.retention_count = MAX_SCHEDULE_RETENTION_COUNT + 1;
    assert_eq!(
        schedule.validate(),
        Err(SnapshotScheduleError::RetentionCountTooLarge {
            count: MAX_SCHEDULE_RETENTION_COUNT + 1,
            max: MAX_SCHEDULE_RETENTION_COUNT,
        })
    );
    schedule.retention_count = 5;
    let mut value = serde_json::to_value(&schedule).expect("schedule json");
    if let Some(object) = value.as_object_mut() {
        object.remove("retention_count");
    }
    assert!(serde_json::from_value::<SnapshotSchedule>(value).is_err());
}

#[test]
fn deterministic_planning_and_serde_round_trip() {
    let mut schedule = SnapshotSchedule::new(
        "complex",
        SnapshotReportReference::chrome_trace(),
        SnapshotScheduleCadence::Weekly {
            weekday: ScheduleWeekday::Sunday,
            local_hour: 1,
            local_minute: 30,
        },
        fall_timezone(),
        utc(2026, 10, 1, 0, 0),
        12,
    );
    schedule.enabled = true;
    schedule.missed_window_policy = MissedWindowPolicy::CatchUpOnce;
    schedule.repeated_local_time_policy = RepeatedLocalTimePolicy::RunTwice;
    schedule.retry_policy = SnapshotRetryPolicy {
        max_attempts: 4,
        initial_backoff_ms: 200,
        max_backoff_ms: 1_000,
    };
    schedule.validate().expect("valid complex schedule");
    let state = SnapshotScheduleState { cursor_ms: None };
    let first = plan_due_runs(&schedule, &state, utc(2026, 11, 1, 8, 0)).expect("plan");
    let second = plan_due_runs(&schedule, &state, utc(2026, 11, 1, 8, 0)).expect("repeat");
    assert_eq!(first, second);
    assert_eq!(state, SnapshotScheduleState { cursor_ms: None });

    let schedule_json = serde_json::to_string(&schedule).expect("serialize schedule");
    assert_eq!(
        serde_json::from_str::<SnapshotSchedule>(&schedule_json).expect("schedule"),
        schedule
    );
    let plan_json = serde_json::to_string(&first).expect("serialize plan");
    assert_eq!(
        serde_json::from_str::<SnapshotSchedulePlan>(&plan_json).expect("plan"),
        first
    );
    let state_json = serde_json::to_string(&first.next_state).expect("serialize state");
    assert_eq!(
        serde_json::from_str::<SnapshotScheduleState>(&state_json).expect("state"),
        first.next_state
    );
    let timezone_json = serde_json::to_string(&schedule.timezone).expect("serialize timezone");
    assert_eq!(
        serde_json::from_str::<SnapshotScheduleTimezone>(&timezone_json).expect("timezone"),
        schedule.timezone
    );
}

#[test]
fn invalid_schedules_and_timezones_are_rejected_typed() {
    let mut valid = daily_schedule("valid", fixed_tz(0), 9, 0, utc(2026, 1, 1, 0, 0));
    valid.report = SnapshotReportReference::snapshot_diff();
    valid.validate().expect("baseline valid");

    let mut empty = valid.clone();
    empty.id = "   ".into();
    assert_eq!(
        empty.validate(),
        Err(SnapshotScheduleError::EmptyScheduleId)
    );
    let mut untrimmed = valid.clone();
    untrimmed.id = " padded ".into();
    assert_eq!(
        untrimmed.validate(),
        Err(SnapshotScheduleError::ScheduleIdNotTrimmed)
    );
    let mut long = valid.clone();
    long.id = "x".repeat(MAX_SCHEDULE_ID_CHARS + 1);
    assert_eq!(
        long.validate(),
        Err(SnapshotScheduleError::ScheduleIdTooLong {
            max_chars: MAX_SCHEDULE_ID_CHARS
        })
    );
    let mut zero_interval = valid.clone();
    zero_interval.cadence = SnapshotScheduleCadence::Interval { interval_ms: 0 };
    assert_eq!(
        zero_interval.validate(),
        Err(SnapshotScheduleError::InvalidInterval)
    );
    for cadence in [
        SnapshotScheduleCadence::Daily {
            local_hour: 24,
            local_minute: 0,
        },
        SnapshotScheduleCadence::Weekly {
            weekday: ScheduleWeekday::Monday,
            local_hour: 8,
            local_minute: 60,
        },
    ] {
        let mut invalid = valid.clone();
        invalid.cadence = cadence;
        assert!(matches!(
            invalid.validate(),
            Err(SnapshotScheduleError::InvalidLocalTimeComponents { .. })
        ));
    }
    let mut bad_schema = valid.clone();
    bad_schema.report.schema_id = "wrong".into();
    assert!(matches!(
        bad_schema.validate(),
        Err(SnapshotScheduleError::InvalidReportSchema { .. })
    ));
    let mut bad_version = valid.clone();
    bad_version.report.schema_version = 2;
    assert!(matches!(
        bad_version.validate(),
        Err(SnapshotScheduleError::InvalidReportVersion { .. })
    ));
    let mut bad_redaction_version = valid.clone();
    bad_redaction_version.report.redaction.schema_version = 9;
    assert!(matches!(
        bad_redaction_version.validate(),
        Err(SnapshotScheduleError::InvalidRedactionVersion { .. })
    ));

    for retry_policy in [
        SnapshotRetryPolicy {
            max_attempts: 0,
            initial_backoff_ms: 1,
            max_backoff_ms: 1,
        },
        SnapshotRetryPolicy {
            max_attempts: MAX_SCHEDULE_RETRY_ATTEMPTS + 1,
            initial_backoff_ms: 1,
            max_backoff_ms: 1,
        },
    ] {
        let mut invalid = valid.clone();
        invalid.retry_policy = retry_policy;
        assert!(matches!(
            invalid.validate(),
            Err(SnapshotScheduleError::InvalidRetryAttempts { .. })
        ));
    }
    let mut zero_backoff = valid.clone();
    zero_backoff.retry_policy.initial_backoff_ms = 0;
    assert_eq!(
        zero_backoff.validate(),
        Err(SnapshotScheduleError::ZeroRetryBackoff)
    );
    let mut inverted_backoff = valid.clone();
    inverted_backoff.retry_policy = SnapshotRetryPolicy {
        max_attempts: 2,
        initial_backoff_ms: 1_000,
        max_backoff_ms: 500,
    };
    assert_eq!(
        inverted_backoff.validate(),
        Err(SnapshotScheduleError::InvalidRetryBackoff {
            initial_backoff_ms: 1_000,
            max_backoff_ms: 500,
        })
    );
    let mut huge_backoff = valid.clone();
    huge_backoff.retry_policy = SnapshotRetryPolicy {
        max_attempts: 2,
        initial_backoff_ms: 1_000,
        max_backoff_ms: MAX_SCHEDULE_RETRY_BACKOFF_MS + 1,
    };
    assert_eq!(
        huge_backoff.validate(),
        Err(SnapshotScheduleError::RetryBackoffTooLarge {
            max_backoff_ms: MAX_SCHEDULE_RETRY_BACKOFF_MS + 1,
            limit_ms: MAX_SCHEDULE_RETRY_BACKOFF_MS,
        })
    );

    assert_eq!(
        SnapshotScheduleTimezone::fixed(MAX_SCHEDULE_TIMEZONE_OFFSET_MINUTES + 1),
        Err(SnapshotScheduleError::InvalidTimezoneOffset {
            offset_minutes: MAX_SCHEDULE_TIMEZONE_OFFSET_MINUTES + 1
        })
    );
    let mut ordered = spring_timezone();
    ordered.transitions.insert(
        0,
        ScheduleTimezoneTransition {
            at_utc_ms: utc(2026, 4, 1, 0, 0),
            offset_before_minutes: -300,
            offset_after_minutes: -240,
        },
    );
    assert!(matches!(
        ordered.validate(),
        Err(SnapshotScheduleError::TimezoneTransitionOrder { .. })
    ));
    let mut discontinuous = spring_timezone();
    discontinuous.transitions[0].offset_before_minutes = -240;
    assert!(matches!(
        discontinuous.validate(),
        Err(SnapshotScheduleError::TimezoneTransitionDiscontinuity { index: 0 })
    ));
    let mut unchanged = spring_timezone();
    unchanged.transitions[0].offset_after_minutes = -300;
    assert!(matches!(
        unchanged.validate(),
        Err(SnapshotScheduleError::TimezoneTransitionNoChange { index: 0 })
    ));
    let mut too_many = SnapshotScheduleTimezone {
        base_offset_minutes: -300,
        transitions: Vec::new(),
    };
    for index in 0..(MAX_SCHEDULE_TIMEZONE_TRANSITIONS + 1) {
        let before = if index % 2 == 0 { -300 } else { -240 };
        let after = if index % 2 == 0 { -240 } else { -300 };
        too_many.transitions.push(ScheduleTimezoneTransition {
            at_utc_ms: utc(2026, 1, 1, 0, 0) + index as u64 * 1_000,
            offset_before_minutes: before,
            offset_after_minutes: after,
        });
    }
    assert!(matches!(
        too_many.validate(),
        Err(SnapshotScheduleError::TooManyTimezoneTransitions { .. })
    ));

    assert_eq!(
        schedule_local_wall_ms(2026, 2, 29, 0, 0),
        Err(SnapshotScheduleError::InvalidLocalDate {
            year: 2026,
            month: 2,
            day: 29
        })
    );
    assert_eq!(
        schedule_local_wall_ms(2026, 1, 1, 24, 0),
        Err(SnapshotScheduleError::InvalidLocalTimeComponents {
            hour: 24,
            minute: 0
        })
    );
    assert_eq!(
        resolve_schedule_local_date(&valid, 2026, 2, 29),
        Err(SnapshotScheduleError::InvalidLocalDate {
            year: 2026,
            month: 2,
            day: 29
        })
    );
}
