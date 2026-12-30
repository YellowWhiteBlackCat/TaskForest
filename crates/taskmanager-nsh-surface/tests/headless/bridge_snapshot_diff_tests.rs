// test-intent: behavior
//! Snapshot differential recording, selector behavior and mounted panel
//! interaction over the shared History surface.

use super::*;
use crate::ui::snapshot_diff::snapshot_diff_panel;
use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use taskforest_core::core::time::LocalTimeRulesObservation;
use taskmanager_app_host::NativeAppHost;
use taskmanager_application::i18n::{Language, t, with_language};
use taskmanager_application::snapshot_diff_export::{
    SnapshotDiffExportSession, SnapshotDiffExportTarget,
};
use taskmanager_application::trace_export::{TraceExportSession, TraceExportTarget};
use taskmanager_application::{AppAction, AppPage};

fn demo_session() -> Session {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::AppHistory));
    session.seed_demo_snapshot_diff();
    session
}

fn scratch_directory(label: &str) -> std::path::PathBuf {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tmp/test-scratch");
    std::fs::create_dir_all(&root).expect("test scratch");
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let path = root.join(format!("taskforest-{label}-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&path).expect("unique test scratch");
    path
}

#[test]
fn demo_seed_projects_two_snapshots_with_resource_and_process_deltas() {
    with_language(Language::En, || {
        let session = demo_session();
        let view = session.view_model().snapshot_diff;
        assert!(!view.empty);
        assert_eq!(view.base_label, "Base: T+00:00");
        assert_eq!(view.target_label, "Target: T+05:00");
        assert!(!view.can_step_base_previous);
        assert!(view.can_step_base_next);
        assert!(view.can_step_target_previous);
        assert!(!view.can_step_target_next);
        assert!(view.can_swap);
        assert!(view.resources.len() >= 6);
        assert_eq!(view.resources[0].label, "CPU usage");
        assert!(view.resources[0].transition.contains("18.5%"));
        assert!(view.resources[0].transition.contains("27.5%"));
        assert_eq!(view.resources[0].delta, "+9.0%");
        assert!(
            view.resources[1].delta.contains("+1.0 GiB")
                || view.resources[1].delta.contains("+1 GiB")
        );
        assert_eq!(view.resources[2].label, "Swap");
        assert!(view.resources[2].transition.contains("620.0 MiB"));
        assert!(view.resources[3].transition.contains("12 → 13"));
        assert_eq!(view.resources[5].label, "Health score");
        assert_eq!(view.process_summary, "Added 2 · Removed 1 · Changed 1");
        assert_eq!(view.processes.len(), 4);
        assert!(
            view.processes
                .iter()
                .any(|row| row.identity.contains("build-worker"))
        );
        assert!(
            view.processes
                .iter()
                .any(|row| row.identity.contains("telemetry-agent"))
        );
        assert!(
            view.processes
                .iter()
                .any(|row| row.identity.contains("kworker/u64:2"))
        );
        assert!(
            view.processes
                .iter()
                .any(|row| row.identity.contains("cargo"))
        );
    });
}

#[test]
fn live_recording_adds_each_observed_timestamp_once() {
    with_language(Language::En, || {
        let mut session = Session::demo();
        assert!(session.view_model().snapshot_diff.empty);
        session.record_snapshot_history();
        let first = session.view_model().snapshot_diff;
        assert!(!first.empty);
        assert_eq!(first.base_label, "Base: T+00:00");
        assert_eq!(first.target_label, "Target: T+00:00");
        assert!(!first.can_swap);
        assert!(!first.can_step_base_next);
        session.record_snapshot_history();
        let second = session.view_model().snapshot_diff;
        assert_eq!(second.base_label, first.base_label);
        assert_eq!(second.target_label, first.target_label);
        assert_eq!(second.process_summary, first.process_summary);
    });
}

#[test]
fn stepping_and_swapping_only_mutate_the_history_snapshot_selection() {
    with_language(Language::En, || {
        let mut session = demo_session();
        assert!(!session.snapshot_diff_action(SnapshotDiffAction::StepBasePrevious));
        assert!(session.snapshot_diff_action(SnapshotDiffAction::StepBaseNext));
        let stepped = session.view_model().snapshot_diff;
        assert_eq!(stepped.base_label, "Base: T+05:00");
        assert!(!stepped.can_swap);
        assert!(!session.snapshot_diff_action(SnapshotDiffAction::Swap));
        assert!(session.snapshot_diff_action(SnapshotDiffAction::StepBasePrevious));
        assert!(session.snapshot_diff_action(SnapshotDiffAction::Swap));
        let swapped = session.view_model().snapshot_diff;
        assert_eq!(swapped.base_label, "Base: T+05:00");
        assert_eq!(swapped.target_label, "Target: T+00:00");
        assert_eq!(swapped.process_summary, "Added 1 · Removed 2 · Changed 1");
        assert!(swapped.resources[0].transition.contains("27.5%"));
        assert_eq!(swapped.resources[0].delta, "-9.0%");
    });
}

#[test]
fn snapshot_diff_actions_reject_other_pages_and_modal_state() {
    let mut session = Session::demo();
    session.seed_demo_snapshot_diff();
    assert!(!session.snapshot_diff_action(SnapshotDiffAction::Swap));
    session.act(AppAction::SelectPage(AppPage::AppHistory));
    assert!(session.snapshot_diff_action(SnapshotDiffAction::Swap));
    session.local_bar = LocalBar::Settings;
    let before = session.view_model().snapshot_diff;
    assert!(!session.snapshot_diff_action(SnapshotDiffAction::Swap));
    assert_eq!(session.view_model().snapshot_diff, before);
}

#[test]
fn trace_export_without_session_records_typed_unavailable_notice() {
    with_language(Language::En, || {
        let mut session = demo_session();
        assert!(!session.view_model().snapshot_diff.can_export_trace);
        assert!(!session.snapshot_diff_action(SnapshotDiffAction::ExportTrace));
        assert_eq!(
            session
                .view_model()
                .snapshot_diff
                .trace_export_notice
                .as_deref(),
            Some(t("snapshot_diff.trace_export_unavailable"))
        );
        session.drain_trace_export();
        assert_eq!(
            session
                .view_model()
                .snapshot_diff
                .trace_export_notice
                .as_deref(),
            Some(t("snapshot_diff.trace_export_unavailable"))
        );
    });
}

#[test]
fn trace_export_runs_through_the_worker_and_folds_its_completion() {
    with_language(Language::En, || {
        let mut session = demo_session();
        let host = NativeAppHost::from_paths(
            std::path::PathBuf::from("unused-config"),
            std::path::PathBuf::from("unused-history"),
            LocalTimeRulesObservation::unsupported(0),
        );
        let client = host.trace_export_client().expect("trace export client");
        session.trace_export.session = Some(TraceExportSession::new(client));
        let directory = scratch_directory("trace-ui");
        let destination = directory.join("history-trace.json");
        assert!(session.view_model().snapshot_diff.can_export_trace);
        assert!(session.submit_trace_export_to(TraceExportTarget::file_path(&destination)));

        let queued = session.view_model().snapshot_diff;
        assert_eq!(
            queued.trace_export_notice.as_deref(),
            Some(t("snapshot_diff.trace_export_queued"))
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            session.drain_trace_export();
            let notice = session
                .view_model()
                .snapshot_diff
                .trace_export_notice
                .clone();
            if notice
                .as_deref()
                .is_some_and(|line| line.starts_with("Trace exported:"))
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "trace export did not complete: {notice:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let content = std::fs::read_to_string(&destination).expect("trace file written");
        let json: serde_json::Value = serde_json::from_str(&content).expect("trace json");
        assert_eq!(json["otherData"]["schema"], "taskforest.trace.v1");
        assert_eq!(
            session.view_model().snapshot_diff.trace_export_notice,
            Some(format!("Trace exported: {}", destination.display()))
        );
        assert!(session.view_model().snapshot_diff.can_export_trace);
        let _ = std::fs::remove_dir_all(&directory);
    });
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
    panic!("mounted snapshot diff did not settle");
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

fn press(core: &mut Core<ApproxTextEngine>, state: &mut MountState, name: &str) {
    let id = id_of(state, name);
    assert!(core.component_event(
        id,
        EventKind::Press,
        &EventPayload::Press(PressEvent::default())
    ));
    flush_mount(core, state);
}

fn has_text(state: &MountState, needle: &str) -> bool {
    state.texts.values().any(|text| text.contains(needle))
}

#[component]
fn SnapshotDiffFixture() -> impl IntoElement {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::AppHistory));
    session.seed_demo_snapshot_diff();
    let session = Rc::new(RefCell::new(session));
    let state = signal(Rc::new(session.borrow().view_model()));
    let model = computed(move || state.with(|vm| vm.snapshot_diff.clone()));
    let dispatch_session = session;
    snapshot_diff_panel(model, move |action| {
        let changed = dispatch_session.borrow_mut().snapshot_diff_action(action);
        if changed {
            let vm = dispatch_session.borrow().view_model();
            state.set(Rc::new(vm));
        }
    })
}

#[test]
fn mounted_snapshot_diff_panel_steps_swaps_and_keeps_controls_bounded() {
    with_language(Language::En, || {
        let mut core = Core::new(ApproxTextEngine, size(px(900.0), px(420.0)));
        core.set_components(nsh_base::registry());
        core.mount_root(&Root::of::<SnapshotDiffFixture>());
        let mut state = MountState::default();
        flush_mount(&mut core, &mut state);
        assert!(has_text(&state, "Base: T+00:00"));
        assert!(has_text(&state, "Target: T+05:00"));
        assert!(has_text(&state, "Added 2 · Removed 1 · Changed 1"));
        assert!(disabled(&state, "nsh-snapshot-diff-base-previous"));
        assert!(!disabled(&state, "nsh-snapshot-diff-base-next"));
        assert!(!disabled(&state, "nsh-snapshot-diff-target-previous"));
        assert!(disabled(&state, "nsh-snapshot-diff-target-next"));
        assert!(!disabled(&state, "nsh-snapshot-diff-swap"));
        assert!(disabled(&state, "nsh-snapshot-diff-export-trace"));

        press(&mut core, &mut state, "nsh-snapshot-diff-target-previous");
        assert!(has_text(&state, "Target: T+00:00"));
        assert!(disabled(&state, "nsh-snapshot-diff-swap"));
        assert!(has_text(&state, "Added 0 · Removed 0 · Changed 0"));

        press(&mut core, &mut state, "nsh-snapshot-diff-target-next");
        assert!(has_text(&state, "Target: T+05:00"));
        assert!(!disabled(&state, "nsh-snapshot-diff-swap"));
        press(&mut core, &mut state, "nsh-snapshot-diff-swap");
        assert!(has_text(&state, "Base: T+05:00"));
        assert!(has_text(&state, "Target: T+00:00"));
        assert!(has_text(&state, "Added 1 · Removed 2 · Changed 1"));
        assert!(has_text(&state, "-9.0%"));

        let panel = id_of(&state, "nsh-snapshot-diff");
        let frame = core.measure(panel).expect("panel bounds").frame;
        assert!(frame.size.width.0 <= 900.01);
        // The panel grows with real diff rows and lives inside the App
        // History page's vertical scroll; horizontal bounds stay protected.
        assert!(frame.size.height.0 > 0.0);
    });
}

#[test]
fn diff_export_uses_the_worker_and_folds_its_completion() {
    with_language(Language::En, || {
        let mut session = demo_session();
        let host = NativeAppHost::from_paths(
            std::path::PathBuf::from("unused-config"),
            std::path::PathBuf::from("unused-history"),
            LocalTimeRulesObservation::unsupported(0),
        );
        let client = host
            .snapshot_diff_export_client()
            .expect("diff export client");
        session.snapshot_diff_export.session = Some(SnapshotDiffExportSession::new(client));
        let directory = scratch_directory("diff-ui");
        let destination = directory.join("history-diff.json");
        assert!(session.view_model().snapshot_diff.can_export_diff);
        assert!(
            session
                .submit_snapshot_diff_export_to(SnapshotDiffExportTarget::file_path(&destination,))
        );
        assert_eq!(
            session
                .view_model()
                .snapshot_diff
                .diff_export_notice
                .as_deref(),
            Some(t("snapshot_diff.diff_export_queued"))
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            session.drain_snapshot_diff_export();
            let notice = session
                .view_model()
                .snapshot_diff
                .diff_export_notice
                .clone();
            if notice
                .as_deref()
                .is_some_and(|line| line.starts_with("Snapshot diff exported:"))
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "diff export did not complete: {notice:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let content = std::fs::read_to_string(&destination).expect("diff file written");
        let json: serde_json::Value = serde_json::from_str(&content).expect("diff json");
        assert_eq!(json["schema"], "taskforest.snapshot-diff.v1");
        assert_eq!(json["diff"]["cross_host"], false);
        assert_eq!(json["diff"]["changed_processes"], 1);
        assert!(json["summary"].as_str().is_some());
        let _ = std::fs::remove_dir_all(&directory);
    });
}

#[test]
fn diff_export_without_session_records_typed_unavailable_notice() {
    with_language(Language::En, || {
        let mut session = demo_session();
        assert!(!session.view_model().snapshot_diff.can_export_diff);
        assert!(!session.snapshot_diff_action(SnapshotDiffAction::ExportDiff));
        assert_eq!(
            session
                .view_model()
                .snapshot_diff
                .diff_export_notice
                .as_deref(),
            Some(t("snapshot_diff.diff_export_unavailable"))
        );
    });
}
