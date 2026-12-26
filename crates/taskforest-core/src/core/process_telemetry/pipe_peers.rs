//! Cross-process anonymous pipe peer resolution from observed descriptors.
//!
//! Linux anonymous pipes share a kernel inode across every process holding
//! either end. A platform collector enumerates those descriptors with their
//! read/write role parsed from `fdinfo` flags; this module owns the pure
//! cross-reference that links one target process's pipe descriptors to the
//! other processes holding the same inode.

use serde::{Deserialize, Serialize};

/// Maximum peer links retained for one process's open-files projection.
pub const MAX_PIPE_PEER_LINKS: usize = 128;

/// Which end of an anonymous pipe a descriptor references.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum PipeEndpointRole {
    Read,
    Write,
    ReadWrite,
    /// The open access mode was absent or outside the recognized values.
    #[default]
    Unknown,
}

impl PipeEndpointRole {
    /// Stable machine token for diagnostics and presentation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::ReadWrite => "read_write",
            Self::Unknown => "unknown",
        }
    }
}

/// Parse a `/proc/<pid>/fdinfo/<fd>` octal `flags` value into the pipe
/// endpoint access mode. Linux stores `O_ACCMODE` in the low two bits.
#[must_use]
pub const fn pipe_endpoint_role_from_flags(flags: u32) -> PipeEndpointRole {
    match flags & 0b11 {
        0 => PipeEndpointRole::Read,
        1 => PipeEndpointRole::Write,
        2 => PipeEndpointRole::ReadWrite,
        _ => PipeEndpointRole::Unknown,
    }
}

/// Extract the kernel inode from a verbatim `pipe:[inode]` readlink target.
/// Non-pipe targets, named FIFOs, and malformed values return `None`.
#[must_use]
pub fn pipe_descriptor_inode(target: &str) -> Option<u64> {
    let target = target.strip_suffix(" (deleted)").unwrap_or(target);
    target
        .strip_prefix("pipe:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

/// One process descriptor holding an anonymous pipe inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PipeDescriptor {
    pub pid: u32,
    pub fd: u32,
    pub inode: u64,
    pub role: PipeEndpointRole,
}

/// One resolved cross-process link from a target process pipe descriptor to a
/// peer process descriptor holding the same inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PipePeerLink {
    pub inode: u64,
    pub local_fd: u32,
    pub local_role: PipeEndpointRole,
    pub peer_pid: u32,
    pub peer_fd: u32,
    pub peer_role: PipeEndpointRole,
}

/// Resolve target-process pipe descriptors to peer descriptors held by other
/// processes on the same inode. Same-process descriptors are not peer links;
/// the result is deduplicated, sorted by inode/local fd/peer pid/peer fd, and
/// bounded by [`MAX_PIPE_PEER_LINKS`].
#[must_use]
pub fn resolve_pipe_peer_links(target_pid: u32, holders: &[PipeDescriptor]) -> Vec<PipePeerLink> {
    let mut links = Vec::new();
    for local in holders.iter().filter(|holder| holder.pid == target_pid) {
        for peer in holders
            .iter()
            .filter(|holder| holder.pid != target_pid && holder.inode == local.inode)
        {
            links.push(PipePeerLink {
                inode: local.inode,
                local_fd: local.fd,
                local_role: local.role,
                peer_pid: peer.pid,
                peer_fd: peer.fd,
                peer_role: peer.role,
            });
        }
    }
    links.sort();
    links.dedup();
    links.truncate(MAX_PIPE_PEER_LINKS);
    links
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_pipe_peers_tests.rs"]
mod tests;
