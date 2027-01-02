//! Renderer-neutral presentation of the shared port/connection browser
//! (DIAG-0904).
//!
//! NSH and the terminal host bind these rows and labels instead of formatting
//! raw provider fields. Unavailable or partial results keep their typed state,
//! failures and truncation visible; a confirmed no-match is only reported when
//! the shared core result says every consulted source was complete and
//! observed.

use taskforest_core::ProviderId;
use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::core::port_browser::{
    ListenerTopology, PortBrowserSnapshot, PortConflict, PortConnectionRow, PortQuery,
    PortQueryAvailability, PortQueryResult, SocketOwner, SocketScanFailure, SocketScanSource,
};
use taskmanager_application::i18n::{
    diagnostic_evidence_state_label, port_browser_availability_label,
    port_browser_conflict_kind_label, t,
};
use taskmanager_application::parity_workbench::{ParityCapability, ParityCapabilityProjection};

/// Bounded presentation rows for one port-browser query or topology view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortBrowserPresentation {
    pub summary: String,
    pub rows: Vec<String>,
    pub failures: Vec<String>,
    pub no_match: bool,
}

fn owner_label(owner: &SocketOwner) -> String {
    match owner {
        SocketOwner::Exact(key) => {
            t("port_browser.owner_exact").replace("{pid}", &key.pid().to_string())
        }
        SocketOwner::PidOnly(pid) => {
            t("port_browser.owner_pid_only").replace("{pid}", &pid.to_string())
        }
        SocketOwner::Unattributed => t("port_browser.owner_unattributed").to_owned(),
    }
}

fn process_label(process_name: Option<&str>) -> String {
    process_name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| t("proc.unknown_process"))
        .to_owned()
}

fn queue_suffix(row: &PortConnectionRow) -> String {
    match (row.send_queue_bytes(), row.recv_queue_bytes()) {
        (None, None) => String::new(),
        (send, recv) => t("port_browser.queue_suffix")
            .replace(
                "{tx}",
                &send.map_or_else(|| "-".to_owned(), |value| value.to_string()),
            )
            .replace(
                "{rx}",
                &recv.map_or_else(|| "-".to_owned(), |value| value.to_string()),
            ),
    }
}

fn attribution_suffix(row: &PortConnectionRow) -> String {
    let mut suffix = String::new();
    if let Some(service) = &row.service {
        let name = service
            .name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| service.id.as_ref().map(|id| id.as_str()))
            .unwrap_or_else(|| t("proc.unknown_process"));
        suffix.push_str(&t("port_browser.service_attribution").replace("{service}", name));
    }
    if let Some(container) = &row.container {
        let name = container
            .name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(container.container_id.as_str());
        suffix.push_str(&t("port_browser.container_attribution").replace("{container}", name));
    }
    suffix
}

fn row_text(row: &PortConnectionRow) -> String {
    let base = t("port_browser.row")
        .replace("{transport}", &row.connection.transport.to_string())
        .replace("{state}", row.connection.state.as_str())
        .replace("{local}", &row.connection.local.to_string())
        .replace("{remote}", &row.connection.remote.to_string())
        .replace("{owner}", &owner_label(&row.owner))
        .replace("{process}", &process_label(row.process_name.as_deref()));
    format!("{base}{}{}", queue_suffix(row), attribution_suffix(row))
}

fn conflict_text(conflict: &PortConflict) -> String {
    t("port_browser.conflict")
        .replace("{kind}", port_browser_conflict_kind_label(conflict.kind))
        .replace("{transport}", &conflict.transport.to_string())
        .replace("{port}", &conflict.port.to_string())
        .replace("{first}", &owner_label(&conflict.first.owner))
        .replace("{second}", &owner_label(&conflict.second.owner))
}

fn failure_source_label(source: &SocketScanSource) -> String {
    match source {
        SocketScanSource::Process {
            identity,
            process_name,
        } => t("port_browser.failure_process")
            .replace("{process}", &process_label(process_name.as_deref()))
            .replace("{pid}", &identity.pid.to_string()),
        SocketScanSource::HostListeners => t("port_browser.failure_host_listeners").to_owned(),
    }
}

fn failure_rows(failures: &[SocketScanFailure]) -> Vec<String> {
    failures
        .iter()
        .map(|failure| {
            t("port_browser.failure")
                .replace("{source}", &failure_source_label(&failure.source))
                .replace("{state}", diagnostic_evidence_state_label(failure.state))
        })
        .collect()
}

fn truncated_suffix(truncated: bool) -> &'static str {
    if truncated {
        t("port_browser.truncated_suffix")
    } else {
        ""
    }
}

/// Fold one shared port-browser query result into renderer-neutral rows.
#[must_use]
pub fn port_browser_presentation(result: &PortQueryResult) -> PortBrowserPresentation {
    let summary = t("port_browser.summary")
        .replace(
            "{availability}",
            port_browser_availability_label(result.availability),
        )
        .replace(
            "{evidence}",
            diagnostic_evidence_state_label(result.evidence),
        )
        .replace("{matched}", &result.rows.len().to_string())
        .replace("{total}", &result.total_matched.to_string())
        .replace("{truncated}", truncated_suffix(result.truncated));
    PortBrowserPresentation {
        summary,
        rows: result.rows.iter().map(row_text).collect(),
        failures: failure_rows(&result.failures),
        no_match: result.is_confirmed_no_match(),
    }
}

/// Fold one shared listener-topology view into renderer-neutral rows.
#[must_use]
pub fn port_browser_topology_presentation(topology: &ListenerTopology) -> PortBrowserPresentation {
    let summary = t("port_browser.topology_summary")
        .replace(
            "{availability}",
            port_browser_availability_label(topology.availability),
        )
        .replace(
            "{evidence}",
            diagnostic_evidence_state_label(topology.evidence),
        )
        .replace("{listeners}", &topology.total_listeners.to_string())
        .replace("{conflicts}", &topology.total_conflicts.to_string())
        .replace("{truncated}", truncated_suffix(topology.truncated));
    let mut rows: Vec<String> = topology.listeners.iter().map(row_text).collect();
    rows.extend(topology.conflicts.iter().map(conflict_text));
    let no_match = topology.listeners.is_empty()
        && topology.total_listeners == 0
        && !topology.truncated
        && topology.availability == PortQueryAvailability::Complete;
    PortBrowserPresentation {
        summary,
        rows,
        failures: failure_rows(&topology.failures),
        no_match,
    }
}

/// Project one observed socket-inventory snapshot into the shared parity
/// workbench vocabulary. The source is dropped whenever the snapshot is not
/// completely observed, so a partial or refused scan never claims a collector
/// result.
#[must_use]
pub fn port_browser_parity_projection(
    snapshot: &PortBrowserSnapshot,
    provider: Option<&ProviderId>,
) -> ParityCapabilityProjection {
    let result = snapshot.query(&PortQuery::new());
    if result.availability != PortQueryAvailability::Complete {
        return ParityCapabilityProjection::unavailable(
            ParityCapability::PortConnectionBrowser,
            result.evidence,
        );
    }
    let source =
        DiagnosticSourceIdentity::new("local", provider.map_or("unknown", ProviderId::as_str));
    let connections: usize = snapshot
        .processes
        .iter()
        .map(|process| process.network.connections.len())
        .sum();
    let listeners = snapshot
        .host_listeners
        .as_ref()
        .map_or(0, |host| host.listeners.len());
    let detail = t("port_browser.projection_detail")
        .replace("{processes}", &snapshot.processes.len().to_string())
        .replace("{connections}", &connections.to_string())
        .replace("{listeners}", &listeners.to_string());
    ParityCapabilityProjection::observed(ParityCapability::PortConnectionBrowser, source)
        .with_detail(detail)
}

#[cfg(test)]
#[path = "../../tests/headless/presentation_port_browser.rs"]
mod tests;
