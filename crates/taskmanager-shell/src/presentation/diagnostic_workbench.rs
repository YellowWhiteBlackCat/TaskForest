//! Renderer-neutral presentation of the shared diagnostic projection.
//!
//! Frontends own no diagnostic vocabulary: capability, state, severity,
//! evidence kind and relation labels all resolve through the application i18n
//! owner, while the registry binding lives in `taskmanager-ui-contract`. The
//! projection keeps unavailable states visible and never turns a missing graph
//! or timeline into an empty one.

use taskmanager_application::diagnostic_workbench::{
    DiagnosticCapability, DiagnosticGraph, DiagnosticProjection, DiagnosticTimeline,
};
use taskmanager_application::i18n::{
    diagnostic_capability_label, diagnostic_evidence_kind_label, diagnostic_evidence_state_label,
    diagnostic_graph_relation_label, diagnostic_severity_label, t,
};
use taskmanager_ui_contract::diagnostic_capability_spec;

use super::missing_value;

/// The one-line identity of a diagnostic projection: capability, state,
/// registry severity/evidence kind and the exporter schema it belongs to.
#[must_use]
pub fn diagnostic_projection_summary(projection: &DiagnosticProjection) -> String {
    let spec = diagnostic_capability_spec(projection.capability);
    format!(
        "{} · {} · {} · {} · {} v{}",
        diagnostic_capability_label(projection.capability),
        diagnostic_evidence_state_label(projection.state),
        diagnostic_severity_label(spec.severity),
        diagnostic_evidence_kind_label(spec.evidence_kind),
        projection.schema.id,
        projection.schema.version
    )
}

/// Timeline rows preserving each point's state, including observation gaps.
#[must_use]
pub fn diagnostic_timeline_rows(timeline: &DiagnosticTimeline) -> Vec<String> {
    timeline
        .entries
        .iter()
        .map(|entry| {
            format!(
                "{} ms · {} · {}",
                entry.timestamp_ms,
                entry.label,
                diagnostic_evidence_state_label(entry.state)
            )
        })
        .collect()
}

/// Graph rows: nodes first, then every edge with its relation and state.
/// Missing edge endpoints and cycles are marked rather than dropped.
#[must_use]
pub fn diagnostic_graph_rows(graph: &DiagnosticGraph) -> Vec<String> {
    let mut rows = Vec::new();
    for node in &graph.nodes {
        rows.push(format!(
            "{} · {} · {}",
            node.id,
            node.label,
            diagnostic_evidence_state_label(node.state)
        ));
    }
    let missing = graph.missing_edge_targets();
    for (edge, is_missing) in graph
        .edges
        .iter()
        .map(|edge| (edge, missing.contains(&edge)))
    {
        let marker = if is_missing {
            format!(" · {}", t("diagnostic.graph.missing_target"))
        } else {
            String::new()
        };
        rows.push(format!(
            "{} -[{}]-> {} · {}{}",
            edge.from,
            diagnostic_graph_relation_label(edge.relation),
            edge.to,
            diagnostic_evidence_state_label(edge.state),
            marker
        ));
    }
    if graph.has_cycle() {
        rows.push(t("diagnostic.graph.cycle").to_owned());
    }
    rows
}

/// Complete bounded rows for a projection. Unavailable projections produce
/// only the summary row (its state is explicit) and never an empty graph or
/// fabricated timeline rows.
#[must_use]
pub fn diagnostic_projection_rows(projection: &DiagnosticProjection) -> Vec<String> {
    let mut rows = vec![diagnostic_projection_summary(projection)];
    if !projection.state.is_observed() {
        return rows;
    }
    let source = projection
        .source
        .as_ref()
        .map_or_else(missing_value, |source| {
            format!("{} · {}", source.host, source.collector)
        });
    rows.push(source);
    if let Some(timeline) = &projection.timeline {
        rows.extend(diagnostic_timeline_rows(timeline));
    }
    if let Some(graph) = &projection.graph {
        rows.extend(diagnostic_graph_rows(graph));
    }
    if let Some(detail) = &projection.detail {
        rows.push(detail.clone());
    }
    rows
}

/// The shared capability label used by tests and future diagnostic panels.
/// Keeping it here means NSH/TUI never compose the catalog key themselves.
#[must_use]
pub fn diagnostic_capability_title(capability: DiagnosticCapability) -> &'static str {
    diagnostic_capability_label(capability)
}

#[cfg(test)]
#[path = "../../tests/headless/presentation_diagnostic_workbench.rs"]
mod tests;
