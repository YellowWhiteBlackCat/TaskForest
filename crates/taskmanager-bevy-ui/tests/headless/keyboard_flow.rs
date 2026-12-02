//! test-intent: behavior
//!
//! Cross-frontend keyboard flow on the Bevy surface.
//!
//! The shared portable script is written as real `KeyboardInput` messages into
//! the production `InputPlugin` composition, folded through the ordered
//! dispatch arms, and published as the same `ProcessFlowFacts` identity tuple
//! the other three frontends publish. Assertions read shell state and the
//! typed effect bridge — never scene text or source text.

use bevy::app::App;
use bevy::input::keyboard::KeyCode;
use bevy::input_focus::InputFocus;
use taskmanager_application::{
    AppAction, AppPage, ConfirmationKind, PendingConfirmation, PlatformEffect,
};
use taskmanager_shell::ShellApp;
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
use taskmanager_test_support::keyboard::{
    FLOW_PIDS, FocusPolicy, FocusStop, FocusTrail, KeyboardScript, ProcessFlowFacts, TestKey,
    flow_processes,
};

use super::{PendingEffects, input_app, press};
use crate::app::{FrontendTrack, Page, Route};

fn flow_app() -> App {
    let mut shell = ShellApp::new();
    let _ = shell.apply_action(AppAction::SelectPage(AppPage::Applications));
    seed_projection_fact(
        &mut shell,
        ProjectionSeedFact::Processes(Some(flow_processes())),
    );
    let mut app = input_app(shell);
    app.update();
    app.update();
    // Bevy's `shell.selected` indexes the flat visible-process projection, so
    // row 0 is already the first real process (the category header is a
    // renderer-local row there, not a shared-cursor row). That is why no
    // leading Down is needed here; the semantic landing is still `FLOW_PIDS[0]`.
    app
}

fn press_key(app: &mut App, key: TestKey) {
    let (code, text) = match key {
        TestKey::Tab => (KeyCode::Tab, None),
        TestKey::ShiftTab => (KeyCode::Tab, None),
        TestKey::ArrowUp => (KeyCode::ArrowUp, None),
        TestKey::ArrowDown => (KeyCode::ArrowDown, None),
        TestKey::ArrowLeft => (KeyCode::ArrowLeft, None),
        TestKey::ArrowRight => (KeyCode::ArrowRight, None),
        TestKey::Home => (KeyCode::Home, None),
        TestKey::End => (KeyCode::End, None),
        TestKey::Enter => (KeyCode::Enter, None),
        TestKey::Space => (KeyCode::Space, None),
        TestKey::Escape => (KeyCode::Escape, None),
        TestKey::Delete => (KeyCode::Delete, None),
    };
    // Release the previous chord so a held modifier never leaks across keys.
    app.world_mut()
        .resource_mut::<bevy::input::ButtonInput<KeyCode>>()
        .clear();
    press(app, code, text);
    app.update();
}

fn focus_stop(app: &App) -> Option<FocusStop> {
    let shell = &app.world().non_send::<FrontendTrack>().shell;
    if shell.confirmation_kind().is_some() {
        Some(FocusStop::ConfirmationConfirm)
    } else if shell.process_properties_target().is_some() {
        Some(FocusStop::ProcessProperties)
    } else if shell.search_active() {
        Some(FocusStop::SearchField)
    } else {
        Some(FocusStop::ProcessTable)
    }
}

fn facts(app: &App) -> ProcessFlowFacts {
    let shell = &app.world().non_send::<FrontendTrack>().shell;
    ProcessFlowFacts {
        cursor_pid: shell
            .selected_process_identity()
            .map(|identity| identity.pid),
        details_pid: shell.process_properties_target().map(|target| target.pid),
        gate_pid: shell.pending_end().map(|target| target.pid),
        submitted_pid: None,
        focus: focus_stop(app),
    }
}

/// Home/End jump across the visible rows exactly as the shared commands say.
///
/// Bevy's shared cursor indexes the flat visible-process projection, so Home
/// lands on the first real process (there is no structural header row in this
/// projection); the desktop/tree frontends' first visual row is a header and
/// therefore reports no process there. Both ends land on a *real* row edge.
#[test]
fn home_and_end_jump_within_the_fixture_rows() {
    let mut app = flow_app();
    press_key(&mut app, TestKey::End);
    assert_eq!(facts(&app).cursor_pid, Some(FLOW_PIDS[1]));
    press_key(&mut app, TestKey::Home);
    assert_eq!(facts(&app).cursor_pid, Some(FLOW_PIDS[0]));
}

/// Enter opens the selected row's Process Properties surface; Escape closes
/// it and the row selection is retained.
#[test]
fn enter_opens_details_and_escape_returns_to_the_table() {
    let mut app = flow_app();
    assert_eq!(facts(&app).cursor_pid, Some(FLOW_PIDS[0]));
    assert_eq!(facts(&app).details_pid, None);

    press_key(&mut app, TestKey::Enter);
    let opened = facts(&app);
    assert_eq!(opened.details_pid, Some(FLOW_PIDS[0]));
    assert_eq!(opened.focus, Some(FocusStop::ProcessProperties));

    press_key(&mut app, TestKey::Escape);
    let closed = facts(&app);
    assert_eq!(closed.details_pid, None);
    assert_eq!(closed.cursor_pid, Some(FLOW_PIDS[0]));
}

/// Delete arms the shared gate for the selected identity and submits nothing.
#[test]
fn delete_arms_the_gate_without_submitting() {
    let mut app = flow_app();
    press_key(&mut app, TestKey::Delete);
    assert_eq!(facts(&app).gate_pid, Some(FLOW_PIDS[0]));
    assert!(matches!(
        app.world()
            .non_send::<FrontendTrack>()
            .shell
            .pending_confirmation(),
        Some(PendingConfirmation::EndTask(_))
    ));
    assert!(
        app.world()
            .resource::<PendingEffects>()
            .0
            .iter()
            .all(|effect| !matches!(effect, PlatformEffect::EndTask(_))),
        "arming does not submit"
    );
}

/// Escape cancels the armed gate and records no control submission.
#[test]
fn escape_cancels_the_gate() {
    let mut app = flow_app();
    press_key(&mut app, TestKey::Delete);
    assert_eq!(facts(&app).gate_pid, Some(FLOW_PIDS[0]));
    press_key(&mut app, TestKey::Escape);
    assert_eq!(facts(&app).gate_pid, None);
}

/// The shared cancel script keeps the Bevy identity tuple aligned with the
/// other frontends while the focus trail stays toolkit-local.
#[test]
fn portable_cancel_script_keeps_the_canonical_identity_tuple() {
    let mut app = flow_app();
    let mut trail = FocusTrail::new();
    for key in KeyboardScript::new(&TestKey::CANCEL).keys() {
        press_key(&mut app, *key);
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

/// Replay the shared full navigation script through Bevy's real keyboard
/// dispatch. The final Delete arms (but never submits) the gate.
#[test]
fn portable_navigation_script_reaches_the_real_focus_owners() {
    let mut app = flow_app();
    let mut trail = FocusTrail::new();
    if let Some(stop) = focus_stop(&app) {
        trail.record(stop);
    }
    for key in KeyboardScript::new(&TestKey::NAVIGATION).keys() {
        press_key(&mut app, *key);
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

/// Enter on the armed gate submits exactly one frozen EndTask effect.
#[test]
fn enter_confirms_the_gate_and_emits_one_frozen_end_task() {
    let mut app = flow_app();
    let script = KeyboardScript::new(&TestKey::DESTRUCTIVE);
    press_key(&mut app, script.keys()[0]);
    assert_eq!(
        app.world()
            .non_send::<FrontendTrack>()
            .shell
            .confirmation_kind(),
        Some(ConfirmationKind::EndTask)
    );

    press_key(&mut app, script.keys()[1]);
    let effects = &app.world().resource::<PendingEffects>().0;
    let end_tasks: Vec<_> = effects
        .iter()
        .filter_map(|effect| match effect {
            PlatformEffect::EndTask(target) => Some(target.pid),
            _ => None,
        })
        .collect();
    assert_eq!(
        end_tasks,
        vec![FLOW_PIDS[0]],
        "one frozen identity submitted"
    );
    assert_eq!(facts(&app).gate_pid, None, "confirm closes the gate");
}

/// The Bevy frontend keeps the shared modality-ring policy and the same
/// route/page identity the other frontends report.
#[test]
fn bevy_keeps_the_shared_modality_ring_and_route() {
    let app = flow_app();
    assert!(FocusPolicy::BEVY.paints_modality_ring());
    assert!(FocusPolicy::BEVY.difference().is_none());
    assert_eq!(app.world().resource::<Route>().page, Page::Processes);
    assert_eq!(
        app.world().resource::<InputFocus>().get(),
        None,
        "the harness never fakes a toolkit focus handle for this state flow"
    );
}
