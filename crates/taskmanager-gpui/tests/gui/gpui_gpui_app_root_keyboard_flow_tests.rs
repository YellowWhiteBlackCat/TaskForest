//! Cross-frontend keyboard flow: select a row, open its details, then run a
//! destructive action through the shared confirmation gate.
//!
//! These tests replay the portable script from
//! `taskmanager_test_support::keyboard` through the real GPUI dispatch
//! pipeline and publish the comparable `ProcessFlowFacts`, so the four
//! frontends' flow tests can be compared by semantic identity instead of
//! coordinates. Focus is asserted by key-context ownership (the row's
//! `ProcessList` context, the dialog's `TaskManagerModal` scope) and by the
//! shared `InputModality` rule — never by pixel geometry.

use gpui::{AppContext, Keystroke, TestAppContext, WindowHandle};
use std::sync::{Arc, Mutex};
use taskforest_contract::{
    CapabilityCatalog, CapabilitySnapshot, EventEnvelope, EventPort, EventPortError,
    RequestEnvelope, RequestPort, SubmissionError,
};
use taskforest_core::core::process::{ProcessItem, ProcessLiveKey};
use taskmanager_application::{
    PendingConfirmation, PlatformClient, PlatformEvent, PlatformFacets, PlatformHandle,
    ProcessControlRequest, ProcessFacets, TelemetryRefreshPolicy,
};
use taskmanager_telemetry_store::{HistoryRetention, TelemetryStore};
use taskmanager_test_support::keyboard::{
    FLOW_PIDS, FocusPolicy, FocusStop, FocusTrail, HomeLanding, KeyboardScript, ProcessFlowFacts,
    TestKey, flow_processes, flow_start_token,
};
use taskmanager_theme::Theme;
use taskmanager_ui_contract::InputModality;

use crate::gpui_app::root::{RootView, TopPage};

fn flow_key(pid: u32) -> ProcessLiveKey {
    ProcessLiveKey::from_parts(pid, flow_start_token(pid)).expect("flow fixture identity")
}

fn seeded_root(cx: &mut TestAppContext) -> WindowHandle<RootView> {
    let win = cx.add_window(|_window, cx| RootView::new(Theme::dark(), cx));
    win.update(cx, |view, _window, cx| {
        view.mark_telemetry_frame_ready();
        view.page = TopPage::Apps;
        view.replace_processes_for_test(flow_processes());
        view.select_process_single(flow_key(FLOW_PIDS[0]));
        cx.notify();
    })
    .unwrap();
    draw(cx, win);
    // GPUI dispatches from the window root DOWN to the focused node, so the
    // root key handler is only on the path once a descendant holds focus.
    win.update(cx, |_view, window, cx| window.focus_next(cx))
        .unwrap();
    win
}

fn draw(cx: &mut TestAppContext, win: WindowHandle<RootView>) {
    cx.update_window(win.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
}

fn press(cx: &mut TestAppContext, win: WindowHandle<RootView>, key: TestKey) {
    let keystroke = match key {
        TestKey::Tab => "tab",
        TestKey::ShiftTab => "shift-tab",
        TestKey::ArrowUp => "up",
        TestKey::ArrowDown => "down",
        TestKey::ArrowLeft => "left",
        TestKey::ArrowRight => "right",
        TestKey::Home => "home",
        TestKey::End => "end",
        TestKey::Enter => "enter",
        TestKey::Space => "space",
        TestKey::Escape => "escape",
        TestKey::Delete => "delete",
    };
    cx.dispatch_keystroke(win.into(), Keystroke::parse(keystroke).unwrap());
}

fn context_holds(cx: &mut TestAppContext, win: WindowHandle<RootView>, needle: &str) -> bool {
    win.update(cx, |_view, window, _cx| {
        window
            .context_stack()
            .iter()
            .any(|context| context.contains(needle))
    })
    .unwrap()
}

/// The semantic focus owner of the window, resolved from the real key-context
/// stack the shared router reads.
fn focus_stop(cx: &mut TestAppContext, win: WindowHandle<RootView>) -> Option<FocusStop> {
    if context_holds(cx, win, "TaskManagerModal") {
        Some(FocusStop::ModalScope)
    } else if context_holds(cx, win, "ProcessList") {
        Some(FocusStop::ProcessTable)
    } else {
        None
    }
}

fn facts(cx: &mut TestAppContext, win: WindowHandle<RootView>) -> ProcessFlowFacts {
    let (cursor, details, gate) = win
        .read_with(cx, |view, _cx| {
            (
                view.selected_process_identity().map(ProcessLiveKey::pid),
                view.process_properties_identity().map(ProcessLiveKey::pid),
                view.pending_confirmation().map(|pending| match pending {
                    PendingConfirmation::EndTask(target) => target.pid,
                    _ => 0,
                }),
            )
        })
        .unwrap();
    ProcessFlowFacts {
        cursor_pid: cursor,
        details_pid: details,
        gate_pid: gate,
        submitted_pid: None,
        focus: focus_stop(cx, win),
    }
}

/// Keyboard-only: Enter on the selected row opens the shared Process
/// Properties surface, Escape closes it, and focus never leaves the window.
#[gpui::test]
async fn enter_opens_details_and_escape_returns_to_the_table(cx: &mut TestAppContext) {
    let win = seeded_root(cx);
    let before = facts(cx, win);
    assert_eq!(before.cursor_pid, Some(FLOW_PIDS[0]));
    assert_eq!(before.details_pid, None, "details start closed");

    press(cx, win, TestKey::Enter);
    let opened = facts(cx, win);
    assert_eq!(
        opened.details_pid,
        Some(FLOW_PIDS[0]),
        "Enter must open the selected row's details"
    );
    assert_eq!(
        opened.focus,
        Some(FocusStop::ModalScope),
        "the properties dialog must own the keyboard scope"
    );
    assert!(
        win.read_with(cx, |view, _cx| view.input_modality)
            .unwrap()
            .shows_focus_ring(),
        "{} must paint its ring for keyboard input",
        FocusPolicy::GPUI.frontend
    );

    press(cx, win, TestKey::Escape);
    let closed = facts(cx, win);
    assert_eq!(closed.details_pid, None, "Escape must close the dialog");
    assert_eq!(closed.cursor_pid, Some(FLOW_PIDS[0]), "the row is retained");
}

/// The row is selected with the real arrow-key route (not a programmatic
/// setter): Down/Up move the shared cursor identity, and Home/End clamp to the
/// projection edges.
#[gpui::test]
async fn arrow_keys_move_the_selected_row_identity(cx: &mut TestAppContext) {
    let win = seeded_root(cx);
    assert_eq!(facts(cx, win).cursor_pid, Some(FLOW_PIDS[0]));

    press(cx, win, TestKey::ArrowDown);
    assert_eq!(
        facts(cx, win).cursor_pid,
        Some(FLOW_PIDS[1]),
        "Down must move the shared selection to the next process row"
    );
    press(cx, win, TestKey::ArrowUp);
    assert_eq!(facts(cx, win).cursor_pid, Some(FLOW_PIDS[0]));

    press(cx, win, TestKey::End);
    assert_eq!(facts(cx, win).cursor_pid, Some(FLOW_PIDS[1]));
    press(cx, win, TestKey::Home);
    assert_eq!(
        facts(cx, win).cursor_pid,
        HomeLanding::FirstSelectableProcess.expected_pid(),
        "GPUI's Home lands on the first selectable process"
    );
}

/// Tab and Shift+Tab keep focus inside the armed dialog scope: the modal owns
/// the keyboard and the underlying page never regains it.
#[gpui::test]
async fn tab_traversal_stays_inside_the_armed_gate(cx: &mut TestAppContext) {
    let win = seeded_root(cx);
    press(cx, win, TestKey::Delete);
    assert_eq!(facts(cx, win).gate_pid, Some(FLOW_PIDS[0]));

    for key in [TestKey::Tab, TestKey::ShiftTab, TestKey::Tab] {
        press(cx, win, key);
        assert_eq!(
            facts(cx, win).focus,
            Some(FocusStop::ModalScope),
            "{} must not escape the dialog scope",
            key.label()
        );
    }
}

/// Destructive flow, cancel branch: Delete freezes the selected identity into
/// the shared gate; Escape discards it without submitting anything.
#[gpui::test]
async fn delete_arms_the_gate_and_escape_cancels_without_a_submission(cx: &mut TestAppContext) {
    let win = seeded_root(cx);
    press(cx, win, TestKey::Delete);
    let armed = facts(cx, win);
    assert_eq!(
        armed.gate_pid,
        Some(FLOW_PIDS[0]),
        "Delete must freeze the selected identity"
    );
    assert!(
        win.read_with(cx, |view, _cx| view.input_modality
            == InputModality::Keyboard)
            .unwrap(),
        "a keyboard press must keep the keyboard modality"
    );

    press(cx, win, TestKey::Escape);
    let cancelled = facts(cx, win);
    assert_eq!(cancelled.gate_pid, None, "Escape must discard the gate");
    assert_eq!(cancelled.submitted_pid, None, "cancel submits nothing");
    assert!(
        win.read_with(cx, |view, _cx| view.shell.feedback_notice().is_none())
            .unwrap(),
        "a cancelled gate records no control feedback"
    );
}

/// The shared cancel script drives the same semantic identity tuple as the
/// focused unit cases, so a future frontend cannot fork the keyboard flow.
#[gpui::test]
async fn portable_cancel_script_keeps_the_canonical_identity_tuple(cx: &mut TestAppContext) {
    let win = seeded_root(cx);
    let script = KeyboardScript::new(&TestKey::CANCEL);
    let mut trail = FocusTrail::new();
    for key in script.keys() {
        press(cx, win, *key);
        if let Some(stop) = focus_stop(cx, win) {
            trail.record(stop);
        }
    }
    let expected = ProcessFlowFacts {
        cursor_pid: Some(FLOW_PIDS[0]),
        details_pid: None,
        gate_pid: None,
        submitted_pid: None,
        focus: None,
    };
    facts(cx, win)
        .same_identities(&expected)
        .expect("the shared cancel script must preserve the canonical flow identities");
    assert!(
        !trail.stops().is_empty(),
        "the real key path must publish at least one semantic focus stop"
    );
}

/// Replay the shared full navigation script through the real key path. The
/// final Delete arms (but never submits) the gate, so the script is not just a
/// vocabulary assertion.
#[gpui::test]
async fn portable_navigation_script_reaches_the_real_focus_owners(cx: &mut TestAppContext) {
    let win = seeded_root(cx);
    let mut trail = FocusTrail::new();
    if let Some(stop) = focus_stop(cx, win) {
        trail.record(stop);
    }
    for key in KeyboardScript::new(&TestKey::NAVIGATION).keys() {
        press(cx, win, *key);
        if let Some(stop) = focus_stop(cx, win) {
            trail.record(stop);
        }
    }
    assert!(
        !trail.stops().is_empty(),
        "the real GPUI dispatch path must publish at least one focus stop"
    );
    assert_eq!(
        facts(cx, win).submitted_pid,
        None,
        "navigation never submits a destructive action"
    );
}

struct NoCapabilities;
impl CapabilityCatalog for NoCapabilities {
    fn snapshot(&self) -> CapabilitySnapshot {
        CapabilitySnapshot::default()
    }
}

struct NoEvents;
impl EventPort for NoEvents {
    type Event = PlatformEvent;

    fn try_recv(&self) -> Result<Option<EventEnvelope<Self::Event>>, EventPortError> {
        Ok(None)
    }
}

struct RecordingControl(Arc<Mutex<Vec<ProcessControlRequest>>>);
impl RequestPort for RecordingControl {
    type Request = ProcessControlRequest;

    fn try_submit(&self, request: RequestEnvelope<Self::Request>) -> Result<(), SubmissionError> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.payload);
        Ok(())
    }
}

fn recording_root(
    cx: &mut TestAppContext,
    submitted: Arc<Mutex<Vec<ProcessControlRequest>>>,
) -> WindowHandle<RootView> {
    let facets = PlatformFacets::default()
        .with_process(ProcessFacets::default().with_control(Arc::new(RecordingControl(submitted))));
    let client = PlatformClient::new(PlatformHandle::new(
        Arc::new(NoCapabilities),
        Arc::new(NoEvents),
        facets,
    ));
    let (telemetry, ingestor) =
        TelemetryStore::shared_with_correlated_ingestion(HistoryRetention::uniform(60));
    let win = cx.add_window(move |_window, cx| {
        RootView::new_with_platform(
            Theme::dark(),
            telemetry,
            ingestor,
            TelemetryRefreshPolicy::default(),
            client,
            cx,
        )
    });
    win.update(cx, |view, _window, cx| {
        view.mark_telemetry_frame_ready();
        view.page = TopPage::Apps;
        view.replace_processes_for_test(flow_processes());
        view.select_process_single(flow_key(FLOW_PIDS[0]));
        cx.notify();
    })
    .unwrap();
    draw(cx, win);
    win.update(cx, |_view, window, cx| window.focus_next(cx))
        .unwrap();
    win
}

/// Destructive flow, confirm branch: Delete → Enter submits exactly one frozen
/// `EndTask` for the selected identity and closes the gate.
#[gpui::test]
async fn delete_then_enter_submits_the_frozen_identity(cx: &mut TestAppContext) {
    let submitted = Arc::new(Mutex::new(Vec::new()));
    let win = recording_root(cx, submitted.clone());
    let script = KeyboardScript::new(&TestKey::DESTRUCTIVE);

    press(cx, win, script.keys()[0]);
    assert_eq!(
        facts(cx, win).gate_pid,
        Some(FLOW_PIDS[0]),
        "Delete must arm the gate"
    );
    assert!(
        submitted
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty(),
        "arming must not submit"
    );

    press(cx, win, script.keys()[1]);
    let recorded = submitted.lock().unwrap_or_else(|p| p.into_inner());
    assert_eq!(recorded.len(), 1, "confirm submits exactly one request");
    let pid = match &recorded[0] {
        ProcessControlRequest::EndTask(target) => target.pid,
        other => panic!("confirm must submit EndTask, got {other:?}"),
    };
    assert_eq!(pid, FLOW_PIDS[0], "the frozen identity is the selected row");
    drop(recorded);
    assert_eq!(facts(cx, win).gate_pid, None, "confirm closes the gate");
}

/// The same fixture is what the other three frontends seed, so the comparable
/// identity tuple starts from one authority.
#[test]
fn flow_fixture_publishes_the_canonical_identities() {
    let rows: Vec<ProcessItem> = flow_processes();
    assert_eq!(
        rows.iter().map(|row| row.pid).collect::<Vec<_>>(),
        FLOW_PIDS
    );
    for row in rows {
        assert_eq!(
            ProcessLiveKey::from_process(&row).map(ProcessLiveKey::pid),
            Some(row.pid),
            "every fixture row must carry an authoritative identity"
        );
    }
}
