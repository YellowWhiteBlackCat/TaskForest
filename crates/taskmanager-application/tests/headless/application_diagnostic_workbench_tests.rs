//! Shared diagnostic-workbench projection vocabulary.

use std::collections::BTreeSet;

use taskforest_core::core::DiagnosticEvidenceState;
use taskforest_core::core::DiagnosticSourceIdentity;

use crate::diagnostic_workbench::{
    DiagnosticCapability, DiagnosticEvidenceKind, DiagnosticGraph, DiagnosticGraphEdge,
    DiagnosticGraphNode, DiagnosticGraphRelation, DiagnosticProjection, DiagnosticSeverity,
    DiagnosticTimeline, DiagnosticTimelinePoint,
};

#[test]
fn every_capability_has_unique_identity_schema_and_evidence_vocabulary() {
    let capabilities = DiagnosticCapability::ALL;
    let codes: BTreeSet<&str> = capabilities.iter().map(|c| c.stable_code()).collect();
    let keys: BTreeSet<&str> = capabilities.iter().map(|c| c.i18n_key()).collect();
    let schemas: BTreeSet<&str> = capabilities.iter().map(|c| c.schema().id).collect();
    assert_eq!(codes.len(), capabilities.len());
    assert_eq!(keys.len(), capabilities.len());
    assert_eq!(schemas.len(), capabilities.len());

    let evidence = DiagnosticEvidenceKind::ALL;
    let evidence_codes: BTreeSet<&str> = evidence.iter().map(|kind| kind.stable_code()).collect();
    let evidence_keys: BTreeSet<&str> = evidence.iter().map(|kind| kind.i18n_key()).collect();
    assert_eq!(evidence_codes.len(), evidence.len());
    assert_eq!(evidence_keys.len(), evidence.len());

    let severities = DiagnosticSeverity::ALL;
    let severity_codes: BTreeSet<&str> = severities
        .iter()
        .map(|severity| severity.stable_code())
        .collect();
    let severity_keys: BTreeSet<&str> = severities
        .iter()
        .map(|severity| severity.i18n_key())
        .collect();
    assert_eq!(severity_codes.len(), severities.len());
    assert_eq!(severity_keys.len(), severities.len());
}

#[test]
fn unavailable_projection_keeps_its_reason_and_never_fabricates_empty_evidence() {
    for reason in [
        DiagnosticEvidenceState::MissingObservation,
        DiagnosticEvidenceState::PermissionDenied,
        DiagnosticEvidenceState::Unsupported,
        DiagnosticEvidenceState::ExternalBlocked,
    ] {
        let projection =
            DiagnosticProjection::unavailable(DiagnosticCapability::ServiceDependencyGraph, reason)
                .with_graph(DiagnosticGraph::new(Vec::new(), Vec::new(), false))
                .with_timeline(DiagnosticTimeline::new(Vec::new(), false))
                .with_detail("ignored");
        assert_eq!(projection.state, reason);
        assert!(!projection.state.is_observed());
        assert!(projection.source.is_none());
        assert!(projection.graph.is_none());
        assert!(projection.timeline.is_none());
        assert!(projection.detail.is_none());
        assert_eq!(
            projection.schema,
            DiagnosticCapability::ServiceDependencyGraph.schema()
        );
    }
}

#[test]
fn observed_projection_carries_timeline_gaps_and_typed_graph_faults() {
    let source = DiagnosticSourceIdentity::new("host-a", "taskforest");
    let timeline = DiagnosticTimeline::new(
        vec![
            DiagnosticTimelinePoint {
                timestamp_ms: 1_000,
                label: "process 42".to_owned(),
                state: DiagnosticEvidenceState::Observed,
            },
            DiagnosticTimelinePoint {
                timestamp_ms: 2_000,
                label: "process 42".to_owned(),
                state: DiagnosticEvidenceState::MissingObservation,
            },
        ],
        false,
    );
    let graph = DiagnosticGraph::new(
        vec![
            DiagnosticGraphNode::new("a", "alpha"),
            DiagnosticGraphNode::with_state("b", "beta", DiagnosticEvidenceState::PermissionDenied),
        ],
        vec![
            DiagnosticGraphEdge::new("a", "b", DiagnosticGraphRelation::Requires),
            DiagnosticGraphEdge::new("b", "a", DiagnosticGraphRelation::After),
            DiagnosticGraphEdge::new("a", "missing", DiagnosticGraphRelation::Wants),
        ],
        false,
    );
    assert!(graph.has_cycle());
    assert_eq!(graph.missing_edge_targets().len(), 1);
    assert_eq!(graph.missing_edge_targets()[0].to, "missing".to_owned());

    let projection = DiagnosticProjection::observed(
        DiagnosticCapability::ServiceDependencyGraph,
        Some(source.clone()),
    )
    .with_timeline(timeline.clone())
    .with_graph(graph.clone())
    .with_detail("two nodes");
    assert_eq!(projection.state, DiagnosticEvidenceState::Observed);
    assert_eq!(projection.source, Some(source));
    assert_eq!(projection.timeline, Some(timeline));
    assert_eq!(projection.graph, Some(graph));
    assert_eq!(projection.detail.as_deref(), Some("two nodes"));
    assert_eq!(
        projection.schema,
        DiagnosticCapability::ServiceDependencyGraph.schema()
    );
}

#[test]
fn graph_without_cycles_handles_deterministic_edges_and_isolated_nodes() {
    let graph = DiagnosticGraph::new(
        vec![
            DiagnosticGraphNode::new("a", "alpha"),
            DiagnosticGraphNode::new("b", "beta"),
            DiagnosticGraphNode::with_state(
                "isolated",
                "isolated",
                DiagnosticEvidenceState::ExternalBlocked,
            ),
        ],
        vec![DiagnosticGraphEdge::new(
            "a",
            "b",
            DiagnosticGraphRelation::Before,
        )],
        false,
    );
    assert!(!graph.has_cycle());
    assert!(graph.missing_edge_targets().is_empty());
    assert!(!graph.is_empty());
}
