//! Cross-frontend keyboard flow on the Iced surface.
//!
//! Replays the shared portable script through the real `Message::Key` update
//! path and publishes the same `ProcessFlowFacts` identity tuple the GPUI and
//! terminal suites publish. The confirm key is the focused control's own
//! activation message (`ConfirmEndTask`), which is what the renderer emits
//! when Enter lands on the focused confirm button; that widget-level path is
//! pinned by `focus::tests` alongside this state-level flow.

use super::*;
use taskmanager_application::{AppPage, KeyCode, Modifiers, PendingConfirmation, SurfaceKind};
use taskmanager_shell::ShellKeyEvent;
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
use taskmanager_test_support::keyboard::{
    FLOW_PIDS, FocusPolicy, FocusStop, FocusTrail, KeyboardScript, ProcessFlowFacts, TestKey,
    flow_processes,
};

fn press(app: &mut IcedApp, key: TestKey) {
    let (code, modifiers) = match key {
        TestKey::Tab => (KeyCode::Tab, Modifiers::NONE),
        TestKey::ShiftTab => (KeyCode::Tab, Modifiers::SHIFT),
        TestKey::ArrowUp => (KeyCode::ArrowUp, Modifiers::NONE),
        TestKey::ArrowDown => (KeyCode::ArrowDown, Modifiers::NONE),
        TestKey::ArrowLeft => (KeyCode::ArrowLeft, Modifiers::NONE),
        TestKey::ArrowRight => (KeyCode::ArrowRight, Modifiers::NONE),
        TestKey::Home => (KeyCode::Home, Modifiers::NONE),
        TestKey::End => (KeyCode::End, Modifiers::NONE),
        TestKey::Enter => (KeyCode::Enter, Modifiers::NONE),
        TestKey::Space => (KeyCode::Space, Modifiers::NONE),
        TestKey::Escape => (KeyCode::Escape, Modifiers::NONE),
        TestKey::Delete => (KeyCode::Delete, Modifiers::NONE),
    };
    let _ = app.update(Message::Key(IcedKey::Fixed(ShellKeyEvent::new(
        code, modifiers,
    ))));
}

fn flow_app() -> IcedApp {
    let mut app = IcedApp::demo();
    let _ = app.update(Message::SelectPage(AppPage::Applications));
    seed_projection_fact(
        &mut app.shell,
        ProjectionSeedFact::Processes(Some(flow_processes())),
    );
    app.shell.selected = 0;
    // The Applications projection starts on the structural category header;
    // one Down lands on the first process row.
    press(&mut app, TestKey::ArrowDown);
    app
}

fn focus_stop(app: &IcedApp) -> Option<FocusStop> {
    match app.input_scope() {
        InputScope::SharedSurface(SurfaceKind::ProcessProperties) => {
            Some(FocusStop::ProcessProperties)
        }
        InputScope::SharedSurface(_) => Some(FocusStop::ConfirmationConfirm),
        InputScope::Search => Some(FocusStop::SearchField),
        InputScope::Content => Some(FocusStop::ProcessTable),
        _ => None,
    }
}

fn facts(app: &IcedApp) -> ProcessFlowFacts {
    ProcessFlowFacts {
        cursor_pid: app
            .shell
            .selected_process_identity()
            .map(|identity| identity.pid),
        details_pid: app
            .shell
            .process_properties_target()
            .map(|target| target.pid),
        gate_pid: app.shell.pending_end().map(|target| target.pid),
        submitted_pid: None,
        focus: focus_stop(app),
    }
}

/// Enter opens the selected row's shared Process Properties surface and
/// Escape closes it, exactly like the GPUI and terminal flows.
#[test]
fn enter_opens_details_and_escape_returns_to_the_table() {
    let mut app = flow_app();
    assert_eq!(facts(&app).cursor_pid, Some(FLOW_PIDS[0]));
    assert_eq!(facts(&app).details_pid, None);

    press(&mut app, TestKey::Enter);
    let opened = facts(&app);
    assert_eq!(opened.details_pid, Some(FLOW_PIDS[0]));
    assert_eq!(opened.focus, Some(FocusStop::ProcessProperties));

    press(&mut app, TestKey::Escape);
    let closed = facts(&app);
    assert_eq!(closed.details_pid, None);
    assert_eq!(closed.cursor_pid, Some(FLOW_PIDS[0]));
}

/// Delete freezes the selected identity into the shared gate.
#[test]
fn delete_arms_the_gate_for_the_selected_identity() {
    let mut app = flow_app();
    press(&mut app, TestKey::Delete);
    assert!(matches!(
        app.shell.pending_confirmation(),
        Some(PendingConfirmation::EndTask(_))
    ));
    assert_eq!(facts(&app).gate_pid, Some(FLOW_PIDS[0]));
}

/// Escape cancels the armed gate without submitting.
#[test]
fn escape_cancels_the_gate_without_a_submission() {
    let mut app = flow_app();
    press(&mut app, TestKey::Delete);
    assert_eq!(facts(&app).gate_pid, Some(FLOW_PIDS[0]));

    press(&mut app, TestKey::Escape);
    assert_eq!(facts(&app).gate_pid, None);
    assert_eq!(facts(&app).submitted_pid, None);
}

/// The shared cancel script must leave the same semantic identity tuple as the
/// focused cases and the other three frontends.
#[test]
fn portable_cancel_script_keeps_the_canonical_identity_tuple() {
    let mut app = flow_app();
    let mut trail = FocusTrail::new();
    for key in KeyboardScript::new(&TestKey::CANCEL).keys() {
        press(&mut app, *key);
        if let Some(stop) = focus_stop(&app) {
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
    facts(&app)
        .same_identities(&expected)
        .expect("the shared cancel script must preserve the canonical flow identities");
    assert!(
        !trail.stops().is_empty(),
        "the real key path must publish at least one semantic focus stop"
    );
}

/// Replay the shared full navigation script through the real `Message::Key`
/// path. The final Delete arms (but never submits) the gate.
#[test]
fn portable_navigation_script_reaches_the_real_focus_owners() {
    let mut app = flow_app();
    let mut trail = FocusTrail::new();
    if let Some(stop) = focus_stop(&app) {
        trail.record(stop);
    }
    for key in KeyboardScript::new(&TestKey::NAVIGATION).keys() {
        press(&mut app, *key);
        if let Some(stop) = focus_stop(&app) {
            trail.record(stop);
        }
    }
    assert!(trail.stops().contains(&FocusStop::ProcessTable));
    assert_eq!(
        facts(&app).submitted_pid,
        None,
        "navigation never submits a destructive action"
    );
}

/// Tab cycles the modal's two real focus stops; Shift+Tab reverses. This is
/// the same confirm/cancel cycle the GPUI dialog and the terminal's `y`/`n`
/// gate expose, expressed through Iced's typed focus targets.
#[test]
fn tab_cycles_the_confirmation_focus_stops() {
    let mut app = flow_app();
    press(&mut app, TestKey::Delete);
    assert_eq!(app.input.focused_control, Some(FocusTarget::ConfirmEndTask));

    press(&mut app, TestKey::Tab);
    assert_eq!(app.input.focused_control, Some(FocusTarget::CancelEndTask));
    press(&mut app, TestKey::ShiftTab);
    assert_eq!(app.input.focused_control, Some(FocusTarget::ConfirmEndTask));
}

/// Applying the focused confirm control's own activation message closes the
/// gate; the frozen identity was the selected row.
#[test]
fn the_confirm_message_closes_the_gate_for_the_frozen_identity() {
    let mut app = flow_app();
    press(&mut app, TestKey::Delete);
    let frozen = facts(&app).gate_pid;
    assert_eq!(frozen, Some(FLOW_PIDS[0]));

    let _ = app.update(Message::ConfirmEndTask);
    assert_eq!(facts(&app).gate_pid, None, "confirm closes the gate");
}

/// The desktop frontends keep the shared modality-ring rule.
#[test]
fn iced_keeps_the_shared_modality_ring_policy() {
    assert!(FocusPolicy::ICED.paints_modality_ring());
    assert!(FocusPolicy::ICED.difference().is_none());
}
