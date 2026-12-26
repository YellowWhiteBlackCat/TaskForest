// test-intent: behavior
//! The public Saved Views entry with an isolated real configuration owner.

use super::*;
use crate::bridge::ColumnPickerAction;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use taskforest_core::config::{
    ProcessViewPresetConfig, export_saved_views_document, import_saved_views_document,
};
use taskmanager_application::{ConfigBootstrap, ConfigCoordinator, ConfigStore};
use taskmanager_shell::SortCol;
use taskmanager_shell::saved_views::{SavedViewImportSummary, export_saved_views_json};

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
        let path = root.join(format!("nsh-saved-views-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).expect("unique test scratch");
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn not_ready() -> (Scratch, ConfigStore, ConfigCoordinator, Session, Config) {
    let scratch = Scratch::new();
    let path = scratch.0.join("config.json");
    let store = ConfigStore::new(&path);
    let before = Config {
        last_page: "services".to_owned(),
        saved_process_views: vec![ProcessViewPresetConfig::new(
            "Existing review".to_owned(),
            "Sleeping".to_owned(),
            "PID".to_owned(),
            true,
            vec!["Swap".to_owned()],
        )],
        ..Config::default()
    };
    store.save(&before).expect("seed isolated storage");
    let owner = ConfigCoordinator::start_path(&path).expect("config worker");
    let mut session = Session::demo();
    session.apply_config_snapshot(Arc::new(before.clone()));
    // NotReady means this client has not observed a publication. It is
    // independent of the scheduling of the already starting real worker.
    session.config = Some(owner.client());
    session.open_saved_views();
    (scratch, store, owner, session, before)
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
fn rejected_save_and_remove_preserve_the_review_export_and_disk() {
    let (_scratch, store, _owner, mut session, before) = not_ready();
    let doc = session.view_model().saved_views.expect("open review");
    let exported = export(&mut session);
    for action in [
        SavedViewsAction::SaveCurrent,
        SavedViewsAction::Remove(doc.rows[0].id),
    ] {
        session.saved_views_action(action);
        let after = session.view_model().saved_views.expect("still open");
        assert_eq!(after.rows, doc.rows);
        assert_eq!(after.selected, doc.selected);
        assert!(after.notice.is_some(), "the review explains the refusal");
        assert_eq!(export(&mut session), exported);
    }
    assert_eq!(store.load().expect("cold storage"), before);
}

#[test]
fn rejected_import_does_not_report_success_or_change_the_portable_collection() {
    let (_scratch, store, _owner, mut session, before) = not_ready();
    let doc = session.view_model().saved_views.expect("open review");
    let text = export_saved_views_json(&[SavedViewPreset::restored(
        "Imported review".to_owned(),
        ProcessStatusFilter::Running,
        SortCol::Cpu,
        false,
        Default::default(),
    )])
    .expect("a valid portable preset");
    import(&mut session, &text);
    let after = session.view_model().saved_views.expect("still open");
    let imported = feedback_text(SavedViewTransferFeedback::Imported(
        SavedViewImportSummary {
            imported: 1,
            renamed: 0,
        },
    ));
    assert_ne!(after.transfer_feedback.as_deref(), Some(imported.as_str()));
    assert_eq!(after.rows, doc.rows);
    assert!(after.notice.is_some(), "the review explains the refusal");
    assert_eq!(store.load().expect("cold storage"), before);
}

#[test]
fn rejected_apply_keeps_the_previous_page_sort_filter_and_review() {
    let (_scratch, store, _owner, mut session, before) = not_ready();
    let model = session.view_model();
    let doc = model.saved_views.expect("open review");
    let sort = session.shell.process_sort;
    let status = session.shell.process_status_filter;
    session.saved_views_action(SavedViewsAction::Apply(doc.rows[0].id));
    let after = session.view_model();
    assert_eq!(after.page, model.page);
    assert_eq!(session.shell.process_sort, sort);
    assert_eq!(session.shell.process_status_filter, status);
    let after = after.saved_views.expect("still open");
    assert_eq!(after.rows, doc.rows);
    assert_eq!(session.config_snapshot.as_ref(), &before);
    assert!(after.notice.is_some(), "the review explains the refusal");
    assert_eq!(store.load().expect("cold storage"), before);
}

fn import(session: &mut Session, text: &str) {
    let Some(SavedViewsHostIntent::Import(lease)) =
        session.saved_views_action(SavedViewsAction::Import)
    else {
        panic!("import handoff");
    };
    session.saved_views_action(SavedViewsAction::ImportText(lease, text.to_owned()));
}

fn export(session: &mut Session) -> String {
    let Some(SavedViewsHostIntent::Export(_, document)) =
        session.saved_views_action(SavedViewsAction::Export)
    else {
        panic!("export handoff");
    };
    document
}

#[test]
fn legacy_json_names_and_absolute_preferences_persist_through_a_cold_restart() {
    let scratch = Scratch::new();
    let path = scratch.0.join("config.json");
    let store = ConfigStore::new(&path);
    let seed = Config {
        last_page: "apps".to_owned(),
        saved_process_views: vec![ProcessViewPresetConfig::new(
            "Legacy review".to_owned(),
            "All".to_owned(),
            "Name".to_owned(),
            false,
            Vec::new(),
        )],
        ..Config::default()
    };
    store.save(&seed).expect("seed disk");
    let owner = ConfigCoordinator::start_path(&path).expect("config worker");
    let mut session = open_ready(&owner);
    session.open_saved_views();
    // The v1 protocol from 0.6.x predates the canonical PSS spelling.
    let old = r#"{"format":"taskmanager.saved-process-views","version":1,"presets":[
        {"name":"Legacy review","filter":"Running","sort":"PSS","sort_asc":true,"hidden_columns":["Swap","PSS"]}
    ]}"#;
    import(&mut session, old);
    commit(&mut session);
    let saved = store.load().expect("actual isolated config");
    assert_eq!(saved.saved_process_views.len(), 2);
    assert_eq!(saved.saved_process_views[1].name, "Legacy review (2)");
    assert_eq!(saved.saved_process_views[1].sort, "MemoryPss");
    assert_eq!(
        saved.saved_process_views[1].hidden_columns,
        ["MemoryPss", "Swap"]
    );
    assert_eq!(
        import_saved_views_document(&export(&mut session)).expect("portable export"),
        saved.saved_process_views,
        "v1 export excludes all three built-in suggestions"
    );

    drop(session);
    drop(owner);
    let owner = ConfigCoordinator::start_path(&path).expect("fresh config worker");
    let mut restored = open_ready(&owner);
    restored.set_search("zed");
    restored.finish_search();
    restored.focus_demo_leaf(4201);
    assert_eq!(restored.view_model().selected_pid, Some(4201));
    restored.open_saved_views();
    let initial = restored.view_model().saved_views.expect("restored review");
    assert_eq!(initial.rows.len(), 5);
    assert_eq!(initial.selected, Some(initial.rows[0].id));
    restored.saved_views_action(initial.action_for_shortcut("down").expect("next preset"));
    let focused = restored.view_model().saved_views.expect("review focus");
    assert_eq!(focused.selected, Some(initial.rows[1].id));
    assert_eq!(focused.rows[1].title, "Legacy review (2)");
    restored.saved_views_action(
        focused
            .action_for_shortcut("enter")
            .expect("explicit apply"),
    );
    assert_eq!(
        restored.shell.process_sort,
        (SortCol::Name, SortDir::Asc),
        "the still-hidden PSS falls back on the first frame, not at config drain"
    );
    commit(&mut restored);
    let after = restored.view_model();
    assert_eq!(after.search_query, "zed");
    assert!(after.saved_views.is_none());
    assert_eq!(after.selected_pid, None);
    assert!(
        after.process_menu.is_none(),
        "a preset never transfers an old process lease"
    );
    assert_eq!(
        restored.shell.process_status_filter,
        ProcessStatusFilter::Running
    );
    assert_eq!(restored.shell.process_sort, (SortCol::Name, SortDir::Asc));
    assert!(
        restored
            .columns()
            .iter()
            .all(|column| !["Swap", "MemoryPss"].contains(&column.token))
    );
    let config = store.load().expect("saved view's applied axes");
    assert_eq!(config.saved_process_views, saved.saved_process_views);
    assert_eq!(config.process_hidden_columns, ["MemoryPss", "Swap"]);
    assert!(config.process_hidden_columns_configured);
    assert_eq!(config.process_sort_col, "MemoryPss");
    assert!(config.process_sort_asc);
    restored.open_columns();
    restored.column_picker_action(ColumnPickerAction::SetVisible {
        token: "MemoryPss",
        visible: true,
    });
    commit(&mut restored);
    assert_eq!(
        restored.shell.process_sort,
        (SortCol::Pss, SortDir::Asc),
        "showing the column again restores the literal imported sort preference"
    );
}

#[test]
fn a_mixed_invalid_document_is_rejected_whole_without_replacing_a_valid_view() {
    let mut session = Session::demo();
    session.open_saved_views();
    session.saved_views_action(SavedViewsAction::SaveCurrent);
    let before = session.view_model().saved_views.expect("review");
    let good = ProcessViewPresetConfig::new(
        "Good".to_owned(),
        "All".to_owned(),
        "PID".to_owned(),
        false,
        Vec::new(),
    );
    for invalid in [
        ProcessViewPresetConfig {
            sort: "unknown sorting".to_owned(),
            ..good.clone()
        },
        ProcessViewPresetConfig {
            filter: "unsupported filter".to_owned(),
            ..good.clone()
        },
        ProcessViewPresetConfig {
            hidden_columns: vec!["Name".to_owned()],
            ..good.clone()
        },
        ProcessViewPresetConfig {
            hidden_columns: vec!["PSS".to_owned(), "MemoryPss".to_owned()],
            ..good.clone()
        },
    ] {
        let text = export_saved_views_document(&[good.clone(), invalid]).expect("transport shape");
        import(&mut session, &text);
        let after = session.view_model().saved_views.expect("review");
        assert_eq!(
            after.transfer_feedback,
            Some(feedback_text(SavedViewTransferFeedback::ImportInvalid))
        );
        assert_eq!(after.rows, before.rows);
        assert_eq!(after.selected, before.selected);
    }
    assert_eq!(
        import_saved_views_document(&export(&mut session))
            .expect("original export")
            .len(),
        1
    );
}

#[test]
fn late_clipboard_replies_cannot_import_or_claim_an_export_in_a_new_review() {
    let mut session = Session::demo();
    session.open_saved_views();
    let Some(SavedViewsHostIntent::Import(stale_import)) =
        session.saved_views_action(SavedViewsAction::Import)
    else {
        panic!("old clipboard request");
    };
    session.open_settings();
    session.open_saved_views();
    let Some(SavedViewsHostIntent::Import(current)) =
        session.saved_views_action(SavedViewsAction::Import)
    else {
        panic!("current clipboard request");
    };
    let portable = export_saved_views_document(&[ProcessViewPresetConfig::new(
        "Ignored".to_owned(),
        "All".to_owned(),
        "PID".to_owned(),
        true,
        Vec::new(),
    )])
    .expect("valid old reply");
    session.finish_saved_views_import(stale_import, Some(&portable));
    let doc = session.view_model().saved_views.expect("review");
    assert!(doc.awaiting_import());
    assert_eq!(doc.rows.len(), 3);
    session.finish_saved_views_import(current, Some("  "));
    let doc = session.view_model().saved_views.expect("review");
    assert!(!doc.awaiting_import());
    assert_eq!(
        doc.transfer_feedback,
        Some(feedback_text(SavedViewTransferFeedback::ClipboardEmpty))
    );

    let Some(SavedViewsHostIntent::Export(stale_export, _)) =
        session.saved_views_action(SavedViewsAction::Export)
    else {
        panic!("old outgoing clipboard request");
    };
    let Some(SavedViewsHostIntent::Export(current, _)) =
        session.saved_views_action(SavedViewsAction::Export)
    else {
        panic!("current outgoing clipboard request");
    };
    session.finish_saved_views_export(stale_export, SavedViewsCopyOutcome::Written);
    assert!(
        session
            .view_model()
            .saved_views
            .expect("review")
            .transfer_feedback
            .is_none()
    );
    session.finish_saved_views_export(current, SavedViewsCopyOutcome::Requested);
    let doc = session.view_model().saved_views.expect("review");
    assert_eq!(
        doc.transfer_feedback.as_deref(),
        Some(t("about.copy_requested"))
    );
    session.finish_saved_views_export(current, SavedViewsCopyOutcome::Written);
    assert_eq!(
        session
            .view_model()
            .saved_views
            .expect("review")
            .transfer_feedback,
        doc.transfer_feedback
    );
}

#[test]
fn a_queued_import_lost_to_disk_failure_restores_the_review_and_removes_success() {
    let scratch = Scratch::new();
    let parent = scratch.0.join("blocked");
    let path = parent.join("config.json");
    let owner = ConfigCoordinator::start_path(&path).expect("config worker");
    let mut session = open_ready(&owner);
    fs::write(&parent, b"not a directory").expect("block only the temp target");
    session.open_saved_views();
    let before = session.view_model().saved_views.expect("review");
    let portable = export_saved_views_document(&[ProcessViewPresetConfig::new(
        "Transient".to_owned(),
        "All".to_owned(),
        "PID".to_owned(),
        false,
        Vec::new(),
    )])
    .expect("valid document");
    import(&mut session, &portable);
    assert_eq!(
        session
            .view_model()
            .saved_views
            .expect("optimistic review")
            .rows
            .len(),
        4
    );
    commit(&mut session);
    let after = session.view_model().saved_views.expect("canonical review");
    assert_eq!(after.rows, before.rows);
    assert_eq!(after.selected, before.selected);
    assert!(after.transfer_feedback.is_none());
    assert_eq!(
        after.notice,
        Some(t("settings.config_not_saved").replace("{kind}", "create_directory"))
    );
    assert!(session.config_snapshot.saved_process_views.is_empty());
    assert_eq!(
        fs::read(&parent).expect("untouched blocker"),
        b"not a directory"
    );
}
