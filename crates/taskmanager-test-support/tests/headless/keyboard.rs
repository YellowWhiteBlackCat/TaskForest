//! Behavior tests for the shared keyboard/focus parity vocabulary.
//!
//! These prove the *comparison* itself: a frontend that lands on different
//! identities is reported as a mismatch, a repeated focus stop is not counted
//! twice, and the terminal's registered difference stays distinguishable from
//! an undeclared gap.

use taskmanager_test_support::keyboard::{
    FLOW_PIDS, FocusPolicy, FocusStop, FocusTrail, HomeLanding, KeyboardScript, ProcessFlowFacts,
    TestKey, flow_processes, flow_start_token,
};

#[test]
fn the_portable_script_covers_every_navigation_key_once() {
    let script = KeyboardScript::new(&TestKey::NAVIGATION);
    assert_eq!(script.keys().len(), TestKey::NAVIGATION.len());
    let mut labels: Vec<_> = script.keys().iter().map(|key| key.label()).collect();
    labels.sort_unstable();
    labels.dedup();
    assert_eq!(labels.len(), script.keys().len(), "labels stay distinct");
    assert!(TestKey::NAVIGATION.contains(&TestKey::Tab));
    assert!(TestKey::NAVIGATION.contains(&TestKey::ShiftTab));
    assert!(TestKey::DESTRUCTIVE.contains(&TestKey::Delete));
}

#[test]
fn focus_trail_collapses_repeats_and_checks_cycle_membership() {
    let mut trail = FocusTrail::new();
    trail.record(FocusStop::ProcessTable);
    trail.record(FocusStop::ProcessTable);
    trail.record(FocusStop::ProcessDetails);
    trail.record(FocusStop::ProcessTable);
    assert_eq!(
        trail.stops(),
        [
            FocusStop::ProcessTable,
            FocusStop::ProcessDetails,
            FocusStop::ProcessTable
        ],
        "only an immediately repeated stop is collapsed; the cycle back is a real stop"
    );
    assert!(trail.matches_cycle(&[
        FocusStop::ProcessTable,
        FocusStop::ProcessDetails,
        FocusStop::ProcessTable
    ]));
    assert!(!trail.matches_cycle(&[FocusStop::ProcessDetails]));
    assert!(!FocusTrail::new().matches_cycle(&[FocusStop::ProcessTable]));
}

#[test]
fn flow_facts_compare_identity_not_focus_vocabulary() {
    let gpui = ProcessFlowFacts {
        cursor_pid: Some(FLOW_PIDS[0]),
        details_pid: Some(FLOW_PIDS[0]),
        gate_pid: None,
        submitted_pid: None,
        focus: Some(FocusStop::ModalScope),
    };
    let tui = ProcessFlowFacts {
        cursor_pid: Some(FLOW_PIDS[0]),
        details_pid: Some(FLOW_PIDS[0]),
        gate_pid: None,
        submitted_pid: None,
        focus: Some(FocusStop::ProcessProperties),
    };
    assert!(
        gpui.same_identities(&tui).is_ok(),
        "differing per-frontend focus vocabulary is not an identity mismatch"
    );

    let wrong_row = ProcessFlowFacts {
        cursor_pid: Some(FLOW_PIDS[1]),
        ..tui
    };
    let error = gpui
        .same_identities(&wrong_row)
        .expect_err("a different selected row must be reported");
    assert!(error.contains("cursor_pid"), "got {error:?}");
}

#[test]
fn the_terminal_difference_is_registered_and_the_desktops_are_not() {
    assert!(!FocusPolicy::TUI.paints_modality_ring());
    assert!(
        FocusPolicy::TUI
            .difference()
            .is_some_and(|text| text.contains("AcceptedDifference[F]"))
    );
    for desktop in [FocusPolicy::GPUI, FocusPolicy::ICED, FocusPolicy::BEVY] {
        assert!(desktop.paints_modality_ring());
        assert!(desktop.difference().is_none());
    }
}

#[test]
fn the_home_landing_difference_is_registered_not_smoothed_over() {
    assert_eq!(
        HomeLanding::FirstSelectableProcess.expected_pid(),
        Some(FLOW_PIDS[0])
    );
    assert!(HomeLanding::FirstSelectableProcess.difference().is_none());
    assert_eq!(HomeLanding::FirstRenderedRow.expected_pid(), None);
    assert!(
        HomeLanding::FirstRenderedRow
            .difference()
            .is_some_and(|text| text.contains("AcceptedDifference[F]")),
        "the terminal's rendered-row landing must cite its audit token"
    );
}

#[test]
fn the_canonical_flow_fixture_matches_the_shared_start_token() {
    let rows = flow_processes();
    assert_eq!(
        rows.iter().map(|row| row.pid).collect::<Vec<_>>(),
        FLOW_PIDS
    );
    for row in &rows {
        assert_eq!(
            row.current_start_token(),
            Some(flow_start_token(row.pid)),
            "the fixture row must carry the shared start token"
        );
    }
}
