//! Feature-coverage declaration gate for the NSH terminal shape (ADR-066).

use super::*;
use taskmanager_app_host::native_capability_surface;
use taskmanager_ui_contract::{
    CapabilitySupport, FeaturePlatformLedger, FeaturePlatformStatus, PLATFORM_GATE_BASELINE,
    PLATFORM_GATE_POLICY, PlatformGateRule, feature_coverage_drift, feature_coverage_findings,
    feature_coverage_report, feature_platform_gate_findings,
};

#[test]
fn declaration_is_total_and_every_absence_is_registered() {
    let declaration = feature_coverage_declaration();
    assert_eq!(declaration.frontend, FrontendShape::Tui);
    assert_eq!(declaration.entries.len(), FeatureId::ALL.len());
    let report = feature_coverage_report(&declaration);
    assert_eq!(report.len(), FeatureId::ALL.len());
    assert!(
        feature_coverage_drift(&report).is_empty(),
        "a silent feature omission is drift: {report:?}"
    );
    let findings = feature_coverage_findings(&declaration);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn trace_data_standard_export_is_backed_by_the_history_trace_export_entry() {
    let declaration = feature_coverage_declaration();
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.feature == FeatureId::TraceDataStandardExport)
        .expect("trace export feature is declared");
    assert_eq!(entry.support, CapabilitySupport::Ported);
}

#[test]
fn the_unsupported_feature_set_matches_the_unified_nsh_surface_baseline() {
    let declaration = feature_coverage_declaration();
    let unsupported: Vec<&str> = declaration
        .entries
        .iter()
        .filter_map(|entry| match entry.support {
            CapabilitySupport::Unsupported { reason } if !reason.is_empty() => {
                Some(entry.feature.id())
            }
            _ => None,
        })
        .collect();
    // The terminal delivers the two anchored process-properties facets the
    // committed evidence table names (`proc.sched_policy` and the
    // command-identity mismatch line) plus the shared History trace export
    // entry, so its honest gap set is three features smaller than the shared
    // 105-feature surface gap.
    assert_eq!(unsupported.len(), 102);
}

#[test]
fn the_committed_feature_anchors_fold_cleanly_for_nsh_tui() {
    let declaration = feature_coverage_declaration();
    let sources = native_capability_surface();
    let anchors = PLATFORM_GATE_POLICY.feature_evidence();
    assert!(anchors.findings().is_empty(), "{:?}", anchors.findings());

    let ledger = FeaturePlatformLedger::from_declarations_with_evidence(
        std::slice::from_ref(&declaration),
        &sources,
        PLATFORM_GATE_POLICY.evidence_closure(&sources),
    );
    let findings = feature_platform_gate_findings(&ledger, &sources, &PLATFORM_GATE_POLICY);
    assert!(
        findings
            .iter()
            .all(|finding| finding.rule() == PlatformGateRule::G2),
        "only P4 G2 evidence closure may remain open: {findings:?}"
    );

    let missing = ledger
        .iter()
        .filter(|cell| matches!(cell.status, FeaturePlatformStatus::Missing(_)))
        .count();
    // 102 honest gap features over the three platform axes.
    assert_eq!(
        missing, 306,
        "TUI Missing cells must match the declared gap set"
    );
    assert!(
        missing <= PLATFORM_GATE_BASELINE.missing_ceiling(FrontendShape::Tui),
        "TUI Missing cells must stay within PLATFORM_GATE_BASELINE"
    );

    let anchored = anchors
        .rows_for(FrontendShape::Tui)
        .filter(|row| row.is_anchored())
        .count();
    assert!(anchored >= 6, "committed TUI census anchors must exist");
    let admitted = ledger
        .iter()
        .filter(|cell| matches!(cell.status, FeaturePlatformStatus::Ready) && cell.has_evidence())
        .count();
    assert!(
        admitted > 0,
        "admitted Ready anchors must materialize on Linux"
    );
}
