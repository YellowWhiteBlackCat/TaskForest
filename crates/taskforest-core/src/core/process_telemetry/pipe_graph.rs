//! Pure cross-process anonymous-pipe communication graph fold.
//!
//! Provider-observed [`PipePeerLink`] rows name the local and peer endpoints
//! and their access roles. This module derives directed writer-to-reader edges
//! from those facts without inventing direction from ambiguous read/write
//! pairs; an unkeyed or unknown-role link contributes no edge.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::pipe_peers::{PipeEndpointRole, PipePeerLink};

/// Maximum directed pipe graph edges carried by one graph.
pub const MAX_PIPE_GRAPH_EDGES: usize = 64;

/// One endpoint of a directed pipe edge. The local process PID is `None` when
/// the caller did not supply the inspected process identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PipeGraphEndpoint {
    pub pid: Option<u32>,
    pub fd: u32,
}

/// One directed writer-to-reader pipe edge keyed by the kernel pipe inode.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PipeGraphEdge {
    pub inode: u64,
    pub writer: PipeGraphEndpoint,
    pub reader: PipeGraphEndpoint,
}

/// Bounded directed anonymous-pipe communication graph.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipeCommunicationGraph {
    #[serde(default)]
    pub edges: Vec<PipeGraphEdge>,
    /// Observed distinct edges omitted by the deterministic bound.
    #[serde(default)]
    pub truncated_count: u64,
}

impl PipeCommunicationGraph {
    /// Whether no observed edge or truncated remainder is present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.edges.is_empty() && self.truncated_count == 0
    }

    /// Number of distinct observed process PIDs participating in the graph.
    #[must_use]
    pub fn process_count(&self) -> usize {
        let mut pids = BTreeSet::new();
        for edge in &self.edges {
            if let Some(pid) = edge.writer.pid {
                pids.insert(pid);
            }
            if let Some(pid) = edge.reader.pid {
                pids.insert(pid);
            }
        }
        pids.len()
    }
}

fn graph_edge(local_pid: Option<u32>, link: &PipePeerLink) -> Option<PipeGraphEdge> {
    let local = PipeGraphEndpoint {
        pid: local_pid,
        fd: link.local_fd,
    };
    let peer = PipeGraphEndpoint {
        pid: Some(link.peer_pid),
        fd: link.peer_fd,
    };
    let (writer, reader) = match (link.local_role, link.peer_role) {
        (PipeEndpointRole::Write, PipeEndpointRole::Read)
        | (PipeEndpointRole::ReadWrite, PipeEndpointRole::Read)
        | (PipeEndpointRole::Write, PipeEndpointRole::ReadWrite) => (local, peer),
        (PipeEndpointRole::Read, PipeEndpointRole::Write)
        | (PipeEndpointRole::Read, PipeEndpointRole::ReadWrite)
        | (PipeEndpointRole::ReadWrite, PipeEndpointRole::Write) => (peer, local),
        _ => return None,
    };
    Some(PipeGraphEdge {
        inode: link.inode,
        writer,
        reader,
    })
}

/// Fold observed pipe peer links into a bounded, deduplicated writer-to-reader
/// graph ordered by pipe inode, then writer and reader endpoints.
#[must_use]
pub fn pipe_communication_graph(
    local_pid: Option<u32>,
    links: &[PipePeerLink],
) -> PipeCommunicationGraph {
    let mut edges: Vec<PipeGraphEdge> = links
        .iter()
        .filter_map(|link| graph_edge(local_pid, link))
        .collect();
    edges.sort_unstable();
    edges.dedup();
    let truncated_count = edges.len().saturating_sub(MAX_PIPE_GRAPH_EDGES) as u64;
    edges.truncate(MAX_PIPE_GRAPH_EDGES);
    PipeCommunicationGraph {
        edges,
        truncated_count,
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_pipe_graph_tests.rs"]
mod tests;
