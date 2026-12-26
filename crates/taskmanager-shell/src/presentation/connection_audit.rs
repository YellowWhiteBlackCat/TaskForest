//! Socket connection lifecycle audit presentation shared by frontends.
//!
//! The core tracker owns delta matching and event ordering; this module renders
//! the compact summary and bounded event rows without fabricating an event
//! before the first healthy baseline snapshot.

use taskforest_core::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionAuditEvent, ConnectionAuditEventKind, ConnectionTransport,
    ProcessConnection, SocketConnectionAuditHistory,
};
use taskmanager_application::i18n::t;

/// Maximum socket audit event rows rendered in one compact summary block.
pub const MAX_DISPLAYED_CONNECTION_AUDIT: usize = 4;

/// Stable transport spelling shared by connection rows and audit events.
#[must_use]
pub fn connection_transport_label(connection: &ProcessConnection) -> String {
    match (&connection.transport, &connection.family) {
        (ConnectionTransport::Tcp, ConnectionAddressFamily::Ipv6) => "TCP6".to_owned(),
        (ConnectionTransport::Udp, ConnectionAddressFamily::Ipv6) => "UDP6".to_owned(),
        (transport, _) => transport.to_string(),
    }
}

/// Render the connection audit summary: an explicit baseline line while only
/// the first snapshot exists, then cumulative counters for the folded deltas.
#[must_use]
pub fn connection_audit_summary(history: &SocketConnectionAuditHistory) -> Option<String> {
    if history.sampled_observations == 0 {
        return None;
    }
    let label = t("proc_insights.connection_audit");
    if history.sampled_observations <= 1 {
        return Some(format!(
            "{label}: {} · {} {}",
            t("proc_insights.connection_audit_sampling"),
            t("proc_insights.connection_active"),
            history.active_connections,
        ));
    }
    Some(format!(
        "{label}: {} {} · {} {} · {} {} · {} {}",
        t("proc_insights.connection_opened"),
        history.opened_total,
        t("proc_insights.connection_state_changes"),
        history.state_changed_total,
        t("proc_insights.connection_closed"),
        history.closed_total,
        t("proc_insights.connection_active"),
        history.active_connections,
    ))
}

/// Render one audit event as a compact signed line with endpoint attribution.
#[must_use]
pub fn connection_audit_event_text(event: &ConnectionAuditEvent) -> String {
    let transport = connection_transport_label(&event.connection);
    let connection = &event.connection;
    match event.kind {
        ConnectionAuditEventKind::Opened => format!(
            "+ {transport} {} → {} · {}",
            connection.local,
            connection.remote,
            event.state.as_str(),
        ),
        ConnectionAuditEventKind::StateChanged => {
            let previous = event.previous_state.unwrap_or(event.state);
            format!(
                "~ {transport} {} → {} · {} → {}",
                connection.local,
                connection.remote,
                previous.as_str(),
                event.state.as_str(),
            )
        }
        ConnectionAuditEventKind::Closed => {
            let previous = event.previous_state.unwrap_or(event.state);
            format!(
                "- {transport} {} → {} · {} {}",
                connection.local,
                connection.remote,
                t("proc_insights.connection_was"),
                previous.as_str(),
            )
        }
    }
}

/// Latest audit rows in reverse chronological order, bounded to the compact
/// display budget.
#[must_use]
pub fn connection_audit_rows(history: &SocketConnectionAuditHistory) -> Vec<String> {
    history
        .events
        .iter()
        .rev()
        .take(MAX_DISPLAYED_CONNECTION_AUDIT)
        .map(connection_audit_event_text)
        .collect()
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/connection_audit_tests.rs"]
mod tests;
