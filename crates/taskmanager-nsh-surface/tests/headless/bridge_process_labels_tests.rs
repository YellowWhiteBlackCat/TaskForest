// test-intent: behavior
//! Per-process custom label editor behavior over the shared bridge and owner
//! configuration seam, including isolated cold-restart persistence.

use super::*;
use crate::bridge::ProcessProperties;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use taskforest_core::config::Config;
use taskforest_core::core::process::custom_label::ProcessCustomLabelConfig;
use taskforest_core::core::process::process_custom_label_for;
use taskmanager_application::{ConfigBootstrap, ConfigCoordinator, ConfigStore};

const WAIT: Duration = Duration::from_secs(3);

fn opened() -> (Session, PropertiesLease) {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.open_properties();
    let lease = session
        .view_model()
        .properties
        .expect("open typed process properties")
        .lease;
    (session, lease)
}

fn properties(session: &Session) -> Arc<ProcessProperties> {
    session
        .view_model()
        .properties
        .expect("open typed process properties")
}

fn row_name(session: &Session, pid: u32) -> String {
    session
        .view_model()
        .rows
        .into_iter()
        .find(|row| row.pid == pid && row.anchor.is_some())
        .expect("process row")
        .name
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
        let path = root.join(format!("nsh-process-label-{}-{nonce}", std::process::id()));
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
fn save_updates_the_visible_row_and_clear_restores_the_original_name() {
    let (mut session, lease) = opened();
    let original = row_name(&session, 4201);
    let before = properties(&session);
    assert_eq!(before.title, "zed");
    assert_eq!(before.custom_label.alias, "");
    assert!(!before.custom_label.has_saved_label);
    assert!(!before.custom_label.can_save);

    assert!(
        session
            .apply_process_label_action(lease, ProcessLabelAction::EditAlias("Work editor".into()))
    );
    assert!(
        session.apply_process_label_action(lease, ProcessLabelAction::EditCategory("Focus".into()))
    );
    assert!(session.apply_process_label_action(lease, ProcessLabelAction::ToggleHighlight));
    let draft = properties(&session);
    assert!(draft.custom_label.can_save);
    assert!(draft.custom_label.can_clear);
    assert!(draft.custom_label.highlight);
    assert_eq!(row_name(&session, 4201), original, "draft stays private");

    assert!(session.apply_process_label_action(lease, ProcessLabelAction::Save));
    let saved = properties(&session);
    assert_eq!(saved.title, "Work editor");
    assert!(saved.custom_label.has_saved_label);
    assert!(saved.custom_label.can_save);
    assert_eq!(saved.custom_label.alias, "Work editor");
    assert_eq!(saved.custom_label.category, "Focus");
    assert!(saved.custom_label.notice.is_none());
    let row = row_name(&session, 4201);
    assert!(row.starts_with("Work editor"), "row shows alias: {row}");
    assert!(row.contains("Focus"), "row shows category: {row}");

    assert!(session.apply_process_label_action(lease, ProcessLabelAction::Clear));
    let cleared = properties(&session);
    assert_eq!(cleared.title, "zed");
    assert!(!cleared.custom_label.has_saved_label);
    assert_eq!(cleared.custom_label.alias, "");
    assert_eq!(cleared.custom_label.category, "");
    assert!(!cleared.custom_label.highlight);
    assert!(!cleared.custom_label.can_clear);
    assert_eq!(row_name(&session, 4201), original);
}

#[test]
fn empty_and_stale_actions_do_not_mutate_labels_or_configuration() {
    let (mut session, lease) = opened();
    let before = session.config_snapshot.clone();
    assert!(session.apply_process_label_action(lease, ProcessLabelAction::Save));
    let rejected = properties(&session);
    assert!(!rejected.custom_label.has_saved_label);
    assert!(
        rejected
            .custom_label
            .notice
            .as_deref()
            .is_some_and(|notice| !notice.is_empty()),
        "empty save explains why it was rejected"
    );
    assert_eq!(*session.config_snapshot, *before);

    assert!(
        session
            .apply_process_label_action(lease, ProcessLabelAction::EditAlias("Temporary".into()))
    );
    session.close_properties();
    assert!(session.view_model().properties.is_none());
    assert!(!session.apply_process_label_action(lease, ProcessLabelAction::Save));
    assert!(
        !session.apply_process_label_action(lease, ProcessLabelAction::EditAlias("Stale".into()))
    );
    assert_eq!(*session.config_snapshot, *before);

    session.open_properties();
    let next = properties(&session).lease;
    assert_ne!(next, lease);
    assert_eq!(properties(&session).custom_label.alias, "");
    assert!(!session.apply_process_label_action(lease, ProcessLabelAction::Save));
    assert!(!session.apply_process_label_action(lease, ProcessLabelAction::Clear));
    assert_eq!(*session.config_snapshot, *before);
}

#[test]
fn overlong_input_is_bounded_by_the_core_limits() {
    let (mut session, lease) = opened();
    let long = "a".repeat(200);
    assert!(session.apply_process_label_action(lease, ProcessLabelAction::EditAlias(long.clone())));
    assert!(session.apply_process_label_action(lease, ProcessLabelAction::EditCategory(long)));
    let view = properties(&session);
    assert_eq!(
        view.custom_label.alias.chars().count(),
        taskforest_core::core::process::MAX_PROCESS_LABEL_ALIAS_CHARS
    );
    assert_eq!(
        view.custom_label.category.chars().count(),
        taskforest_core::core::process::MAX_PROCESS_LABEL_CATEGORY_CHARS
    );
}

#[test]
fn demo_seed_resolves_only_against_the_exact_live_identity() {
    let mut session = Session::demo();
    session.seed_demo_process_label();
    let zed = session
        .shell
        .projection()
        .processes_slice()
        .iter()
        .find(|item| item.pid == 4201)
        .expect("demo process");
    let resolved = process_custom_label_for(zed, &session.config_snapshot.process_custom_labels)
        .expect("seeded label resolves");
    assert_eq!(resolved.alias.as_deref(), Some("Editor"));
    assert_eq!(resolved.category.as_deref(), Some("Work"));
    assert!(resolved.highlight);
    let row = row_name(&session, 4201);
    assert!(row.starts_with("Editor"), "row shows seeded alias: {row}");
    assert!(row.contains("Work"), "row shows seeded category: {row}");

    let mut recycled = zed.clone();
    let mut scalars = *recycled.scalar_observations();
    scalars.start_token =
        taskforest_core::core::metrics::ScalarObservation::available(9_999_999, 1);
    recycled.apply_scalar_observations(scalars);
    assert_eq!(
        process_custom_label_for(&recycled, &session.config_snapshot.process_custom_labels),
        None,
        "a recycled PID never inherits a label"
    );
}

#[test]
fn tree_group_rows_never_inherit_a_process_label() {
    let mut session = Session::demo();
    session.seed_demo_process_label();
    let rows = session.view_model().rows;
    let leaf = rows
        .iter()
        .find(|row| row.pid == 4201 && row.anchor.is_some())
        .expect("tree leaf row");
    assert!(leaf.name.starts_with("Editor"), "leaf row: {}", leaf.name);
    for group in rows.iter().filter(|row| row.anchor.is_none()) {
        assert!(
            !group.name.contains("Editor") && !group.name.contains("★"),
            "group row received a process label: {}",
            group.name
        );
    }
}

#[test]
fn saved_label_persists_through_a_real_cold_restart() {
    let scratch = Scratch::new();
    let path = scratch.0.join("config.json");
    let store = ConfigStore::new(&path);
    store
        .save(&Config {
            last_page: "apps".into(),
            ..Config::default()
        })
        .expect("seed disk");
    let owner = ConfigCoordinator::start_path(&path).expect("config worker");
    let mut session = open_ready(&owner);
    session.focus_demo_leaf(4201);
    session.open_properties();
    let lease = properties(&session).lease;
    assert!(
        session.apply_process_label_action(
            lease,
            ProcessLabelAction::EditAlias("Pinned editor".into())
        )
    );
    assert!(
        session
            .apply_process_label_action(lease, ProcessLabelAction::EditCategory("Review".into()))
    );
    assert!(session.apply_process_label_action(lease, ProcessLabelAction::ToggleHighlight));
    assert!(session.apply_process_label_action(lease, ProcessLabelAction::Save));
    commit(&mut session);
    let saved = store.load().expect("actual isolated config");
    assert_eq!(saved.process_custom_labels.len(), 1);
    let entry = &saved.process_custom_labels[0];
    assert_eq!(entry.alias, "Pinned editor");
    assert_eq!(entry.category, "Review");
    assert!(entry.highlight);
    assert_ne!(entry.pid, 0);
    assert_ne!(entry.start_token, 0);
    let expected = ProcessCustomLabelConfig {
        pid: entry.pid,
        start_token: entry.start_token,
        alias: "Pinned editor".into(),
        category: "Review".into(),
        highlight: true,
    };
    assert_eq!(entry, &expected);
    drop(session);
    drop(owner);

    let reopened = ConfigCoordinator::start_path(&path).expect("cold worker");
    let mut cold = open_ready(&reopened);
    let row = row_name(&cold, 4201);
    assert!(row.starts_with("Pinned editor"), "cold row: {row}");
    assert!(row.contains("Review"), "cold row: {row}");
    cold.focus_demo_leaf(4201);
    cold.open_properties();
    let props = properties(&cold);
    assert_eq!(props.title, "Pinned editor");
    assert_eq!(props.custom_label.alias, "Pinned editor");
    assert_eq!(props.custom_label.category, "Review");
    assert!(props.custom_label.highlight);
    assert!(props.custom_label.has_saved_label);
}
