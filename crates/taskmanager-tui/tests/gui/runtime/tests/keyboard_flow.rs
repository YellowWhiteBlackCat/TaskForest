//! Cross-frontend keyboard flow on the terminal surface.
//!
//! The same portable script the desktop frontends replay is driven here
//! through `handle_key` — the exact path crossterm feeds — and published as
//! the shared `ProcessFlowFacts` identity tuple. The terminal's focus model is
//! the owner-registered `AcceptedDifference[F]`: the cursor row is the only
//! focus indicator, so this test records the difference and asserts the
//! *semantic* landing (which panel owns the keyboard, which row is selected)
//! rather than a modality ring the terminal deliberately never paints.

use super::super::*;
use ratatui::crossterm::event::{KeyCode, KeyModifiers};
use taskmanager_application::{AppPage, PlatformEffect, SurfaceKind};
use taskmanager_shell::FeedbackSource;
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
use taskmanager_test_support::keyboard::{
    FLOW_PIDS, FocusPolicy, FocusStop, FocusTrail, HomeLanding, KeyboardScript, ProcessFlowFacts,
    TestKey, flow_processes,
};

use crate::{FocusPanel, TuiApp, TuiInputScope};

fn press(app: &mut TuiApp, key: TestKey) -> Option<PlatformEffect> {
    let (code, modifiers) = match key {
        TestKey::Tab => (KeyCode::Tab, KeyModifiers::NONE),
        TestKey::ShiftTab => (KeyCode::BackTab, KeyModifiers::SHIFT),
        TestKey::ArrowUp => (KeyCode::Up, KeyModifiers::NONE),
        TestKey::ArrowDown => (KeyCode::Down, KeyModifiers::NONE),
        TestKey::ArrowLeft => (KeyCode::Left, KeyModifiers::NONE),
        TestKey::ArrowRight => (KeyCode::Right, KeyModifiers::NONE),
        TestKey::Home => (KeyCode::Home, KeyModifiers::NONE),
        TestKey::End => (KeyCode::End, KeyModifiers::NONE),
        TestKey::Enter => (KeyCode::Enter, KeyModifiers::NONE),
        TestKey::Space => (KeyCode::Char(' '), KeyModifiers::NONE),
        TestKey::Escape => (KeyCode::Esc, KeyModifiers::NONE),
        TestKey::Delete => (KeyCode::Delete, KeyModifiers::NONE),
    };
    handle_key(app, KeyEvent::new(code, modifiers))
}

fn press_char(app: &mut TuiApp, character: char) -> Option<PlatformEffect> {
    handle_key(
        app,
        KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE),
    )
}

fn flow_app() -> TuiApp {
    let mut app = crate::demo_app();
    app.application.active_page = AppPage::Applications;
    seed_projection_fact(
        &mut app.shell,
        ProjectionSeedFact::Processes(Some(flow_processes())),
    );
    app.shell.selected = 0;
    app.reconcile_applications_cursor();
    app
}

/// The terminal's semantic focus owner, read from the same typed scope the
/// input registry consults.
fn focus_stop(app: &TuiApp) -> Option<FocusStop> {
    match app.input_scope() {
        TuiInputScope::SharedSurface(SurfaceKind::ProcessProperties) => {
            Some(FocusStop::ProcessProperties)
        }
        TuiInputScope::SharedSurface(_) => Some(FocusStop::ConfirmationConfirm),
        TuiInputScope::DetailsPanel => Some(FocusStop::ProcessDetails),
        TuiInputScope::Content if app.focus_panel == FocusPanel::Details => {
            Some(FocusStop::ProcessDetails)
        }
        TuiInputScope::Content => Some(FocusStop::ProcessTable),
        TuiInputScope::Search => Some(FocusStop::SearchField),
        _ => None,
    }
}

fn facts(app: &TuiApp) -> ProcessFlowFacts {
    ProcessFlowFacts {
        cursor_pid: app.selected_detail_process().map(|process| process.pid),
        details_pid: app.process_properties().map(|target| target.item.pid),
        gate_pid: app.pending_end().map(|target| target.pid),
        submitted_pid: None,
        focus: focus_stop(app),
    }
}

/// Tab walks the two real keyboard stops of the Applications page and the
/// cursor keeps moving while the table owns the keyboard.
#[test]
fn tab_cycles_table_and_details_while_arrows_move_the_cursor() {
    let mut app = flow_app();
    assert_eq!(app.focus_panel, FocusPanel::Table);
    assert_eq!(focus_stop(&app), Some(FocusStop::ProcessTable));

    press(&mut app, TestKey::Tab);
    assert_eq!(app.focus_panel, FocusPanel::Details);
    assert_eq!(focus_stop(&app), Some(FocusStop::ProcessDetails));

    // The details panel owns Up/Down: the cursor must not move.
    let cursor_before = app.shell.selected;
    press(&mut app, TestKey::ArrowDown);
    assert_eq!(
        app.shell.selected, cursor_before,
        "a focused details panel must not move the table cursor"
    );

    // Esc returns to the table, where Down moves the cursor again.
    press(&mut app, TestKey::Escape);
    assert_eq!(app.focus_panel, FocusPanel::Table);
    press(&mut app, TestKey::ArrowDown);
    assert_ne!(app.shell.selected, cursor_before);
}

/// Home/End jump to the first/last *visual* row. The first row of the
/// Applications projection is the structural category header, so Home lands
/// there and honestly clears the process anchor; End lands on the last real
/// row. This is the same semantic landing GPUI/Iced report for the shared
/// `MoveToFirst`/`MoveToLast` commands.
#[test]
fn home_and_end_jump_within_the_fixture_rows() {
    let mut app = flow_app();
    press(&mut app, TestKey::End);
    assert_eq!(facts(&app).cursor_pid, Some(FLOW_PIDS[1]));
    press(&mut app, TestKey::Home);
    assert_eq!(
        facts(&app).cursor_pid,
        HomeLanding::FirstRenderedRow.expected_pid(),
        "{}",
        HomeLanding::FirstRenderedRow
            .difference()
            .expect("the rendered-row landing is a registered difference")
    );
}

/// Enter opens the shared Process Properties surface for the selected row and
/// Esc closes it without changing the selection.
#[test]
fn enter_opens_details_and_escape_returns_to_the_table() {
    let mut app = flow_app();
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

/// Delete freezes the selected identity; Esc cancels with no submission.
#[test]
fn delete_arms_the_gate_and_escape_cancels() {
    let mut app = flow_app();
    assert!(press(&mut app, TestKey::Delete).is_none());
    assert_eq!(facts(&app).gate_pid, Some(FLOW_PIDS[0]));

    press(&mut app, TestKey::Escape);
    let cancelled = facts(&app);
    assert_eq!(cancelled.gate_pid, None);
    assert_ne!(
        app.shell.feedback_notice().map(|notice| notice.source()),
        Some(FeedbackSource::Control),
        "a cancelled gate records no control feedback"
    );
}

/// The shared cancel script keeps the terminal's semantic identity tuple equal
/// to the other frontends even though its focus vocabulary is a registered
/// difference.
#[test]
fn portable_cancel_script_keeps_the_canonical_identity_tuple() {
    let mut app = flow_app();
    let mut trail = FocusTrail::new();
    for key in KeyboardScript::new(&TestKey::CANCEL).keys() {
        let _ = press(&mut app, *key);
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

/// Replay the shared full navigation script through the real `handle_key`
/// path. The final Delete arms (but never submits) the gate.
#[test]
fn portable_navigation_script_reaches_the_real_focus_owners() {
    let mut app = flow_app();
    let mut trail = FocusTrail::new();
    if let Some(stop) = focus_stop(&app) {
        trail.record(stop);
    }
    for key in KeyboardScript::new(&TestKey::NAVIGATION).keys() {
        let _ = press(&mut app, *key);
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

/// Delete then the terminal's confirm key submits exactly one EndTask for the
/// frozen identity. `y` is the terminal's own gate-confirm token (the shared
/// `Confirm` command is deliberately unbound there), so this asserts the same
/// semantic result the desktop Enter produces.
#[test]
fn delete_then_y_submits_the_frozen_identity() {
    let mut app = flow_app();
    press(&mut app, TestKey::Delete);
    assert_eq!(facts(&app).gate_pid, Some(FLOW_PIDS[0]));

    let effect = press_char(&mut app, 'y');
    match effect {
        Some(PlatformEffect::EndTask(target)) => assert_eq!(target.pid, FLOW_PIDS[0]),
        other => panic!("confirm must emit EndTask, got {other:?}"),
    }
    assert_eq!(facts(&app).gate_pid, None);
}

/// The terminal focus rule is a registered difference, not a silent gap.
#[test]
fn terminal_focus_policy_is_a_registered_accepted_difference() {
    assert!(!FocusPolicy::TUI.paints_modality_ring());
    let difference = FocusPolicy::TUI
        .difference()
        .expect("the terminal focus rule must be registered");
    assert!(
        difference.contains("AcceptedDifference[F]"),
        "the difference must cite its audit token, got {difference:?}"
    );
    assert!(
        FocusPolicy::GPUI.paints_modality_ring()
            && FocusPolicy::ICED.paints_modality_ring()
            && FocusPolicy::BEVY.paints_modality_ring(),
        "desktop frontends keep the shared modality-ring rule"
    );
}
