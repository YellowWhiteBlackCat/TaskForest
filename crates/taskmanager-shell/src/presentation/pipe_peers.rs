//! Cross-process anonymous pipe peer presentation shared by frontends.

use taskforest_core::core::process_telemetry::{PipeEndpointRole, PipePeerLink};
use taskmanager_application::i18n::{more_rows_label, t};

/// Maximum pipe peer links rendered inline before the shared more-rows marker
/// carries the remainder.
pub const MAX_DISPLAYED_PIPE_PEER_LINKS: usize = 4;

fn pipe_role_label(role: PipeEndpointRole) -> &'static str {
    match role {
        PipeEndpointRole::Read => t("proc_insights.pipe_role_read"),
        PipeEndpointRole::Write => t("proc_insights.pipe_role_write"),
        PipeEndpointRole::ReadWrite => t("proc_insights.pipe_role_read_write"),
        PipeEndpointRole::Unknown => t("proc_insights.pipe_role_unknown"),
    }
}

/// Render the compact pipe peer count header, or `None` when no cross-process
/// peer link was observed.
#[must_use]
pub fn pipe_peer_summary(links: &[PipePeerLink]) -> Option<String> {
    if links.is_empty() {
        return None;
    }
    Some(format!(
        "{} · {}",
        t("proc_insights.pipe_peers"),
        links.len()
    ))
}

/// Render bounded pipe peer link rows with local and peer fd roles plus the
/// shared kernel pipe inode.
#[must_use]
pub fn pipe_peer_rows(links: &[PipePeerLink]) -> Vec<String> {
    let mut rows: Vec<String> = links
        .iter()
        .take(MAX_DISPLAYED_PIPE_PEER_LINKS)
        .map(|link| {
            format!(
                "fd {} [{}] → pid {} fd {} [{}] · inode {}",
                link.local_fd,
                pipe_role_label(link.local_role),
                link.peer_pid,
                link.peer_fd,
                pipe_role_label(link.peer_role),
                link.inode,
            )
        })
        .collect();
    let hidden = links.len().saturating_sub(MAX_DISPLAYED_PIPE_PEER_LINKS);
    if hidden > 0 {
        rows.push(more_rows_label(hidden));
    }
    rows
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/pipe_peers_tests.rs"]
mod tests;
