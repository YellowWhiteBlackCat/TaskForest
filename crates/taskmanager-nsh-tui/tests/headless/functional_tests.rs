use taskmanager_ui_contract::{
    FrontendShape, FunctionalFindingKind, ProductIntent, functional_findings,
};

use super::functional_declaration;

#[test]
fn every_product_intent_is_explicitly_declared_for_nsh_tui() {
    let declaration = functional_declaration();
    assert_eq!(declaration.frontend, FrontendShape::Tui);
    assert_eq!(declaration.entries.len(), ProductIntent::ALL.len());
    for entry in &declaration.entries {
        assert!(
            !entry.decision.is_reference(),
            "terminal shape cannot claim Reference: {:?}",
            entry.intent
        );
    }
}

#[test]
fn terminal_functional_declaration_has_no_drift() {
    let findings = functional_findings(&functional_declaration());
    assert!(
        findings.is_empty(),
        "unexpected CORE-04 findings: {findings:?}"
    );
    assert!(
        findings
            .iter()
            .all(|finding| finding.kind != FunctionalFindingKind::Missing),
        "NSH terminal must declare every intent"
    );
}

#[test]
fn terminal_explicitly_keeps_window_capture_unsupported_and_shared_modals_shared() {
    let declaration = functional_declaration();
    let find = |intent| {
        declaration
            .entries
            .iter()
            .find(|entry| entry.intent == intent)
            .expect("intent declared")
            .decision
    };
    assert!(
        find(ProductIntent::CurrentWindowScreenshot)
            .route()
            .is_none()
    );
    assert_eq!(
        find(ProductIntent::AlertEventHistory).route(),
        Some("dashboard.alert-events")
    );
    assert_eq!(
        find(ProductIntent::ServiceLogs).route(),
        Some("services.log-panel")
    );
    assert_eq!(
        find(ProductIntent::ServiceLogExport).route(),
        Some("services.log-panel.export")
    );
    assert_eq!(
        find(ProductIntent::ProcessAffinityEditor).route(),
        Some("processes.affinity-modal")
    );
    assert_eq!(
        find(ProductIntent::SmartSelfTest).route(),
        Some("performance.disk.smart-self-test")
    );
}
