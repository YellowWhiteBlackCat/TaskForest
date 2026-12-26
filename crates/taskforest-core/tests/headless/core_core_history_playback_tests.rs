use super::*;

#[test]
fn unbound_playback_stays_paused_and_never_advances() {
    let mut playback = HistoryReplayPlayback::default();
    assert_eq!(playback.speed(), HistoryReplaySpeed::Normal);
    assert_eq!(playback.status(), HistoryReplayPlaybackStatus::Paused);
    assert!(!playback.has_span());
    assert_eq!(playback.duration_ms(), 0);
    assert_eq!(playback.fraction(), 0.0);
    assert!(!playback.play());
    assert!(!playback.toggle());
    assert!(!playback.advance(1_000));
    assert_eq!(playback.position_ms(), 0);
    assert_eq!(playback.status(), HistoryReplayPlaybackStatus::Paused);
}

#[test]
fn speeds_scale_elapsed_time_and_the_catalog_covers_every_rate() {
    assert_eq!(HistoryReplaySpeed::ALL.len(), 4);
    assert_eq!(
        HistoryReplaySpeed::ALL.map(HistoryReplaySpeed::compact_token),
        ["0.5x", "1x", "2x", "5x"]
    );
    assert_eq!(HistoryReplaySpeed::Half.scale_elapsed_ms(1_001), 500);
    assert_eq!(HistoryReplaySpeed::Normal.scale_elapsed_ms(1_001), 1_001);
    assert_eq!(HistoryReplaySpeed::Double.scale_elapsed_ms(1_001), 2_002);
    assert_eq!(HistoryReplaySpeed::Fast.scale_elapsed_ms(1_001), 5_005);
    assert_eq!(
        HistoryReplaySpeed::Fast.scale_elapsed_ms(u64::MAX),
        u64::MAX
    );
}

#[test]
fn play_pause_speed_changes_and_end_of_span_are_bounded() {
    let mut playback = HistoryReplayPlayback::new();
    assert!(playback.bind_span(10_000, 14_000));
    assert_eq!(playback.duration_ms(), 4_000);
    assert_eq!(playback.current_ms(), 10_000);

    assert!(playback.set_speed(HistoryReplaySpeed::Double));
    assert!(!playback.set_speed(HistoryReplaySpeed::Double));
    assert!(playback.play());
    assert_eq!(playback.status(), HistoryReplayPlaybackStatus::Playing);
    assert!(playback.advance(500));
    assert_eq!(playback.position_ms(), 1_000);
    assert_eq!(playback.current_ms(), 11_000);
    assert_eq!(playback.fraction(), 0.25);

    assert!(playback.pause());
    assert!(!playback.advance(1_000));
    assert_eq!(playback.position_ms(), 1_000);

    assert!(playback.set_speed(HistoryReplaySpeed::Half));
    assert!(playback.toggle());
    assert!(playback.advance(1_001));
    assert_eq!(playback.position_ms(), 1_500);
    assert!(!playback.advance(0));

    assert!(playback.advance(100_000));
    assert_eq!(playback.position_ms(), 4_000);
    assert_eq!(playback.status(), HistoryReplayPlaybackStatus::Ended);
    assert_eq!(playback.fraction(), 1.0);
    assert!(!playback.advance(10));
    assert!(!playback.pause());

    assert!(playback.toggle());
    assert_eq!(playback.position_ms(), 0);
    assert_eq!(playback.status(), HistoryReplayPlaybackStatus::Playing);
    assert_eq!(playback.current_ms(), 10_000);
}

#[test]
fn seeking_clamps_and_rebinding_resets_position_but_keeps_speed() {
    let mut playback = HistoryReplayPlayback::new();
    playback.set_speed(HistoryReplaySpeed::Fast);
    playback.bind_span(4_000, 1_000);
    assert_eq!(playback.start_ms(), 1_000);
    assert_eq!(playback.end_ms(), 4_000);
    assert_eq!(playback.duration_ms(), 3_000);

    assert!(playback.seek(2_500));
    assert_eq!(playback.position_ms(), 2_500);
    assert!(playback.seek(9_000));
    assert_eq!(playback.position_ms(), 3_000);
    assert_eq!(playback.status(), HistoryReplayPlaybackStatus::Ended);
    assert!(playback.seek(1_000));
    assert_eq!(playback.status(), HistoryReplayPlaybackStatus::Paused);

    playback.play();
    playback.seek(2_000);
    assert!(playback.rewind());
    assert_eq!(playback.position_ms(), 0);
    assert_eq!(playback.status(), HistoryReplayPlaybackStatus::Paused);

    assert!(playback.bind_span(0, 5));
    assert_eq!(playback.speed(), HistoryReplaySpeed::Fast);
    assert_eq!(playback.position_ms(), 0);
    assert!(playback.clear_span());
    assert!(!playback.has_span());
    assert_eq!(playback.speed(), HistoryReplaySpeed::Fast);
}
