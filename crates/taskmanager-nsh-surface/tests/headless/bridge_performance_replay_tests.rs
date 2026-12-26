// test-intent: behavior
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, MountItem};
use taskforest_core::core::history::{
    HistoricalSample, HistoryMetric, HistoryReplayPlaybackStatus, HistoryReplaySpeed,
    HistorySeriesKey, HistoryWindow,
};
use taskforest_core::core::time::{LocalTimeRules, LocalTimeRulesObservation, unix_millis};
use taskmanager_app_host::{HistoryPersistenceShutdownOutcome, NativeAppHost};
use taskmanager_application::i18n::{Language, t, with_language};
use taskmanager_application::{
    AppAction, AppPage, ApplicationHistoryCapability, HistoryReplayCompletion,
    HistoryReplayCompletionDisposition, HistoryReplayCompletionOutcome, HistoryReplayController,
    HistoryReplayError, HistoryReplayErrorKind, HistoryReplayRow,
};
use unicode_width::UnicodeWidthStr;

use super::{PerformanceReplayAction, PerformanceReplayView, ReplayCards, Session};
use crate::bridge::ViewModel;
use crate::bridge::chart_cards::render_replay_trace;
use crate::snapshot::body_rows_at;
use crate::theme_binding::tokens;
use crate::ui::performance::replay::{ReplayCell, ReplayPart, replay_panel, terminal_replay_row};

#[test]
fn disabled_replay_is_not_an_entrance_to_live_data() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    session.performance_replay_action(PerformanceReplayAction::Toggle);
    let view = session.view_model();
    assert!(!view.performance_replay.is_replay());
    assert!(view.performance_replay.cards.is_empty());
    assert!(
        body_rows_at(&view, 80, 10, 0)
            .0
            .iter()
            .any(|row| row.chart.is_some())
    );
    session.set_history_persistence(true);
    let unavailable = session.view_model();
    assert!(!unavailable.performance_replay.can_open());
    assert!(unavailable.performance_replay.startup_notice().is_some());
    session.performance_replay_action(PerformanceReplayAction::Toggle);
    assert!(!session.view_model().performance_replay.is_replay());
}

struct TestHistory(PathBuf);

impl TestHistory {
    fn create() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nonce = NEXT.fetch_add(1, Ordering::Relaxed);
        Self(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../.tmp/nsh-replay")
                .join(format!("{}-{nonce}", std::process::id())),
        )
    }

    fn host(&self) -> NativeAppHost {
        NativeAppHost::from_paths(
            self.0.join("config.json"),
            self.0.join("history"),
            time_rules(),
        )
    }

    fn connect(&self) -> Session {
        let mut session = Session::demo();
        let host = self.host();
        session.local_time_rules = host.local_time_rules();
        session
            .history
            .install_connector(host.history_frontend_connector());
        session.set_history_persistence(true);
        session.act(AppAction::SelectPage(AppPage::Performance));
        await_model(&mut session, |view| view.performance_replay.can_open());
        session
    }

    fn seed(&self) {
        let writer = self
            .host()
            .history_persistence_writer()
            .expect("fixture writer");
        let now = unix_millis(SystemTime::now());
        const HOUR_MS: u64 = 60 * 60 * 1000;
        let cpu = HistorySeriesKey::system(HistoryMetric::CpuUsagePct);
        for (revision, age, value) in [
            (1, 48 * HOUR_MS, Some(99.0)),
            (2, 2 * HOUR_MS, Some(92.0)),
            (3, 6_000, Some(23.0)),
            (4, 5_000, None),
            (5, 4_000, Some(0.0)),
        ] {
            let at = now - age;
            writer.record_sink.record_sample(
                cpu.clone(),
                HistoricalSample {
                    revision,
                    completed_at_ms: at,
                    measured_at_ms: value.map(|_| at),
                    value,
                },
            );
        }
        assert_eq!(
            writer.shutdown(),
            HistoryPersistenceShutdownOutcome::Released
        );
    }
}

impl Drop for TestHistory {
    fn drop(&mut self) {
        if self.0.exists() {
            std::fs::remove_dir_all(&self.0).expect("remove exact replay fixture");
        }
    }
}

fn time_rules() -> LocalTimeRulesObservation {
    LocalTimeRulesObservation::current(LocalTimeRules::utc(), 0)
}

fn await_model(session: &mut Session, ready: impl Fn(&ViewModel) -> bool) -> ViewModel {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        session.drain();
        let view = session.view_model();
        if ready(&view) {
            return view;
        }
        assert!(
            Instant::now() < deadline,
            "history fixture did not settle: {:?}",
            view.performance_replay
        );
        sleep(Duration::from_millis(5));
    }
}

#[test]
fn persisted_windows_change_the_shared_graph_without_touching_live_history() {
    let fixture = TestHistory::create();
    fixture.seed();
    let mut session = fixture.connect();
    let live = session.view_model().cpu_series;
    session.handle_key("r", false, false, false, false);
    let one_hour = await_model(&mut session, |vm| {
        vm.performance_replay.is_replay()
            && vm.performance_replay.rows_window.is_some()
            && vm.performance_replay.status().is_none()
    });
    let replay = &one_hour.performance_replay;
    assert_eq!(replay.window, HistoryWindow::OneHour);
    assert_eq!(replay.cards.len(), 1);
    assert_eq!(replay.cards[0].peak, Some(23.0));
    assert_eq!((replay.cards[0].observed, replay.cards[0].gaps), (2, 1));
    assert!(replay.cards[0].samples.iter().any(|value| value.is_nan()));
    assert!(replay.cards[0].samples.contains(&0.0));
    assert!(replay.loaded_at().is_some());

    let (narrow, _) = body_rows_at(&one_hour, 40, 7, 0);
    assert!(
        narrow
            .iter()
            .all(|row| row.chart.is_none() && row.target.is_none())
    );
    assert!(
        narrow
            .iter()
            .any(|row| matches!(row.replay, Some(ReplayCell::Controls(_))))
    );
    assert!(narrow.iter().any(|row| row.text.contains("cpu-usage-pct")));
    assert!(narrow.iter().any(|row| matches!(
        row.replay,
        Some(ReplayCell::Series {
            part: ReplayPart::Summary,
            ..
        })
    ) && row.text.contains("23.0")));
    assert!(narrow.iter().all(|row| row.text.width() <= 40));

    session.handle_key("w", false, false, false, false);
    let loading_vm = session.view_model();
    let loading = &loading_vm.performance_replay;
    assert_eq!(loading.window, HistoryWindow::TwentyFourHours);
    assert_eq!(loading.retained_window(), Some(HistoryWindow::OneHour));
    assert_eq!(loading.cards[0].peak, Some(23.0));
    assert_eq!(loading.status().as_deref(), Some(t("perf.replay.loading")));
    assert!(Arc::ptr_eq(&replay.cards[0], &loading.cards[0]));
    let (scrolled, _) = body_rows_at(&loading_vm, 40, 5, 3);
    assert!(
        scrolled
            .iter()
            .any(|row| row.text.starts_with("[1h] cpu-usage-pct"))
    );

    let day = await_model(&mut session, |view| {
        view.performance_replay.rows_window == Some(HistoryWindow::TwentyFourHours)
    });
    assert_eq!(day.performance_replay.cards[0].peak, Some(92.0));
    assert!(day.performance_replay.retained_window().is_none());
    session.performance_replay_action(PerformanceReplayAction::SelectWindow(
        HistoryWindow::SevenDays,
    ));
    let week = await_model(&mut session, |view| {
        view.performance_replay.rows_window == Some(HistoryWindow::SevenDays)
    });
    assert_eq!(week.performance_replay.cards[0].peak, Some(99.0));
    session.request_refresh(week.refresh_request());
    assert_eq!(
        session.view_model().performance_replay.status().as_deref(),
        Some(t("perf.replay.loading"))
    );

    session.handle_key("Escape", false, false, false, false);
    let back = session.view_model();
    assert!(!back.performance_replay.is_replay());
    assert_eq!(back.cpu_series, live);
    assert!(
        body_rows_at(&back, 80, 10, 0)
            .0
            .iter()
            .any(|row| row.chart.is_some())
    );
    assert_eq!(session.history.window(), HistoryWindow::SevenDays);
}

#[test]
fn persisted_replay_playback_advances_at_selected_speed_and_pauses_on_live_return() {
    with_language(Language::En, || {
        let fixture = TestHistory::create();
        fixture.seed();
        let mut session = fixture.connect();
        session.performance_replay_action(PerformanceReplayAction::Toggle);
        let loaded = await_model(&mut session, |vm| {
            vm.performance_replay.is_replay()
                && vm.performance_replay.rows_window.is_some()
                && vm.performance_replay.status().is_none()
        });
        let replay = &loaded.performance_replay;
        assert!(replay.playback_enabled());
        assert_eq!(replay.playback.duration_ms(), 2_000);
        assert_eq!(replay.playback.position_ms(), 0);
        assert_eq!(replay.playback.speed(), HistoryReplaySpeed::Normal);
        assert_eq!(replay.cards[0].playback_value(replay.playback), Some(23.0));
        assert!(
            replay
                .playback_status_text()
                .as_deref()
                .is_some_and(|text| text.contains("00:00 / 00:02") && text.contains("Paused"))
        );

        session.performance_replay_action(PerformanceReplayAction::TogglePlayback);
        let playing = session.view_model();
        assert!(playing.performance_replay.playback.is_playing());
        assert_eq!(
            playing.performance_replay.playback_toggle_key(),
            "perf.replay.pause"
        );
        let tick_base = session.replay_tick;
        session.advance_replay_tick(tick_base + Duration::from_millis(500));
        let progressed = session.view_model();
        assert_eq!(progressed.performance_replay.playback.position_ms(), 500);
        assert_eq!(
            progressed.performance_replay.cards[0]
                .playback_value(progressed.performance_replay.playback),
            Some(23.0)
        );

        session.performance_replay_action(PerformanceReplayAction::SetPlaybackSpeed(
            HistoryReplaySpeed::Double,
        ));
        assert!(session.advance_replay_playback(500));
        let at_gap = session.view_model();
        assert_eq!(at_gap.performance_replay.playback.position_ms(), 1_500);
        assert_eq!(
            at_gap.performance_replay.cards[0].playback_value(at_gap.performance_replay.playback),
            None,
            "a gap marker is never fabricated into a zero"
        );

        assert!(session.advance_replay_playback(1_000));
        let ended = session.view_model();
        assert_eq!(ended.performance_replay.playback.position_ms(), 2_000);
        assert_eq!(
            ended.performance_replay.playback.status(),
            HistoryReplayPlaybackStatus::Ended
        );
        assert_eq!(
            ended.performance_replay.cards[0].playback_value(ended.performance_replay.playback),
            Some(0.0)
        );
        assert_eq!(
            ended.performance_replay.playback_toggle_key(),
            "perf.replay.play_again"
        );
        assert!(
            ended
                .performance_replay
                .playback_status_text()
                .as_deref()
                .is_some_and(|text| text.contains("00:02 / 00:02") && text.contains("Ended"))
        );

        session.performance_replay_action(PerformanceReplayAction::TogglePlayback);
        let restarted = session.view_model();
        assert_eq!(restarted.performance_replay.playback.position_ms(), 0);
        assert!(restarted.performance_replay.playback.is_playing());

        session.performance_replay_action(PerformanceReplayAction::Toggle);
        let live = session.view_model();
        assert!(!live.performance_replay.is_replay());
        assert!(!live.performance_replay.playback.is_playing());
        assert!(!session.advance_replay_playback(500));
    });
}

#[test]
fn demo_replay_seed_exposes_multi_speed_controls_and_current_readout() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        session.act(AppAction::SelectPage(AppPage::Performance));
        session.seed_demo_performance_replay();
        let vm = session.view_model();
        let replay = &vm.performance_replay;
        assert!(replay.is_replay());
        assert_eq!(replay.cards.len(), 2);
        assert!(replay.playback_enabled());
        assert!(replay.playback.is_playing());
        assert_eq!(replay.playback.speed(), HistoryReplaySpeed::Fast);
        assert_eq!(replay.playback.position_ms(), 600_000);
        assert_eq!(replay.cards[0].playback_value(replay.playback), Some(54.0));
        assert_eq!(replay.cards[1].playback_value(replay.playback), Some(51.0));
        assert!(
            replay.cards[0]
                .readout(replay.playback)
                .contains("current 54.0")
        );
        let status = replay.playback_status_text().expect("playback status");
        assert!(
            status.contains("10:00 / 1:00:00")
                && status.contains("5x")
                && status.contains("Playing"),
            "{status}"
        );
        let rows = body_rows_at(&vm, 100, 12, 0).0;
        assert!(
            rows.iter()
                .any(|row| row.text.contains("10:00 / 1:00:00") && row.text.contains("Playing"))
        );
        assert!(rows.iter().any(|row| row.text.contains("current 54.0")));
    });
}

#[test]
fn a_loaded_empty_window_is_not_a_live_trace() {
    let fixture = TestHistory::create();
    let mut session = fixture.connect();
    session.performance_replay_action(PerformanceReplayAction::Toggle);
    let loaded = await_model(&mut session, |vm| {
        vm.performance_replay.status().as_deref() == Some(t("perf.replay.empty"))
    });
    assert!(loaded.performance_replay.cards.is_empty());
    assert!(!loaded.performance_replay.read_failed());
    assert!(loaded.performance_replay.loaded_at().is_some());
    assert!(
        body_rows_at(&loaded, 40, 8, 0)
            .0
            .iter()
            .all(|row| row.chart.is_none())
    );
    session.performance_replay_action(PerformanceReplayAction::SelectWindow(
        HistoryWindow::TwentyFourHours,
    ));
    let reading = session.view_model();
    assert_eq!(
        reading.performance_replay.retained_window(),
        Some(HistoryWindow::OneHour),
        "the last successful empty window is still the source of the recorded load time",
    );
    assert_eq!(
        reading.performance_replay.loaded_at(),
        loaded.performance_replay.loaded_at(),
    );
    assert!(reading.performance_replay.cards.is_empty());
    let day = await_model(&mut session, |vm| {
        vm.performance_replay.rows_window == Some(HistoryWindow::TwentyFourHours)
    });
    assert_eq!(
        day.performance_replay.status().as_deref(),
        Some(t("perf.replay.empty"))
    );
    assert!(day.performance_replay.retained_window().is_none());
    session.set_history_persistence(false);
    assert!(!session.view_model().performance_replay.is_replay());
}

fn accepted_fixture() -> (HistoryReplayController, ReplayCards) {
    let mut owner = HistoryReplayController::default();
    let request = owner.open().expect("opening history");
    let outcome = HistoryReplayCompletionOutcome::Loaded(Arc::from([HistoryReplayRow {
        key: HistorySeriesKey::system(HistoryMetric::CpuTemperatureC),
        samples: Arc::from([-5.0, f32::NAN, 3.0, 0.0]),
        sample_times_ms: Arc::from([1_000, 2_000, 3_000, 4_000]),
        peak_value: Some(3.0),
        peak_measured_at_ms: Some(3_000),
        observed: 3,
        gaps: 1,
        clock_jumps: 0,
    }]));
    assert_eq!(
        owner.complete(HistoryReplayCompletion {
            request,
            loaded_at_ms: 5_000,
            outcome
        }),
        HistoryReplayCompletionDisposition::Applied,
    );
    (owner, ReplayCards::default())
}

#[test]
fn failed_generation_keeps_last_good_but_cannot_claim_its_range_or_forge_a_bridge() {
    // The host locale owns the copy; the typed read failure is spelled by
    // the English catalog, so the test pins it instead of following the
    // machine.
    with_language(Language::En, || {
        let (mut owner, mut accepted) = accepted_fixture();
        let request = owner
            .select_window(HistoryWindow::SevenDays)
            .expect("new replay request");
        let project = |owner: &HistoryReplayController, cache: &mut ReplayCards| {
            PerformanceReplayView::project(
                owner.performance_history_projection(ApplicationHistoryCapability::Available),
                &time_rules(),
                cache,
            )
        };
        let reading = project(&owner, &mut accepted);
        let outcome = HistoryReplayCompletionOutcome::Failed(HistoryReplayError::new(
            HistoryReplayErrorKind::Read,
            "private file location must never be shown",
        ));
        owner.complete(HistoryReplayCompletion {
            request,
            loaded_at_ms: 6_000,
            outcome,
        });
        let failed = project(&owner, &mut accepted);
        assert!(failed.read_failed());
        let status = failed.status().expect("typed read failure");
        assert!(status.contains("(read)") && !status.contains("private"));
        assert_eq!(failed.retained_window(), Some(HistoryWindow::OneHour));
        assert_eq!(failed.loaded_at(), reading.loaded_at());
        assert!(Arc::ptr_eq(&failed.cards[0], &reading.cards[0]));
        assert_eq!(failed.cards[0].axis, [-5.0, 3.0]);
        let trace = render_replay_trace(&failed.cards[0].samples, failed.cards[0].axis, 2);
        assert!(trace.starts_with(' '), "missing bucket painted: {trace:?}");
        assert_ne!(trace, "  ");
    })
}

fn panel_model() -> ViewModel {
    let (owner, mut accepted) = accepted_fixture();
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    let mut vm = session.view_model();
    vm.performance_replay = Arc::new(PerformanceReplayView::project(
        owner.performance_history_projection(ApplicationHistoryCapability::Available),
        &time_rules(),
        &mut accepted,
    ));
    vm
}

#[component]
fn ReplayPanelFixture() -> impl IntoElement {
    let model = panel_model();
    replay_panel(
        computed(move || model.performance_replay.clone()),
        move |card, _playback| {
            // Only the plot primitive is replaced on this test host.
            text(move || {
                card.with(|series| {
                    format!(
                        "{} plotted slots",
                        series.as_ref().map_or(0, |s| s.samples.len())
                    )
                })
            })
            .h(px(72.0))
            .into_element()
        },
        |_| {},
        |_| {},
        |_| {},
    )
}

#[component]
fn ReplayCellFixture() -> impl IntoElement {
    let vm = panel_model();
    let rows = body_rows_at(&vm, 40, 10, 0).0;
    let model = signal(Rc::new(vm));
    let mut group = view();
    for cell in rows.into_iter().filter_map(|row| row.replay) {
        group = group.child(terminal_replay_row(
            model,
            computed(move || cell.clone()),
            || 40,
            px(16.0),
            |_| {},
        ));
    }
    group
}

fn mounted_copy(root: Root, width: f32, height: f32) -> (Vec<String>, Vec<String>) {
    let mut core = Core::new(ApproxTextEngine, size(px(width), px(height)));
    core.set_components(nsh_base::registry());
    core.mount_root(&root.tokens(tokens()));
    let mut ids = Vec::new();
    let mut copy = Vec::new();
    for _ in 0..8 {
        let Some(batch) = core.commit() else { break };
        for item in batch.items {
            match item {
                MountItem::ViewProps { props, .. } => {
                    ids.extend(props.test_id.map(|id| id.to_string()));
                }
                MountItem::Text { text, .. } => copy.push(text.text.to_string()),
                _ => {}
            }
        }
    }
    (ids, copy)
}

#[test]
fn replay_card_and_window_choices_are_mounted_in_both_hosts() {
    // The host locale owns the copy; the replay summary is spelled by the
    // English catalog, so the test pins it instead of following the machine.
    with_language(Language::En, || {
        let (point_ids, point_copy) = mounted_copy(Root::of::<ReplayPanelFixture>(), 480.0, 320.0);
        let (cell_ids, cell_copy) = mounted_copy(Root::of::<ReplayCellFixture>(), 360.0, 176.0);
        for ids in [&point_ids, &cell_ids] {
            assert!(ids.iter().any(|id| id == "nsh-replay-toggle"), "{ids:?}");
            assert!(ids.iter().any(|id| id == "nsh-replay-24h"), "{ids:?}");
            assert!(ids.iter().any(|id| id == "nsh-replay-refresh"), "{ids:?}");
            assert!(ids.iter().any(|id| id == "nsh-replay-playback"), "{ids:?}");
            assert!(
                ids.iter().any(|id| id == "nsh-replay-speed-0.5x"),
                "{ids:?}"
            );
            assert!(ids.iter().any(|id| id == "nsh-replay-speed-5x"), "{ids:?}");
        }
        for copy in [&point_copy, &cell_copy] {
            assert!(
                copy.iter()
                    .any(|line| line.contains("00:00 / 00:03") && line.contains("Paused")),
                "{copy:?}"
            );
        }
        assert!(
            point_copy
                .iter()
                .any(|line| line.contains("4 plotted slots")),
            "{point_copy:?}"
        );
        for copy in [&point_copy, &cell_copy] {
            assert!(
                copy.iter().any(|line| line.contains("cpu-temperature-c")),
                "{copy:?}"
            );
            assert!(
                copy.iter()
                    .any(|line| line.contains("3.0") && line.contains("1 gaps")),
                "{copy:?}"
            );
        }
        assert!(
            cell_copy.iter().any(|line| line.starts_with("▁ ")),
            "{cell_copy:?}"
        );
    })
}
