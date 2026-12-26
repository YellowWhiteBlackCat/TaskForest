// test-intent: behavior
//! Recorded leaderboard evolution, actions and mounted History panel behavior.

use super::*;
use crate::ui::leaderboard::leaderboard_panel;
use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use taskforest_core::core::process::LeaderboardMetric;
use taskmanager_application::i18n::{Language, with_language};
use taskmanager_application::{AppAction, AppPage};

fn demo_session() -> Session {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::AppHistory));
    session.seed_demo_leaderboard_evolution();
    session
}

#[test]
fn demo_seed_projects_three_samples_with_rank_shifts_and_exits() {
    with_language(Language::En, || {
        let session = demo_session();
        let view = session.view_model().leaderboard_evolution;
        assert!(!view.empty);
        assert_eq!(view.metric, LeaderboardMetric::Cpu);
        assert_eq!(view.position, "Sample 3/3 · T+10:00");
        assert_eq!(view.summary, "1 rose · 3 fell · 1 new · 1 exited");
        assert!(view.can_previous);
        assert!(!view.can_next);
        assert!(!view.playing);
        assert_eq!(view.rows.len(), 6);
        assert_eq!(view.rows[0].identity, "build-worker (9002)");
        assert_eq!(view.rows[0].movement, "↑ Rose");
        assert_eq!(view.rows[0].rank, "#3 → #1");
        assert!(view.rows[0].detail.contains("55.0%"));
        assert_eq!(view.rows[1].identity, "cargo (8842)");
        assert_eq!(view.rows[1].movement, "↓ Fell");
        assert_eq!(view.rows[3].identity, "telemetry-agent (9003)");
        assert_eq!(view.rows[3].movement, "+ New");
        assert!(
            view.rows
                .iter()
                .any(|row| row.identity == "gnome-shell (1810)" && row.movement == "- Exited")
        );
    });
}

#[test]
fn history_recording_adds_each_complete_live_sample_once() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        session.act(AppAction::SelectPage(AppPage::AppHistory));
        assert!(session.view_model().leaderboard_evolution.empty);
        session.record_snapshot_history();
        let first = session.view_model().leaderboard_evolution;
        assert!(!first.empty);
        assert_eq!(first.position, "Sample 1/1 · T+00:00");
        assert!(!first.can_previous);
        assert!(!first.can_next);
        assert_eq!(first.rows.len(), 5);
        assert!(first.rows.iter().all(|row| row.movement == "+ New"));
        session.record_snapshot_history();
        let second = session.view_model().leaderboard_evolution;
        assert_eq!(second.position, first.position);
        assert_eq!(second.summary, first.summary);
    });
}

#[test]
fn stepping_metric_selection_and_playback_update_the_history_view() {
    with_language(Language::En, || {
        let mut session = demo_session();
        assert!(session.leaderboard_action(LeaderboardAction::StepPrevious));
        let middle = session.view_model().leaderboard_evolution;
        assert_eq!(middle.position, "Sample 2/3 · T+05:00");
        assert_eq!(middle.summary, "1 rose · 3 fell · 1 new · 1 exited");
        assert!(session.leaderboard_action(LeaderboardAction::StepPrevious));
        let baseline = session.view_model().leaderboard_evolution;
        assert_eq!(baseline.position, "Sample 1/3 · T+00:00");
        assert_eq!(baseline.summary, "0 rose · 0 fell · 5 new · 0 exited");
        assert!(!session.leaderboard_action(LeaderboardAction::StepPrevious));
        assert!(session.leaderboard_action(LeaderboardAction::StepNext));
        assert!(session.leaderboard_action(LeaderboardAction::StepNext));
        assert!(!session.leaderboard_action(LeaderboardAction::StepNext));

        assert!(
            session.leaderboard_action(LeaderboardAction::SelectMetric(LeaderboardMetric::Memory))
        );
        let memory = session.view_model().leaderboard_evolution;
        assert_eq!(memory.metric, LeaderboardMetric::Memory);
        assert_eq!(memory.rows[0].identity, "zed (4201)");
        assert_eq!(memory.rows[0].movement, "= Steady");
        assert_eq!(memory.rows[0].rank, "#1 → #1");
        assert!(
            memory
                .rows
                .iter()
                .any(|row| row.identity == "build-worker (9002)" && row.rank == "#5 → #2")
        );

        assert!(session.leaderboard_action(LeaderboardAction::TogglePlay));
        assert_eq!(
            session.view_model().leaderboard_evolution.position,
            "Sample 1/3 · T+00:00"
        );
        assert!(session.view_model().leaderboard_evolution.playing);
        session.advance_leaderboard_playback(799);
        assert_eq!(
            session.view_model().leaderboard_evolution.position,
            "Sample 1/3 · T+00:00"
        );
        session.advance_leaderboard_playback(1);
        assert_eq!(
            session.view_model().leaderboard_evolution.position,
            "Sample 2/3 · T+05:00"
        );
        session.advance_leaderboard_playback(800);
        let ended = session.view_model().leaderboard_evolution;
        assert_eq!(ended.position, "Sample 3/3 · T+10:00");
        assert!(!ended.playing);
    });
}

#[test]
fn leaderboard_actions_require_the_unobstructed_history_page() {
    let mut session = Session::demo();
    session.seed_demo_leaderboard_evolution();
    assert!(!session.leaderboard_action(LeaderboardAction::StepPrevious));
    session.act(AppAction::SelectPage(AppPage::AppHistory));
    assert!(session.leaderboard_action(LeaderboardAction::StepPrevious));
    session.local_bar = LocalBar::Settings;
    let before = session.view_model().leaderboard_evolution;
    assert!(!session.leaderboard_action(LeaderboardAction::StepNext));
    assert_eq!(session.view_model().leaderboard_evolution, before);
}

#[derive(Default)]
struct MountState {
    ids: HashMap<NodeId, (String, bool)>,
    disabled: HashMap<NodeId, bool>,
    texts: HashMap<NodeId, String>,
}

fn flush_mount(core: &mut Core<ApproxTextEngine>, state: &mut MountState) {
    for _ in 0..16 {
        let Some(batch) = core.commit() else {
            return;
        };
        for item in batch.items {
            match item {
                MountItem::ViewProps { id, props } => {
                    if let Some(name) = props.test_id {
                        state
                            .ids
                            .insert(id, (name.to_string(), props.accessibility.state.selected));
                    } else {
                        state.ids.remove(&id);
                    }
                    state
                        .disabled
                        .insert(id, props.accessibility.state.disabled);
                }
                MountItem::Text { id, text, .. } => {
                    state.texts.insert(id, text.text.clone());
                }
                MountItem::Delete { id } => {
                    state.ids.remove(&id);
                    state.disabled.remove(&id);
                    state.texts.remove(&id);
                }
                _ => {}
            }
        }
    }
    panic!("mounted leaderboard panel did not settle");
}

fn id_of(state: &MountState, name: &str) -> NodeId {
    state
        .ids
        .iter()
        .find_map(|(id, (key, _))| (key == name).then_some(*id))
        .unwrap_or_else(|| panic!("missing {name}: {:?}", state.ids))
}

fn disabled(state: &MountState, name: &str) -> bool {
    state.disabled[&id_of(state, name)]
}

fn has_text(state: &MountState, needle: &str) -> bool {
    state.texts.values().any(|text| text.contains(needle))
}

fn press(core: &mut Core<ApproxTextEngine>, state: &mut MountState, name: &str) {
    let id = id_of(state, name);
    assert!(core.component_event(
        id,
        EventKind::Press,
        &EventPayload::Press(PressEvent::default())
    ));
    flush_mount(core, state);
}

#[component]
fn LeaderboardFixture() -> impl IntoElement {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::AppHistory));
    session.seed_demo_leaderboard_evolution();
    let session = Rc::new(RefCell::new(session));
    let state = signal(Rc::new(session.borrow().view_model()));
    let model = computed(move || state.with(|vm| vm.leaderboard_evolution.clone()));
    let dispatch_session = session;
    leaderboard_panel(model, move |action| {
        let changed = dispatch_session.borrow_mut().leaderboard_action(action);
        if changed {
            let vm = dispatch_session.borrow().view_model();
            state.set(Rc::new(vm));
        }
    })
}

#[test]
fn mounted_leaderboard_panel_steps_switches_metric_and_toggles_playback() {
    with_language(Language::En, || {
        let mut core = Core::new(ApproxTextEngine, size(px(900.0), px(520.0)));
        core.set_components(nsh_base::registry());
        core.mount_root(&Root::of::<LeaderboardFixture>());
        let mut state = MountState::default();
        flush_mount(&mut core, &mut state);
        assert!(has_text(&state, "Sample 3/3 · T+10:00"));
        assert!(has_text(&state, "1 rose · 3 fell · 1 new · 1 exited"));
        assert!(has_text(&state, "build-worker (9002)"));
        assert!(!disabled(&state, "nsh-leaderboard-previous"));
        assert!(disabled(&state, "nsh-leaderboard-next"));
        press(&mut core, &mut state, "nsh-leaderboard-previous");
        assert!(has_text(&state, "Sample 2/3 · T+05:00"));
        assert!(!disabled(&state, "nsh-leaderboard-next"));
        press(&mut core, &mut state, "nsh-leaderboard-next");
        assert!(has_text(&state, "Sample 3/3 · T+10:00"));
        press(&mut core, &mut state, "nsh-leaderboard-metric-memory");
        assert!(has_text(&state, "zed (4201)"));
        assert!(has_text(&state, "#5 → #2"));
        press(&mut core, &mut state, "nsh-leaderboard-toggle");
        assert!(has_text(&state, "Sample 1/3 · T+00:00"));
        assert!(has_text(&state, "Pause"));
        press(&mut core, &mut state, "nsh-leaderboard-toggle");
        assert!(has_text(&state, "Play"));

        let panel = id_of(&state, "nsh-leaderboard-evolution");
        let frame = core.measure(panel).expect("panel bounds").frame;
        assert!(frame.size.width.0 <= 900.01);
        assert!(frame.size.height.0 <= 520.01);
    });
}
