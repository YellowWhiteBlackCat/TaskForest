// test-intent: behavior
//! Timeline bookmark editor behavior over the shared replay controller and
//! isolated owner configuration persistence.

use super::*;
use crate::ui::history_bookmarks::bookmark_bar;
use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use taskforest_core::config::Config;
use taskforest_core::core::history::HistoryBookmarkConfig;
use taskmanager_application::i18n::{Language, with_language};
use taskmanager_application::{
    AppAction, AppPage, ConfigBootstrap, ConfigCoordinator, ConfigStore,
};

const WAIT: Duration = Duration::from_secs(3);

fn replay_session() -> Session {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    session.seed_demo_performance_replay();
    session
}

fn replay(session: &Session) -> Arc<PerformanceReplayView> {
    session.view_model().performance_replay.clone()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tmp/test-scratch");
        fs::create_dir_all(&root).expect("test scratch");
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = root.join(format!(
            "nsh-history-bookmark-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).expect("unique test scratch");
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open_ready(owner: &ConfigCoordinator) -> Session {
    let mut client = owner.client();
    let ConfigBootstrap::Published(publication) = client.wait_for_initial(WAIT) else {
        panic!("isolated configuration did not initialize");
    };
    let mut session = Session::demo();
    session.apply_config_snapshot(publication.snapshot().clone());
    session.config = Some(client);
    session
}

fn commit(session: &mut Session) {
    session
        .config
        .as_ref()
        .expect("fixture client")
        .synchronize(WAIT)
        .expect("isolated config barrier");
    session.drain_config();
}

#[test]
fn add_at_cursor_uses_the_playhead_timestamp_and_clears_the_draft() {
    let mut session = replay_session();
    let before = replay(&session);
    let timestamp = before.playback.current_ms();
    assert!(!before.bookmark_can_add);
    assert!(
        session.performance_bookmark_action(PerformanceBookmarkAction::EditDraft(
            "  GPU   spike  ".into()
        ))
    );
    let draft = replay(&session);
    assert!(draft.bookmark_can_add);
    assert_eq!(draft.bookmark_draft, "  GPU   spike  ");

    assert!(session.performance_bookmark_action(PerformanceBookmarkAction::AddAtCursor));
    let after = replay(&session);
    assert_eq!(after.bookmark_draft, "");
    assert_eq!(after.bookmarks.len(), 1);
    let row = &after.bookmarks[0];
    assert_eq!(row.timestamp_ms, timestamp);
    assert_eq!(row.label, "GPU spike");
    assert_eq!(row.time_text, "10:00 · GPU spike");
    assert!(row.in_window);
    assert!(row.current);
    assert_eq!(session.config_snapshot.history_timeline_bookmarks.len(), 1);
}

#[test]
fn invalid_empty_label_reports_typed_notice_without_mutating_configuration() {
    let mut session = replay_session();
    let before = session.config_snapshot.clone();
    assert!(
        session.performance_bookmark_action(PerformanceBookmarkAction::EditDraft("   ".into()))
    );
    assert!(!replay(&session).bookmark_can_add);
    assert!(session.performance_bookmark_action(PerformanceBookmarkAction::AddAtCursor));
    let after = replay(&session);
    assert!(after.bookmarks.is_empty());
    assert!(
        after
            .bookmark_notice
            .as_deref()
            .is_some_and(|notice| !notice.is_empty())
    );
    assert_eq!(*session.config_snapshot, *before);
}

#[test]
fn jumping_seeks_within_the_span_and_rejects_outside_timestamps() {
    let mut session = replay_session();
    assert!(
        session.performance_bookmark_action(PerformanceBookmarkAction::EditDraft("Marker".into()))
    );
    let start = replay(&session).playback.start_ms();
    assert!(session.performance_bookmark_action(PerformanceBookmarkAction::AddAtCursor));
    let added_timestamp = replay(&session).bookmarks[0].timestamp_ms;
    assert_eq!(added_timestamp, start + 600_000);
    assert!(session.performance_bookmark_action(PerformanceBookmarkAction::Jump(start)));
    let jumped = replay(&session);
    assert_eq!(jumped.playback.position_ms(), 0);
    assert!(!jumped.bookmarks[0].current);
    assert!(jumped.bookmark_notice.is_none());

    assert!(session.performance_bookmark_action(PerformanceBookmarkAction::Jump(start + 600_000)));
    assert_eq!(replay(&session).playback.position_ms(), 600_000);
    assert!(replay(&session).bookmarks[0].current);

    assert!(session.performance_bookmark_action(PerformanceBookmarkAction::Jump(start - 1)));
    let outside = replay(&session);
    assert!(outside.bookmark_notice.is_some());
    assert_eq!(outside.playback.position_ms(), 600_000);
}

#[test]
fn demo_seed_exposes_sorted_markers_and_remove_deletes_exact_timestamp() {
    let mut session = replay_session();
    session.seed_demo_history_bookmarks();
    let seeded = replay(&session);
    assert_eq!(seeded.bookmarks.len(), 2);
    assert_eq!(seeded.bookmarks[0].label, "Baseline");
    assert_eq!(seeded.bookmarks[1].label, "Thermal spike");
    assert!(seeded.bookmarks[0].time_text.starts_with("10:00"));
    assert!(seeded.bookmarks[1].time_text.starts_with("30:00"));
    let timestamp = seeded.bookmarks[1].timestamp_ms;
    assert!(session.performance_bookmark_action(PerformanceBookmarkAction::Remove(timestamp)));
    let remaining = replay(&session);
    assert_eq!(remaining.bookmarks.len(), 1);
    assert_eq!(remaining.bookmarks[0].label, "Baseline");
    assert!(!session.performance_bookmark_action(PerformanceBookmarkAction::Remove(timestamp)));
}

#[test]
fn bookmark_state_rejects_actions_outside_the_replay_scene() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    let before = session.config_snapshot.clone();
    assert!(
        !session
            .performance_bookmark_action(PerformanceBookmarkAction::EditDraft("Outside".into()))
    );
    assert!(!session.performance_bookmark_action(PerformanceBookmarkAction::AddAtCursor));
    assert_eq!(*session.config_snapshot, *before);
}

#[test]
fn bookmark_persists_through_a_real_cold_restart() {
    let scratch = Scratch::new();
    let path = scratch.0.join("config.json");
    let store = ConfigStore::new(&path);
    store
        .save(&Config {
            last_page: "performance".into(),
            ..Config::default()
        })
        .expect("seed disk");
    let owner = ConfigCoordinator::start_path(&path).expect("config worker");
    let mut session = open_ready(&owner);
    session.seed_demo_performance_replay();
    let timestamp = replay(&session).playback.current_ms();
    assert!(
        session.performance_bookmark_action(PerformanceBookmarkAction::EditDraft(
            "Cold start marker".into()
        ))
    );
    assert!(session.performance_bookmark_action(PerformanceBookmarkAction::AddAtCursor));
    commit(&mut session);
    let saved = store.load().expect("actual isolated config");
    assert_eq!(
        saved.history_timeline_bookmarks,
        vec![HistoryBookmarkConfig {
            timestamp_ms: timestamp,
            label: "Cold start marker".into(),
        }]
    );
    drop(session);
    drop(owner);

    let reopened = ConfigCoordinator::start_path(&path).expect("cold worker");
    let mut cold = open_ready(&reopened);
    cold.seed_demo_performance_replay();
    let view = replay(&cold);
    assert_eq!(view.bookmarks.len(), 1);
    assert_eq!(view.bookmarks[0].label, "Cold start marker");
    assert!(view.bookmarks[0].in_window);
    assert!(view.bookmarks[0].current);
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
    panic!("mounted bookmark bar did not settle");
}

fn id_of(state: &MountState, name: &str) -> NodeId {
    state
        .ids
        .iter()
        .find_map(|(id, (key, _))| (key == name).then_some(*id))
        .unwrap_or_else(|| panic!("missing {name}: {:?}", state.ids))
}

fn selected(state: &MountState, name: &str) -> bool {
    state.ids[&id_of(state, name)].1
}

fn disabled(state: &MountState, name: &str) -> bool {
    state.disabled[&id_of(state, name)]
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
fn BookmarkBarFixture() -> impl IntoElement {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    session.seed_demo_performance_replay();
    session.seed_demo_history_bookmarks();
    let session = Rc::new(RefCell::new(session));
    let state = signal(Rc::new(session.borrow().view_model()));
    let model = computed(move || state.with(|vm| vm.performance_replay.clone()));
    let dispatch_session = session;
    let composing = signal(false);
    bookmark_bar(
        model,
        move |action| {
            let changed = dispatch_session
                .borrow_mut()
                .performance_bookmark_action(action);
            if changed {
                let vm = dispatch_session.borrow().view_model();
                state.set(Rc::new(vm));
            }
        },
        move |editing| composing.set(editing),
    )
}

#[test]
fn mounted_bookmark_bar_edits_adds_jumps_and_removes_markers() {
    with_language(Language::En, || {
        let mut core = Core::new(ApproxTextEngine, size(px(900.0), px(360.0)));
        core.set_components(nsh_base::registry());
        core.mount_root(&Root::of::<BookmarkBarFixture>());
        let mut state = MountState::default();
        flush_mount(&mut core, &mut state);
        assert!(disabled(&state, "nsh-history-bookmark-add"));
        assert!(
            state
                .ids
                .values()
                .any(|(name, _)| name.starts_with("nsh-history-bookmark-jump-"))
        );

        let input = id_of(&state, "nsh-history-bookmark-label");
        core.input_changed(input, "Incident review", 1);
        assert!(core.component_event(
            input,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "Incident review".to_owned(),
                count: 1,
            },
        ));
        flush_mount(&mut core, &mut state);
        assert!(!disabled(&state, "nsh-history-bookmark-add"));
        press(&mut core, &mut state, "nsh-history-bookmark-add");
        assert!(disabled(&state, "nsh-history-bookmark-add"));
        assert!(
            state
                .texts
                .values()
                .any(|text| text.contains("10:00 · Incident review")),
            "{:?}",
            state.texts
        );

        let later = "nsh-history-bookmark-jump-1700001800000";
        assert!(!selected(&state, later));
        press(&mut core, &mut state, later);
        assert!(selected(&state, later));
        let remove = "nsh-history-bookmark-remove-1700001800000";
        press(&mut core, &mut state, remove);
        assert!(
            !state
                .ids
                .values()
                .any(|(name, _)| name == "nsh-history-bookmark-jump-1700001800000")
        );
        assert!(
            state
                .texts
                .values()
                .any(|text| text.contains("10:00 · Incident review"))
        );
    });
}
