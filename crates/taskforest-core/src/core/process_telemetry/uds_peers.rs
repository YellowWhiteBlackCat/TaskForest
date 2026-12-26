//! Unix-domain socket peer association from observed descriptors and
//! socket-diag endpoints.
//!
//! A platform collector reports local Unix socket endpoints (inode, optional
//! pathname, peer inode, and owning process). This module owns the pure join
//! from one process's socket descriptors to the connected peer endpoint and
//! partner process. Unobserved peers never become a fabricated link.

use serde::{Deserialize, Serialize};

/// Maximum Unix-socket peer links retained for one open-files facet.
pub const MAX_UDS_PEER_LINKS: usize = 64;

/// One observed Unix-domain socket endpoint and its connected peer inode.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UdsSocketObservation {
    /// Kernel socket inode of this endpoint.
    pub inode: u64,
    /// Bound pathname or abstract name; `None` for an unnamed socket.
    #[serde(default)]
    pub endpoint: Option<String>,
    /// Connected peer socket inode; `None` for a listening or unconnected
    /// endpoint.
    #[serde(default)]
    pub peer_inode: Option<u64>,
    /// Peer endpoint pathname when the observation exposed it directly.
    #[serde(default)]
    pub peer_endpoint: Option<String>,
    /// Process owning this socket endpoint when observed.
    #[serde(default)]
    pub owner_pid: Option<u32>,
    /// Owner process command name when observed.
    #[serde(default)]
    pub owner_comm: Option<String>,
}

/// One local socket descriptor resolved to its connected peer endpoint and
/// partner process.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct UdsPeerLink {
    pub local_fd: u32,
    pub local_inode: u64,
    #[serde(default)]
    pub local_endpoint: Option<String>,
    #[serde(default)]
    pub peer_inode: Option<u64>,
    #[serde(default)]
    pub peer_endpoint: Option<String>,
    #[serde(default)]
    pub peer_pid: Option<u32>,
    #[serde(default)]
    pub peer_comm: Option<String>,
}

/// One local socket descriptor to match against observed Unix endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UdsSocketDescriptor {
    pub fd: u32,
    pub inode: u64,
}

/// Extract the kernel inode from a verbatim `socket:[inode]` readlink target.
/// Non-socket targets and malformed values return `None`.
#[must_use]
pub fn socket_descriptor_inode(target: &str) -> Option<u64> {
    let target = target.strip_suffix(" (deleted)").unwrap_or(target);
    target
        .strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

/// Resolve local Unix-socket descriptors to connected peer endpoints and
/// partner processes. Listening/unconnected sockets and descriptors without an
/// observed endpoint produce no link; links are deduplicated, sorted, and
/// bounded by [`MAX_UDS_PEER_LINKS`].
#[must_use]
pub fn resolve_uds_peer_links(
    local: &[UdsSocketDescriptor],
    observations: &[UdsSocketObservation],
) -> Vec<UdsPeerLink> {
    let mut links = Vec::new();
    for descriptor in local {
        let Some(observation) = observations
            .iter()
            .find(|observation| observation.inode == descriptor.inode)
        else {
            continue;
        };
        let Some(peer_inode) = observation.peer_inode else {
            continue;
        };
        let peer = observations
            .iter()
            .find(|candidate| candidate.inode == peer_inode);
        let peer_endpoint = observation
            .peer_endpoint
            .clone()
            .or_else(|| peer.and_then(|candidate| candidate.endpoint.clone()));
        links.push(UdsPeerLink {
            local_fd: descriptor.fd,
            local_inode: descriptor.inode,
            local_endpoint: observation.endpoint.clone(),
            peer_inode: Some(peer_inode),
            peer_endpoint,
            peer_pid: peer.and_then(|candidate| candidate.owner_pid),
            peer_comm: peer.and_then(|candidate| candidate.owner_comm.clone()),
        });
    }
    links.sort();
    links.dedup();
    links.truncate(MAX_UDS_PEER_LINKS);
    links
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_uds_peers_tests.rs"]
mod tests;
