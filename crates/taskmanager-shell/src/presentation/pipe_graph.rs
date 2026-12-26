//! Cross-process anonymous-pipe communication-graph presentation shared by
//! frontends.
//!
//! The core fold owns the directed writer-to-reader edge derivation; this
//! module renders the compact summary and bounded directed rows.

use taskforest_core::core::process_telemetry::{PipePeerLink, pipe_communication_graph};
use taskmanager_application::i18n::{more_rows_label, t};

/// Maximum directed pipe graph rows rendered inline before the shared
/// more-rows marker carries the remainder.
pub const MAX_DISPLAYED_PIPE_GRAPH_EDGES: usize = 4;

fn endpoint_text(pid: Option<u32>, fd: u32) -> String {
    match pid {
        Some(pid) => format!("pid {pid} fd {fd}"),
        None => format!("{} fd {fd}", t("proc_insights.pipe_graph_local")),
    }
}

/// Render the pipe graph summary, or `None` when no directed writer-to-reader
/// edge was observed.
#[must_use]
pub fn pipe_graph_summary(local_pid: Option<u32>, links: &[PipePeerLink]) -> Option<String> {
    let graph = pipe_communication_graph(local_pid, links);
    if graph.is_empty() {
        return None;
    }
    let mut summary = format!(
        "{}: {} {} · {} {}",
        t("proc_insights.pipe_graph"),
        graph.edges.len(),
        t("proc_insights.pipe_graph_edges"),
        graph.process_count(),
        t("proc_insights.pipe_graph_processes"),
    );
    if graph.truncated_count > 0 {
        summary.push_str(&format!(" · +{}", graph.truncated_count));
    }
    Some(summary)
}

/// Render bounded directed writer-to-reader rows for the observed pipe graph.
#[must_use]
pub fn pipe_graph_rows(local_pid: Option<u32>, links: &[PipePeerLink]) -> Vec<String> {
    let graph = pipe_communication_graph(local_pid, links);
    let mut rows: Vec<String> = graph
        .edges
        .iter()
        .take(MAX_DISPLAYED_PIPE_GRAPH_EDGES)
        .map(|edge| {
            format!(
                "{} [{}] → {} [{}] · inode {}",
                endpoint_text(edge.writer.pid, edge.writer.fd),
                t("proc_insights.pipe_role_write"),
                endpoint_text(edge.reader.pid, edge.reader.fd),
                t("proc_insights.pipe_role_read"),
                edge.inode,
            )
        })
        .collect();
    let hidden = graph
        .edges
        .len()
        .saturating_sub(MAX_DISPLAYED_PIPE_GRAPH_EDGES)
        .saturating_add(graph.truncated_count as usize);
    if hidden > 0 {
        rows.push(more_rows_label(hidden));
    }
    rows
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/pipe_graph_tests.rs"]
mod tests;
