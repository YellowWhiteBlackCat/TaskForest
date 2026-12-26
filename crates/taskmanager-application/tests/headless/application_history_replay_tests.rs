use std::sync::Arc;

use taskforest_core::core::history::{HistoryMetric, HistorySeriesKey, HistoryWindow};
use taskmanager_application::HistoryReplayTransitionError;
use taskmanager_application::MAX_HISTORY_REPLAY_ERROR_CHARS;
use taskmanager_application::{
    HistoryReplayCompletion, HistoryReplayCompletionDisposition, HistoryReplayCompletionOutcome,
    HistoryReplayController, HistoryReplayError, HistoryReplayErrorKind, HistoryReplayRow,
    HistoryReplayState,
};

fn rows(value: f32) -> Arc<[HistoryReplayRow]> {
    Arc::from([HistoryReplayRow {
        key: HistorySeriesKey::system(HistoryMetric::CpuUsagePct),
        samples: Arc::from([value]),
        sample_times_ms: Arc::from([1_000]),
        peak_value: Some(f64::from(value)),
        peak_measured_at_ms: Some(1_000),
        observed: 1,
        gaps: 0,
        clock_jumps: 0,
    }])
}

#[test]
fn late_completion_cannot_replace_the_current_request() {
    let mut replay = HistoryReplayController::default();
    let first = replay.open().expect("open replay");
    let current = replay
        .select_window(HistoryWindow::SevenDays)
        .expect("change an open replay window");

    assert_eq!(
        replay.complete(HistoryReplayCompletion {
            request: first,
            loaded_at_ms: 1_000,
            outcome: HistoryReplayCompletionOutcome::Loaded(rows(12.0)),
        }),
        HistoryReplayCompletionDisposition::StaleIgnored
    );
    assert!(matches!(
        replay.state(),
        HistoryReplayState::Loading { request, .. } if *request == current
    ));

    assert_eq!(
        replay.complete(HistoryReplayCompletion {
            request: current,
            loaded_at_ms: 2_000,
            outcome: HistoryReplayCompletionOutcome::Loaded(rows(24.0)),
        }),
        HistoryReplayCompletionDisposition::Applied
    );
    assert_eq!(replay.rows()[0].peak_value, Some(24.0));
    assert_eq!(replay.loaded_at_ms(), Some(2_000));
}

#[test]
fn failed_refresh_retains_last_good_evidence_and_close_is_terminal() {
    let mut replay = HistoryReplayController::default();
    let loaded = replay.open().expect("open replay");
    assert_eq!(
        replay.complete(HistoryReplayCompletion {
            request: loaded,
            loaded_at_ms: 4_000,
            outcome: HistoryReplayCompletionOutcome::Loaded(rows(41.0)),
        }),
        HistoryReplayCompletionDisposition::Applied
    );

    let refresh = replay
        .select_window(HistoryWindow::SevenDays)
        .expect("request a wider replay window");
    assert_eq!(replay.rows()[0].peak_value, Some(41.0));
    assert_eq!(replay.rows_window(), Some(HistoryWindow::OneHour));
    assert_eq!(replay.loaded_at_ms(), Some(4_000));
    assert_eq!(replay.rows_request_id(), Some(loaded.id()));
    let failure = HistoryReplayError::new(HistoryReplayErrorKind::Read, "fixture read failed");
    assert_eq!(
        replay.reject_submission(refresh, failure.clone()),
        HistoryReplayCompletionDisposition::Applied
    );
    assert_eq!(replay.failure(), Some(&failure));
    assert_eq!(replay.rows()[0].peak_value, Some(41.0));
    assert_eq!(replay.loaded_at_ms(), Some(4_000));
    assert_eq!(replay.rows_window(), Some(HistoryWindow::OneHour));
    assert_eq!(replay.selected_window(), HistoryWindow::SevenDays);

    replay.close();
    assert_eq!(replay.state(), &HistoryReplayState::Closed);
    assert_eq!(
        replay.complete(HistoryReplayCompletion {
            request: refresh,
            loaded_at_ms: 5_000,
            outcome: HistoryReplayCompletionOutcome::Loaded(rows(99.0)),
        }),
        HistoryReplayCompletionDisposition::StaleIgnored
    );
    assert_eq!(replay.state(), &HistoryReplayState::Closed);

    let reopened = replay.open().expect("open a new replay session");
    assert!(matches!(
        replay.state(),
        HistoryReplayState::Loading {
            request,
            last_good: None,
        } if *request == reopened
    ));
    assert!(replay.rows().is_empty());
    assert_eq!(replay.loaded_at_ms(), None);
    assert_eq!(replay.rows_request_id(), None);
}

#[test]
fn closed_controller_rejects_refresh_and_window_selection() {
    let mut replay = HistoryReplayController::default();
    assert_eq!(replay.refresh(), Err(HistoryReplayTransitionError::Closed));
    assert_eq!(
        replay.select_window(HistoryWindow::TwentyFourHours),
        Err(HistoryReplayTransitionError::Closed)
    );
    assert_eq!(replay.selected_window(), HistoryWindow::OneHour);

    let error = HistoryReplayError::new(
        HistoryReplayErrorKind::Read,
        "界".repeat(MAX_HISTORY_REPLAY_ERROR_CHARS + 5),
    );
    assert_eq!(
        error.detail().chars().count(),
        MAX_HISTORY_REPLAY_ERROR_CHARS
    );
}

#[test]
fn performance_projection_filters_application_rows_and_keeps_last_good_request_identity() {
    use taskforest_core::core::history::ApplicationHistoryIdentity;
    use taskmanager_application::{ApplicationHistoryCapability, ApplicationHistoryStatus};
    let mut replay = HistoryReplayController::default();
    let request = replay.open().expect("open");
    let system = rows(12.0)[0].clone();
    let mut application = system.clone();
    application.key = HistorySeriesKey::for_application(
        HistoryMetric::ApplicationCpuUsagePct,
        ApplicationHistoryIdentity::verified_launcher("io.example.Reader").expect("identity"),
    );
    let _ = replay.complete(HistoryReplayCompletion {
        request,
        loaded_at_ms: 1_000,
        outcome: HistoryReplayCompletionOutcome::Loaded(Arc::from([system, application])),
    });
    let initial = replay.performance_history_projection(ApplicationHistoryCapability::Available);
    assert_eq!(initial.status, ApplicationHistoryStatus::Ready);
    assert_eq!(initial.rows.len(), 1);
    assert!(!initial.rows[0].key.is_application_series());
    assert_eq!(
        replay
            .application_history_projection(ApplicationHistoryCapability::Available)
            .rows
            .len(),
        1
    );
    let current = replay
        .select_window(HistoryWindow::TwentyFourHours)
        .expect("select");
    let refreshing = replay.performance_history_projection(ApplicationHistoryCapability::Available);
    assert!(refreshing.stale());
    assert_eq!(refreshing.rows_window, Some(HistoryWindow::OneHour));
    assert!(Arc::ptr_eq(&initial.rows, &refreshing.rows));
    assert_eq!(refreshing.source_request, Some(request.id()));
    assert_eq!(
        replay.complete(HistoryReplayCompletion {
            request,
            loaded_at_ms: 2_000,
            outcome: HistoryReplayCompletionOutcome::Loaded(rows(99.0))
        }),
        HistoryReplayCompletionDisposition::StaleIgnored
    );
    let _ = replay.complete(HistoryReplayCompletion {
        request: current,
        loaded_at_ms: 3_000,
        outcome: HistoryReplayCompletionOutcome::Loaded(rows(24.0)),
    });
    let next = replay.performance_history_projection(ApplicationHistoryCapability::Available);
    assert!(!next.stale());
    assert_eq!(next.rows[0].samples[0], 24.0);
    replay.close();
    let closed = replay.performance_history_projection(ApplicationHistoryCapability::Disabled);
    assert_eq!(closed.status, ApplicationHistoryStatus::Disabled);
    assert!(closed.rows.is_empty());
}

#[test]
fn replay_gap_projection_preserves_downtime_without_inventing_gaps_in_downsampled_windows() {
    let mut row = rows(0.0)[0].clone();
    row.samples = Arc::from([0.0, 10.0, 20.0, 30.0]);
    row.sample_times_ms = Arc::from([1_000, 2_000, 3_600_000, 3_601_000]);
    row.observed = 4;
    let samples = row.gap_aware_samples();
    assert_eq!(samples[0], 0.0, "measured zero remains a measurement");
    assert_eq!(samples.len(), 5);
    assert!(samples[2].is_nan());
    let (timeline_samples, timeline_times) = row.gap_aware_timeline();
    assert_eq!(timeline_samples.len(), samples.len());
    assert_eq!(timeline_samples[0], 0.0);
    assert_eq!(timeline_samples[1], 10.0);
    assert!(timeline_samples[2].is_nan());
    assert_eq!(timeline_samples[3], 20.0);
    assert_eq!(timeline_samples[4], 30.0);
    assert_eq!(
        &*timeline_times,
        &[1_000, 2_000, 2_000, 3_600_000, 3_601_000],
        "an inserted break marker stays paired with its preceding observed completion"
    );
    row.sample_times_ms = Arc::from([1_000, 301_000, 601_000, 901_000]);
    row.observed = 100_000;
    assert_eq!(
        &*row.gap_aware_samples(),
        &*row.samples,
        "regular downsampled points represent continuous dense records"
    );
    assert_eq!(
        &*row.gap_aware_timeline().1,
        &[1_000, 301_000, 601_000, 901_000]
    );
}

#[test]
fn playback_binds_the_recorded_span_and_resets_on_new_request_and_close() {
    use taskforest_core::core::history::{HistoryReplayPlaybackStatus, HistoryReplaySpeed};
    use taskmanager_application::ApplicationHistoryCapability;
    let mut replay = HistoryReplayController::default();
    let request = replay.open().expect("open");
    assert!(!replay.playback().has_span());
    assert!(!replay.toggle_playback());
    assert_eq!(
        replay.playback().status(),
        HistoryReplayPlaybackStatus::Paused
    );

    let mut first = rows(1.0)[0].clone();
    first.samples = Arc::from([1.0, f32::NAN, 3.0]);
    first.sample_times_ms = Arc::from([1_000, 2_000, 3_500]);
    first.observed = 2;
    first.gaps = 1;
    let mut second = rows(5.0)[0].clone();
    second.key = HistorySeriesKey::system(HistoryMetric::MemoryUsedPct);
    second.samples = Arc::from([4.0, 6.0]);
    second.sample_times_ms = Arc::from([1_500, 4_000]);
    second.observed = 2;
    assert_eq!(
        replay.complete(HistoryReplayCompletion {
            request,
            loaded_at_ms: 5_000,
            outcome: HistoryReplayCompletionOutcome::Loaded(Arc::from([first, second])),
        }),
        HistoryReplayCompletionDisposition::Applied
    );
    let playback = replay.playback();
    assert_eq!(
        (
            playback.start_ms(),
            playback.end_ms(),
            playback.duration_ms()
        ),
        (1_000, 4_000, 3_000)
    );
    assert_eq!(playback.status(), HistoryReplayPlaybackStatus::Paused);

    assert!(replay.set_playback_speed(HistoryReplaySpeed::Double));
    assert!(replay.toggle_playback());
    assert!(replay.advance_playback(500));
    assert_eq!(replay.playback().position_ms(), 1_000);
    assert!(replay.playback().is_playing());
    let projection = replay.performance_history_projection(ApplicationHistoryCapability::Available);
    assert_eq!(projection.playback, replay.playback());

    let next = replay
        .select_window(HistoryWindow::SevenDays)
        .expect("new request");
    assert_eq!(replay.playback().position_ms(), 0);
    assert_eq!(replay.playback().speed(), HistoryReplaySpeed::Double);
    assert_eq!(
        replay.playback().status(),
        HistoryReplayPlaybackStatus::Paused
    );
    assert!(!replay.advance_playback(100));
    assert_eq!(
        replay.complete(HistoryReplayCompletion {
            request: next,
            loaded_at_ms: 6_000,
            outcome: HistoryReplayCompletionOutcome::Loaded(rows(9.0)),
        }),
        HistoryReplayCompletionDisposition::Applied
    );
    assert_eq!(replay.playback().duration_ms(), 0);
    assert!(!replay.toggle_playback());

    let refresh = replay.refresh().expect("refresh request");
    let _ = replay.complete(HistoryReplayCompletion {
        request: refresh,
        loaded_at_ms: 7_000,
        outcome: HistoryReplayCompletionOutcome::Failed(HistoryReplayError::new(
            HistoryReplayErrorKind::Read,
            "fixture failure",
        )),
    });
    replay.close();
    assert!(!replay.playback().has_span());
    assert_eq!(replay.playback().speed(), HistoryReplaySpeed::Double);
}

/// `pause_playback` and `rewind_playback` return whether the playback state
/// actually changed — `true` only when the operation moved the cursor or
/// the status. Asserting both the changed and unchanged cases makes a
/// constant-return mutation observable.
#[test]
fn pause_and_rewind_report_whether_the_playback_state_changed() {
    use taskforest_core::core::history::{HistoryReplayPlaybackStatus, HistoryReplaySpeed};
    use taskmanager_application::ApplicationHistoryCapability;
    let mut replay = HistoryReplayController::default();
    let request = replay.open().expect("open");
    let mut first = rows(1.0)[0].clone();
    first.samples = Arc::from([1.0, 2.0]);
    first.sample_times_ms = Arc::from([1_000, 3_000]);
    first.observed = 2;
    assert_eq!(
        replay.complete(HistoryReplayCompletion {
            request,
            loaded_at_ms: 5_000,
            outcome: HistoryReplayCompletionOutcome::Loaded(Arc::from([first])),
        }),
        HistoryReplayCompletionDisposition::Applied
    );

    // The cursor is already paused at zero: pausing changes nothing.
    assert!(
        !replay.pause_playback(),
        "pausing an already-paused cursor reports no change"
    );
    // Rewinding a cursor that is already at zero and paused changes nothing.
    assert!(
        !replay.rewind_playback(),
        "rewinding an already-rewound cursor reports no change"
    );

    // Now play, then pause: the pause changes the status and reports true.
    assert!(
        replay.toggle_playback(),
        "playing from paused reports a change"
    );
    assert!(replay.playback().is_playing());
    assert!(
        replay.pause_playback(),
        "pausing a playing cursor reports a change"
    );
    assert_eq!(
        replay.playback().status(),
        HistoryReplayPlaybackStatus::Paused
    );

    // Rewinding a moved cursor reports a change and resets the position.
    replay.set_playback_speed(HistoryReplaySpeed::Double);
    assert!(replay.toggle_playback());
    assert!(replay.advance_playback(500));
    assert_ne!(replay.playback().position_ms(), 0);
    assert!(
        replay.rewind_playback(),
        "rewinding a moved cursor reports a change"
    );
    assert_eq!(replay.playback().position_ms(), 0);
    assert_eq!(
        replay.playback().status(),
        HistoryReplayPlaybackStatus::Paused
    );

    // A controller that never opened a span cannot claim a rewind change.
    let mut empty = HistoryReplayController::default();
    assert!(!empty.rewind_playback());
    assert!(!empty.pause_playback());
    let projection = replay.performance_history_projection(ApplicationHistoryCapability::Available);
    assert_eq!(projection.playback, replay.playback());
}
