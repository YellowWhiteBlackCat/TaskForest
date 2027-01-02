// test-intent: behavior
use super::{ParityCapability, ParityCapabilityProjection, Session, WorkbenchAction};
use taskforest_contract::PlatformAxis;
use taskforest_core::core::DiagnosticEvidenceState;
use taskforest_core::core::DiagnosticSourceIdentity;

#[test]
fn workbench_lists_registered_capabilities_without_fabricating_observations() {
    let mut session = Session::demo();
    session.open_workbench();
    assert!(session.view_model().has_panel());
    let view = session
        .view_model()
        .workbench
        .expect("workbench panel is open");
    assert_eq!(view.capabilities.len(), ParityCapability::ALL.len());
    for row in &view.capabilities {
        assert_eq!(row.platform_rows.len(), PlatformAxis::ALL.len());
        // No producer reported an observation: only the typed summary row is
        // rendered, with no fabricated source or detail.
        assert_eq!(row.rows.len(), 1, "{:?}", row.capability);
    }
}

#[test]
fn selecting_and_reporting_observation_updates_the_typed_projection() {
    let mut session = Session::demo();
    session.open_workbench();
    session.workbench_action(WorkbenchAction::Select(
        ParityCapability::FileOccupationAudit,
    ));
    let view = session
        .view_model()
        .workbench
        .expect("workbench panel is open");
    assert_eq!(
        view.selected_capability().map(|row| row.capability),
        Some(ParityCapability::FileOccupationAudit)
    );

    session.report_parity_projection(
        ParityCapabilityProjection::observed(
            ParityCapability::FileOccupationAudit,
            DiagnosticSourceIdentity::new("host-a", "procfs"),
        )
        .with_detail("bounded scan"),
    );
    let view = session
        .view_model()
        .workbench
        .expect("workbench panel is open");
    let selected = view.selected_capability().expect("selected capability");
    assert_eq!(selected.rows.len(), 3);
    assert!(selected.rows.iter().any(|row| row.contains("host-a")));
    assert!(selected.rows.iter().any(|row| row == "bounded scan"));
    let other = view
        .capabilities
        .iter()
        .find(|row| row.capability == ParityCapability::PortConnectionBrowser)
        .expect("other capability");
    assert_eq!(other.rows.len(), 1);

    session.report_parity_projection(ParityCapabilityProjection::unavailable(
        ParityCapability::FileOccupationAudit,
        DiagnosticEvidenceState::PermissionDenied,
    ));
    let view = session
        .view_model()
        .workbench
        .expect("workbench panel is open");
    let selected = view.selected_capability().expect("selected capability");
    assert_eq!(selected.rows.len(), 1);
    assert!(!selected.rows[0].contains("host-a"));
    assert!(!selected.rows[0].contains("bounded scan"));
}

#[test]
fn workbench_navigation_wraps_and_diagnostic_action_replaces_the_panel() {
    let mut session = Session::demo();
    session.open_workbench();
    session.workbench_action(WorkbenchAction::Previous);
    assert_eq!(
        session
            .view_model()
            .workbench
            .and_then(|view| view.selected_capability().map(|row| row.capability)),
        Some(*ParityCapability::ALL.last().expect("non-empty registry"))
    );
    session.workbench_action(WorkbenchAction::Next);
    assert_eq!(
        session
            .view_model()
            .workbench
            .and_then(|view| view.selected_capability().map(|row| row.capability)),
        ParityCapability::ALL.first().copied()
    );

    session.workbench_action(WorkbenchAction::OpenDiagnostic);
    let view = session.view_model();
    assert!(view.workbench.is_none());
    assert!(view.diagnostic.is_some());
    assert!(view.has_panel());

    session.dismiss_panel();
    assert!(!session.view_model().has_panel());
}
