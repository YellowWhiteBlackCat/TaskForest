// test-intent: behavior
//! Exercise the real config coordinator and both sorting entry points, over a
//! disposable repository path. No platform runtime or user config is opened.

use super::*;
use crate::bridge::SavedViewsAction;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use taskforest_core::config::{ColumnWidthConfig, ProcessViewPresetConfig};
use taskmanager_ui_contract::COLUMN_WIDTH_MAX;

use crate::bridge::ColumnPickerAction;
use crate::bridge::columns::ColumnMove;
use taskmanager_application::i18n::t;
use taskmanager_application::{
    AppAction, ConfigBootstrap, ConfigCoordinator, ConfigDrain, ConfigStore, ConfigStoreErrorKind,
    ConfigSubmitError,
};
use taskmanager_shell::{FeedbackSource, ProcessStatusFilter};

const WAIT: Duration = Duration::from_secs(3);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tmp/test-scratch");
        fs::create_dir_all(&root).expect("test scratch");
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = root.join(format!("nsh-process-sort-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).expect("unique test scratch");
        Self(path)
    }

    fn config(&self) -> PathBuf {
        self.0.join("config.json")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(path: &Path) -> (ConfigCoordinator, Session) {
    let owner = ConfigCoordinator::start_path(path).expect("config worker");
    let mut client = owner.client();
    let ConfigBootstrap::Published(publication) = client.wait_for_initial(WAIT) else {
        panic!("temporary config didn't load");
    };
    let mut session = Session::demo();
    session.apply_config_snapshot(publication.snapshot().clone());
    session.config = Some(client);
    (owner, session)
}

fn commit(session: &mut Session) {
    session
        .config
        .as_ref()
        .expect("test client")
        .synchronize(WAIT)
        .expect("accepted config synchronized");
    session.drain_config();
}

fn check_sort(config: &Config, sort: (SortCol, SortDir)) {
    assert_eq!(config.process_sort_col, sort_token(sort.0));
    assert_eq!(config.process_sort_asc, sort.1 == SortDir::Asc);
}

#[test]
fn persisted_sort_tracks_desktop_header_and_terminal_keys_through_restart() {
    let scratch = Scratch::new();
    let path = scratch.config();
    let store = ConfigStore::new(&path);
    store
        .save(&Config {
            last_page: "apps".to_owned(),
            process_sort_col: "PID".to_owned(),
            process_sort_asc: true,
            ..Config::default()
        })
        .expect("seed");
    let (owner, mut session) = open(&path);
    assert_eq!(session.shell.process_sort, (SortCol::Pid, SortDir::Asc));
    assert_eq!(session.view_model().selected_pid, None);
    assert_eq!(
        session
            .view_model()
            .rows
            .iter()
            .find(|row| row.anchor.is_some())
            .map(|row| row.pid),
        Some(1),
        "the restored sort orders the actual process tree leaves"
    );
    session.sort_by_column(SortCol::Name);
    commit(&mut session);
    assert_eq!(session.shell.process_sort, (SortCol::Name, SortDir::Asc));
    check_sort(
        &store.load().expect("header persisted"),
        (SortCol::Name, SortDir::Asc),
    );

    let header = session.columns();
    let current = header
        .iter()
        .position(|column| column.token == "Name")
        .expect("Name");
    let next = sort_from_token(header[current + 1].token).expect("next painted sort column");
    session.handle_key("s", false, false, false, false);
    commit(&mut session);
    assert_eq!(session.shell.process_sort, (next, SortDir::Asc));
    check_sort(
        &store.load().expect("keyboard column persisted"),
        (next, SortDir::Asc),
    );
    session.handle_key("S", false, false, true, false);
    commit(&mut session);
    assert_eq!(session.shell.process_sort, (next, SortDir::Desc));
    check_sort(
        &store.load().expect("keyboard direction persisted"),
        (next, SortDir::Desc),
    );

    drop(session);
    drop(owner);
    let (_owner, reopened) = open(&path);
    assert_eq!(reopened.shell.process_sort, (next, SortDir::Desc));
    assert_eq!(reopened.view_model().selected_pid, None);
}

#[test]
fn two_header_clicks_before_draining_persist_the_return_without_overwriting_another_client() {
    let scratch = Scratch::new();
    let path = scratch.config();
    let store = ConfigStore::new(&path);
    let original = Config {
        last_page: "apps".to_owned(),
        process_sort_col: "PID".to_owned(),
        process_sort_asc: true,
        ..Config::default()
    };
    store.save(&original).expect("seed");
    let (owner, mut session) = open(&path);
    let mut other = owner.client();
    assert!(matches!(
        other.wait_for_initial(WAIT),
        ConfigBootstrap::Published(_)
    ));
    session.sort_by_column(SortCol::Pid);
    assert_eq!(session.shell.process_sort, (SortCol::Pid, SortDir::Desc));
    assert!(!session.config_snapshot.process_sort_asc);
    let gray_zero_values = !original.gray_zero_values;
    other
        .try_submit(Config {
            gray_zero_values,
            ..original.clone()
        })
        .expect("queue independent edit");
    // No config drain between the clicks: the client's observation is still
    // the original ascending pair, even if the worker already saved B.
    session.sort_by_column(SortCol::Pid);
    assert!(session.config_snapshot.process_sort_asc);
    commit(&mut session);
    let saved = store.load().expect("durable settings");
    assert_eq!(saved.gray_zero_values, gray_zero_values);
    check_sort(&saved, (SortCol::Pid, SortDir::Asc));
    assert_eq!(session.shell.process_sort, (SortCol::Pid, SortDir::Asc));

    drop(other);
    drop(session);
    drop(owner);
    let (_owner, reopened) = open(&path);
    assert_eq!(reopened.shell.process_sort, (SortCol::Pid, SortDir::Asc));
    assert_eq!(reopened.config_snapshot.gray_zero_values, gray_zero_values);
}

#[test]
fn applying_one_preset_publishes_columns_sort_and_remembered_page_together() {
    let scratch = Scratch::new();
    let path = scratch.config();
    let store = ConfigStore::new(&path);
    store
        .save(&Config {
            last_page: "services".to_owned(),
            process_sort_col: "PID".to_owned(),
            process_sort_asc: true,
            saved_process_views: vec![ProcessViewPresetConfig::new(
                "Memory review".to_owned(),
                "Running".to_owned(),
                "Memory".to_owned(),
                false,
                vec!["User".to_owned()],
            )],
            ..Config::default()
        })
        .expect("seed");
    let (owner, mut session) = open(&path);
    assert_eq!(session.shell.page(), AppPage::Services);
    let mut observer = owner.client();
    assert!(matches!(
        observer.wait_for_initial(WAIT),
        ConfigBootstrap::Published(_)
    ));
    session.open_saved_views();
    let id = session
        .view_model()
        .saved_views
        .expect("preset list")
        .rows
        .iter()
        .find(|row| row.title == "Memory review")
        .expect("loaded preset")
        .id;
    session.saved_views_action(SavedViewsAction::Apply(id));
    observer.synchronize(WAIT).expect("preset config committed");
    let ConfigDrain::Publications(publications) = observer.drain() else {
        panic!("expected a single config publication");
    };
    assert_eq!(publications.len(), 1);
    let published = publications[0].snapshot();
    check_sort(published, (SortCol::Memory, SortDir::Desc));
    assert_eq!(published.process_hidden_columns, ["User"]);
    assert!(published.process_hidden_columns_configured);
    assert_eq!(published.last_page, "apps");
    assert_eq!(store.load().expect("disk config"), **published);
    assert_eq!(
        session.shell.process_status_filter,
        ProcessStatusFilter::Running
    );
    assert_eq!(session.shell.page(), AppPage::Applications);
    assert!(session.view_model().selected_pid.is_none());
    assert!(session.view_model().saved_views.is_none());

    // A stale apply after closing the inspector can't cause a second write.
    session.saved_views_action(SavedViewsAction::Apply(id));
    observer
        .synchronize(WAIT)
        .expect("no hidden config command");
    assert_eq!(observer.drain(), ConfigDrain::Empty);
}

#[test]
fn unchanged_or_invalid_sort_publications_preserve_the_selected_process() {
    let scratch = Scratch::new();
    let path = scratch.config();
    let initial = Config {
        last_page: "apps".to_owned(),
        process_sort_col: "State".to_owned(),
        process_sort_asc: true,
        ..Config::default()
    };
    ConfigStore::new(&path)
        .save(&initial)
        .expect("seed legacy alias");
    let (owner, mut session) = open(&path);
    assert_eq!(session.shell.process_sort, (SortCol::State, SortDir::Asc));
    session.focus_demo_leaf(4201);
    let menu = session
        .view_model()
        .process_menu
        .expect("explicit process menu");

    let mut other = owner.client();
    assert!(matches!(
        other.wait_for_initial(WAIT),
        ConfigBootstrap::Published(_)
    ));
    let gray_zero_values = !initial.gray_zero_values;
    other
        .try_submit(Config {
            gray_zero_values,
            ..initial.clone()
        })
        .expect("unrelated preference queued");
    other
        .synchronize(WAIT)
        .expect("unrelated config synchronized");
    session.drain_config();
    assert_eq!(session.config_snapshot.gray_zero_values, gray_zero_values);
    assert!(menu.same_selection(&session.view_model().process_menu.expect("same process")));

    for token in ["State", "Status", "never-a-sort-column", ""] {
        session.apply_config_snapshot(Arc::new(Config {
            gray_zero_values: !session.config_snapshot.gray_zero_values,
            process_sort_col: token.to_owned(),
            ..initial.clone()
        }));
        assert_eq!(session.shell.process_sort, (SortCol::State, SortDir::Asc));
        let current = session.view_model().process_menu.expect("same process");
        assert!(menu.same_selection(&current));
    }
    session.apply_config_snapshot(Arc::new(Config {
        process_sort_asc: false,
        ..initial.clone()
    }));
    assert_eq!(session.shell.process_sort, (SortCol::State, SortDir::Desc));
    assert!(
        session.view_model().process_menu.is_none(),
        "changed order releases old focus"
    );

    session.act(AppAction::SelectPage(AppPage::Services));
    session.select_list_row(1);
    let selected = session.view_model().list_cursor;
    assert_eq!(selected, 1);
    // PSS has no persisted hidden preference now; an explicit empty set
    // also guarantees the legacy sort token can take effect.
    session.apply_config_snapshot(Arc::new(Config {
        process_sort_col: "PSS".to_owned(),
        process_hidden_columns: Vec::new(),
        process_hidden_columns_configured: true,
        ..initial
    }));
    assert_eq!(session.shell.process_sort, (SortCol::Pss, SortDir::Asc));
    assert_eq!(session.view_model().list_cursor, selected);
}

#[test]
fn a_flat_sort_publication_or_preset_never_promotes_the_new_first_process() {
    let mut session = Session::focused_flat_demo();
    let old = session.view_model().rows[0].clone();
    assert!(session.view_model().selected_pid.is_some());
    let config = Config {
        last_page: "apps".to_owned(),
        process_sort_col: "PID".to_owned(),
        process_sort_asc: true,
        ..Config::default()
    };
    session.apply_config_snapshot(Arc::new(config));
    assert_ne!(session.view_model().rows[0].pid, old.pid);
    assert!(!session.select_process_row(&old));
    session.request_end_task();
    assert!(session.view_model().overlay.is_none());
    assert!(session.view_model().process_menu.is_none());

    session.focus_demo_leaf(4201);
    session.open_saved_views();
    session.saved_views_action(SavedViewsAction::Apply(3));
    assert_eq!(session.shell.process_sort, (SortCol::Memory, SortDir::Desc));
    assert_eq!(session.process_view(), ProcessView::Flat);
    assert!(session.view_model().selected_pid.is_none());
    session.open_properties();
    assert!(session.view_model().properties.is_none());
}

#[test]
fn a_configuration_edit_not_accepted_by_the_owner_stays_unsaved() {
    let scratch = Scratch::new();
    let path = scratch.config();
    let owner = ConfigCoordinator::start_path(&path).expect("temporary config worker");
    let mut session = Session::demo();
    let before = session.config_snapshot.clone();
    session.config = Some(owner.client()); // This client has not observed a revision.
    session.mutate_config(|config| config.gray_zero_values = !before.gray_zero_values);
    assert_eq!(session.config_snapshot, before);
    let notice = session
        .shell
        .feedback_notice()
        .expect("typed rejection surfaced through the owner");
    assert_eq!(notice.source(), FeedbackSource::Settings);
    assert_eq!(
        notice.text(),
        t("settings.config_not_queued")
            .replace("{error}", &ConfigSubmitError::NotReady.to_string())
    );
    assert!(!path.exists(), "no unaccepted preference reached the file");
}

#[test]
fn the_config_owner_can_reject_a_queued_edit_without_a_saved_state() {
    let scratch = Scratch::new();
    let blocker = scratch.0.join("blocked");
    fs::write(&blocker, b"not a directory").expect("isolated fixture");
    let (_owner, mut session) = open(&blocker.join("config.json"));
    let previous = session.config_snapshot.clone();
    session.mutate_config(|config| config.gray_zero_values = !previous.gray_zero_values);
    assert_ne!(
        session.config_snapshot.gray_zero_values, previous.gray_zero_values,
        "queued is only local"
    );
    commit(&mut session);
    assert_eq!(
        session.config_snapshot.gray_zero_values, previous.gray_zero_values,
        "owner's canonical snapshot"
    );
    let notice = session
        .shell
        .feedback_notice()
        .expect("owner failure surfaced");
    assert_eq!(notice.source(), FeedbackSource::Settings);
    assert_eq!(
        notice.text(),
        t("settings.config_not_saved").replace(
            "{kind}",
            ConfigStoreErrorKind::CreateDirectory.stable_code()
        )
    );
    assert!(blocker.is_file());
}

#[test]
fn stored_column_layout_keeps_old_width_tokens_and_survives_a_non_owner_edit_and_restart() {
    let scratch = Scratch::new();
    let path = scratch.config();
    let store = ConfigStore::new(&path);
    let legacy = Config {
        last_page: "apps".to_owned(),
        process_sort_col: "User".to_owned(),
        process_sort_asc: true,
        process_hidden_columns: vec!["Threads".to_owned()],
        process_hidden_columns_configured: true,
        process_col_widths: [
            ("Name", 201.0),
            ("User", 3.0),
            ("User", 151.0),
            ("User", 199.0),
            ("PID", 6000.0),
        ]
        .into_iter()
        .map(|(column, width)| ColumnWidthConfig {
            column: column.to_owned(),
            width,
        })
        .collect(),
        ..Config::default()
    };
    store.save(&legacy).expect("old config");
    let legacy_json = fs::read_to_string(&path).expect("saved config");
    assert!(!legacy_json.contains("process_column_order"));

    let (owner, mut session) = open(&path);
    let name_width = session.col_width("Name");
    assert_ne!(
        name_width, 201.0,
        "the old Name width cannot escape the fixed policy"
    );
    assert_eq!(
        session.col_width("User"),
        151.0,
        "first legal legacy width wins"
    );
    assert_eq!(session.col_width("PID"), COLUMN_WIDTH_MAX);
    session.open_columns();
    session.column_picker_action(ColumnPickerAction::Move {
        token: "User",
        direction: ColumnMove::Later,
        neighbor: "Threads",
    });
    commit(&mut session);

    let mut non_owner = owner.client();
    let ConfigBootstrap::Published(current) = non_owner.wait_for_initial(WAIT) else {
        panic!("non-owner loaded the same config");
    };
    assert_eq!(
        &current.snapshot().process_column_order[..2],
        ["Threads", "User"]
    );
    // GPUI's config projection does not consume this axis and uses the
    // default for fields it leaves out. Apply that through the real owner
    // from a base that already contains the newly saved order.
    let gray_zero_values = !legacy.gray_zero_values;
    non_owner
        .try_submit(Config {
            process_column_order: Vec::new(),
            gray_zero_values,
            ..(**current.snapshot()).clone()
        })
        .expect("queue a non-owner preference edit");
    commit(&mut session);
    let persisted = store.load().expect("merged config");
    assert_eq!(&persisted.process_column_order[..2], ["Threads", "User"]);
    assert!(persisted.gray_zero_values == gray_zero_values);
    assert_eq!(persisted.process_col_widths, legacy.process_col_widths);
    check_sort(&persisted, (SortCol::User, SortDir::Asc));
    drop(non_owner);
    drop(session);
    drop(owner);

    let (_reopened_owner, mut reopened) = open(&path);
    assert_eq!(reopened.col_width("Name"), name_width);
    assert_eq!(reopened.col_width("User"), 151.0);
    assert!(
        !reopened
            .columns()
            .iter()
            .any(|column| column.token == "Threads")
    );
    reopened.open_columns();
    reopened.column_picker_action(ColumnPickerAction::SetVisible {
        token: "Threads",
        visible: true,
    });
    let columns = reopened.columns();
    let at = |token| {
        columns
            .iter()
            .position(|column| column.token == token)
            .expect("column")
    };
    assert!(at("Threads") < at("User"));
}
