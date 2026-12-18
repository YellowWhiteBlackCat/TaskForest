use taskmanager_ui_contract::{
    FrontendShape, FunctionalFindingKind, ProductIntent, functional_findings,
};

use super::functional_declaration;

#[test]
fn every_product_intent_is_a_reference_route() {
    let declaration = functional_declaration();
    assert_eq!(declaration.frontend, FrontendShape::Nsh);
    assert_eq!(declaration.entries.len(), ProductIntent::ALL.len());
    for entry in &declaration.entries {
        let route = entry
            .decision
            .route()
            .unwrap_or_else(|| panic!("{} must name a route", entry.intent.id()));
        assert!(
            !route.is_empty(),
            "{} has an empty route",
            entry.intent.id()
        );
        assert!(
            entry.decision.is_reference(),
            "{} must remain a reference decision",
            entry.intent.id()
        );
    }
}

#[test]
fn the_reference_declaration_has_no_drift() {
    let findings = functional_findings(&functional_declaration());
    assert!(
        findings.is_empty(),
        "unexpected CORE-04 findings: {findings:?}"
    );
    assert!(
        findings
            .iter()
            .all(|finding| finding.kind != FunctionalFindingKind::Missing),
        "NSH must declare every intent"
    );
}

#[test]
fn routes_pin_the_nsh_surfaces() {
    let declaration = functional_declaration();
    let route = |intent| {
        declaration
            .entries
            .iter()
            .find(|entry| entry.intent == intent)
            .and_then(|entry| entry.decision.route())
            .unwrap_or_default()
    };
    assert_eq!(
        route(ProductIntent::CurrentWindowScreenshot),
        "header.window-capture"
    );
    assert_eq!(
        route(ProductIntent::AlertRuleAuthoring),
        "dashboard.alert-rules.author"
    );
    assert_eq!(
        route(ProductIntent::ServiceLogExport),
        "services.log-panel.export"
    );
    assert_eq!(route(ProductIntent::FirstRunSetup), "first-run.wizard");
}
