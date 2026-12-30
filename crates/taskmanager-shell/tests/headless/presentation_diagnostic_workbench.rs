//! Shared diagnostic projection presentation.

use taskforest_core::core::DiagnosticEvidenceState;
use taskforest_core::core::DiagnosticSourceIdentity;
use taskmanager_application::diagnostic_workbench::{
    DiagnosticCapability, DiagnosticEvidenceKind, DiagnosticGraph, DiagnosticGraphEdge,
    DiagnosticGraphNode, DiagnosticGraphRelation, DiagnosticProjection, DiagnosticSeverity,
    DiagnosticTimeline, DiagnosticTimelinePoint,
};
use taskmanager_application::i18n::{
    Language, diagnostic_capability_label, diagnostic_evidence_kind_label,
    diagnostic_evidence_state_label, diagnostic_graph_relation_label, diagnostic_severity_label,
    with_language,
};

use super::{
    diagnostic_graph_rows, diagnostic_projection_rows, diagnostic_projection_summary,
    diagnostic_timeline_rows,
};

#[test]
fn diagnostic_vocabulary_resolves_in_both_languages_without_raw_keys() {
    for language in Language::ALL {
        with_language(language, || {
            for capability in DiagnosticCapability::ALL {
                let label = diagnostic_capability_label(capability);
                assert!(!label.is_empty());
                assert!(!label.starts_with("diagnostic."));
            }
            for kind in DiagnosticEvidenceKind::ALL {
                let label = diagnostic_evidence_kind_label(kind);
                assert!(!label.is_empty());
                assert!(!label.starts_with("diagnostic."));
            }
            for severity in DiagnosticSeverity::ALL {
                let label = diagnostic_severity_label(severity);
                assert!(!label.is_empty());
                assert!(!label.starts_with("diagnostic."));
            }
            for relation in [
                DiagnosticGraphRelation::Requires,
                DiagnosticGraphRelation::Wants,
                DiagnosticGraphRelation::After,
                DiagnosticGraphRelation::Before,
                DiagnosticGraphRelation::Other,
            ] {
                let label = diagnostic_graph_relation_label(relation);
                assert!(!label.is_empty());
                assert!(!label.starts_with("diagnostic."));
            }
            for state in DiagnosticEvidenceState::ALL {
                let label = diagnostic_evidence_state_label(state);
                assert!(!label.is_empty());
                assert!(!label.starts_with("diagnostic."));
            }
        });
    }
}

#[test]
fn unavailable_projection_summary_names_the_state_and_schema_without_fake_graph() {
    let projection = DiagnosticProjection::unavailable(
        DiagnosticCapability::ServiceDependencyGraph,
        DiagnosticEvidenceState::PermissionDenied,
    );
    let rows = diagnostic_projection_rows(&projection);
    assert_eq!(rows.len(), 1);
    let summary = diagnostic_projection_summary(&projection);
    assert!(summary.contains("taskforest.service-graph.v1 v1"));
    assert!(summary.contains(diagnostic_evidence_state_label(
        DiagnosticEvidenceState::PermissionDenied
    )));
    assert!(summary.contains(diagnostic_severity_label(DiagnosticSeverity::Warning)));
    assert!(summary.contains(diagnostic_evidence_kind_label(
        DiagnosticEvidenceKind::DependencyGraph
    )));
}

#[test]
fn projection_rows_preserve_gaps_cycles_and_missing_targets() {
    let projection = DiagnosticProjection::observed(
        DiagnosticCapability::ServiceDependencyGraph,
        Some(DiagnosticSourceIdentity::new("host-a", "taskforest")),
    )
    .with_timeline(DiagnosticTimeline::new(
        vec![DiagnosticTimelinePoint {
            timestamp_ms: 1_500,
            label: "nginx.service".to_owned(),
            state: DiagnosticEvidenceState::MissingObservation,
        }],
        false,
    ))
    .with_graph(DiagnosticGraph::new(
        vec![
            DiagnosticGraphNode::new("a", "alpha"),
            DiagnosticGraphNode::new("b", "beta"),
        ],
        vec![
            DiagnosticGraphEdge::new("a", "b", DiagnosticGraphRelation::Requires),
            DiagnosticGraphEdge::new("b", "a", DiagnosticGraphRelation::After),
            DiagnosticGraphEdge::new("a", "gone", DiagnosticGraphRelation::Wants),
        ],
        false,
    ));
    with_language(Language::Zh, || {
        let rows = diagnostic_projection_rows(&projection);
        assert!(rows[0].contains("服务依赖图"));
        assert!(rows[1].contains("host-a"));
        assert!(rows[2].contains("缺观测"));
        assert!(rows.iter().any(|row| row.contains("缺失目标")));
        assert!(rows.iter().any(|row| row.contains("检测到环")));
        let graph = projection.graph.as_ref().expect("graph");
        assert_eq!(diagnostic_graph_rows(graph).len(), 6);
        assert_eq!(
            diagnostic_timeline_rows(projection.timeline.as_ref().expect("timeline")).len(),
            1
        );
    });
}
