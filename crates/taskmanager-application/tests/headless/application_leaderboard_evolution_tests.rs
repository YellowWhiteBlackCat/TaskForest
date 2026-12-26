//! Bounded leaderboard recording, stepping and playback behavior.

use crate::leaderboard_evolution::{
    LEADERBOARD_PLAYBACK_FRAME_MS, LeaderboardEvolutionController, MAX_LEADERBOARD_SAMPLES,
};
use taskforest_core::core::process::{
    LeaderboardMetric, LeaderboardMovement, ProcessItem, ProcessScalarObservations,
};
use taskforest_core::core::{FailureKind, ScalarObservation};

fn process(pid: u32, token: u64, name: &str, cpu: Option<f32>, memory: u64) -> ProcessItem {
    let mut item = ProcessItem::new(pid, name);
    item.apply_scalar_observations(ProcessScalarObservations {
        start_token: ScalarObservation::available(token, 1),
        cpu_percentage: cpu.map_or_else(
            || ScalarObservation::unavailable(FailureKind::Unsupported),
            |value| ScalarObservation::available(value, 1),
        ),
        memory_bytes: ScalarObservation::available(memory, 1),
        ..ProcessScalarObservations::default()
    });
    item
}

#[test]
fn record_deduplicates_bounds_and_follows_the_latest_sample() {
    let mut controller = LeaderboardEvolutionController::default();
    assert!(controller.is_empty());
    assert!(!controller.record(0, &[]));
    assert!(controller.record(1_000, &[process(1, 10, "a", Some(1.0), 10)]));
    assert!(!controller.record(1_000, &[]));
    assert_eq!(controller.len(), 1);
    assert_eq!(
        controller.projection().expect("projection").total_samples,
        1
    );
    assert!(!controller.can_step_previous());
    assert!(!controller.can_step_next());

    for index in 0..(MAX_LEADERBOARD_SAMPLES as u64 + 5) {
        assert!(controller.record(
            2_000 + index * 1_000,
            &[process(1, 10, "a", Some(index as f32), 10)]
        ));
    }
    let projection = controller.projection().expect("latest projection");
    assert_eq!(projection.total_samples, MAX_LEADERBOARD_SAMPLES);
    assert_eq!(projection.cursor_index, MAX_LEADERBOARD_SAMPLES - 1);
    assert_eq!(projection.earliest_timestamp_ms, 7_000);
    assert_eq!(projection.current_timestamp_ms, 30_000);
}

#[test]
fn stepping_metric_selection_and_playback_follow_recorded_frames() {
    let mut controller = LeaderboardEvolutionController::default();
    controller.record(
        1_000,
        &[
            process(1, 10, "steady", Some(50.0), 100),
            process(2, 20, "falls", Some(30.0), 200),
            process(3, 30, "rises", Some(5.0), 50),
            process(4, 40, "exits", Some(20.0), 90),
        ],
    );
    controller.record(
        2_000,
        &[
            process(1, 10, "steady", Some(50.0), 100),
            process(2, 20, "falls", Some(1.0), 200),
            process(3, 30, "rises", Some(40.0), 50),
            process(5, 50, "arrives", Some(35.0), 300),
        ],
    );
    controller.record(
        3_000,
        &[
            process(3, 30, "rises", Some(60.0), 50),
            process(1, 10, "steady", Some(50.0), 100),
            process(5, 50, "arrives", Some(35.0), 300),
        ],
    );
    let last = controller.projection().expect("third projection");
    assert_eq!(last.current_timestamp_ms, 3_000);
    assert_eq!(last.previous_timestamp_ms, Some(2_000));
    assert_eq!(last.rows[0].name, "rises");
    assert_eq!(last.rows[0].movement, LeaderboardMovement::Rose);

    assert!(controller.step_previous());
    let second = controller.projection().expect("second projection");
    assert_eq!(second.current_timestamp_ms, 2_000);
    assert_eq!(second.previous_timestamp_ms, Some(1_000));
    assert!(
        second
            .rows
            .iter()
            .any(|row| row.movement == LeaderboardMovement::Steady)
    );
    assert!(controller.step_previous());
    assert_eq!(controller.projection().expect("first").cursor_index, 0);
    assert!(!controller.step_previous());
    assert!(controller.step_next());
    assert!(controller.step_next());
    assert!(!controller.step_next());

    assert!(controller.set_metric(LeaderboardMetric::Memory));
    assert!(!controller.set_metric(LeaderboardMetric::Memory));
    let memory = controller.projection().expect("memory projection");
    assert_eq!(memory.metric, LeaderboardMetric::Memory);
    assert_eq!(memory.rows[0].name, "arrives");
    assert_eq!(memory.rows[0].current_rank, Some(1));

    assert!(controller.step_previous());
    assert!(controller.step_previous());
    assert!(!controller.step_previous());
    assert!(controller.toggle_playback());
    assert!(controller.is_playing());
    assert!(!controller.advance_playback(LEADERBOARD_PLAYBACK_FRAME_MS - 1));
    assert!(controller.advance_playback(1));
    assert_eq!(controller.projection().expect("advanced").cursor_index, 1);
    assert!(controller.is_playing());
    assert!(controller.advance_playback(LEADERBOARD_PLAYBACK_FRAME_MS));
    let final_frame = controller.projection().expect("final frame");
    assert_eq!(final_frame.cursor_index, 2);
    assert!(!final_frame.playing);
    assert!(!controller.is_playing());
    assert!(!controller.advance_playback(LEADERBOARD_PLAYBACK_FRAME_MS));

    assert!(controller.toggle_playback());
    assert_eq!(
        controller.projection().expect("restarted").cursor_index,
        0,
        "playing from the final frame restarts at the first sample"
    );
    assert!(controller.toggle_playback());
    assert!(!controller.is_playing());
    controller.clear();
    assert!(controller.is_empty());
    assert!(controller.projection().is_none());
}
