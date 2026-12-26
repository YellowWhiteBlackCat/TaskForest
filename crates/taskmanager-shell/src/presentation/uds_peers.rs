//! Unix-domain socket peer association presentation shared by frontends.

use taskforest_core::core::process_telemetry::UdsPeerLink;
use taskmanager_application::i18n::{more_rows_label, t};

use super::missing_value;

/// Maximum Unix-socket peer links rendered inline before the shared more-rows
/// marker carries the remainder.
pub const MAX_DISPLAYED_UDS_PEER_LINKS: usize = 4;

fn local_endpoint(link: &UdsPeerLink) -> String {
    link.local_endpoint
        .clone()
        .unwrap_or_else(|| format!("socket:[{}]", link.local_inode))
}

fn peer_endpoint(link: &UdsPeerLink) -> String {
    if let Some(endpoint) = &link.peer_endpoint {
        return endpoint.clone();
    }
    link.peer_inode.map_or_else(
        || missing_value().to_owned(),
        |inode| format!("socket:[{inode}]"),
    )
}

fn peer_process(link: &UdsPeerLink) -> String {
    match (link.peer_pid, link.peer_comm.as_deref()) {
        (Some(pid), Some(comm)) => format!("pid {pid} ({comm})"),
        (Some(pid), None) => format!("pid {pid}"),
        (None, _) => missing_value().to_owned(),
    }
}

/// Render the compact Unix-socket peer count header, or `None` when no peer
/// association was observed.
#[must_use]
pub fn uds_peer_summary(links: &[UdsPeerLink]) -> Option<String> {
    if links.is_empty() {
        return None;
    }
    Some(format!(
        "{} · {}",
        t("proc_insights.uds_peers"),
        links.len()
    ))
}

/// Render bounded Unix-socket peer rows pairing the local descriptor endpoint
/// with the connected peer endpoint and partner process.
#[must_use]
pub fn uds_peer_rows(links: &[UdsPeerLink]) -> Vec<String> {
    let mut rows: Vec<String> = links
        .iter()
        .take(MAX_DISPLAYED_UDS_PEER_LINKS)
        .map(|link| {
            format!(
                "fd {} {} → {} · {} · inode {}",
                link.local_fd,
                local_endpoint(link),
                peer_endpoint(link),
                peer_process(link),
                link.local_inode,
            )
        })
        .collect();
    let hidden = links.len().saturating_sub(MAX_DISPLAYED_UDS_PEER_LINKS);
    if hidden > 0 {
        rows.push(more_rows_label(hidden));
    }
    rows
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/uds_peers_tests.rs"]
mod tests;
