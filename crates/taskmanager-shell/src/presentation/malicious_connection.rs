//! Malicious-connection presentation shared by frontends.
//!
//! The core audit owns the bounded, deterministic heuristic fold; this module
//! renders the compact summary without fabricating a threat from absent
//! connection facts.

use taskforest_core::core::process_telemetry::{
    MaliciousConnectionKind, malicious_connection_audit,
};
use taskmanager_application::i18n::t;

/// Render the connection threat summary, or `None` when the audit observed no
/// suspicious endpoint or port.
#[must_use]
pub fn malicious_connection_summary(
    connections: &[taskforest_core::core::process_telemetry::ProcessConnection],
) -> Option<String> {
    let findings = malicious_connection_audit(connections);
    if findings.is_empty() {
        return None;
    }
    let suspicious_ports = findings
        .iter()
        .filter(|finding| finding.kind == MaliciousConnectionKind::SuspiciousPort)
        .count();
    let unspecified_endpoints = findings
        .iter()
        .filter(|finding| finding.kind == MaliciousConnectionKind::UnspecifiedEndpoint)
        .count();
    Some(format!(
        "{}: {} · {} {} · {} {}",
        t("proc_insights.connection_threats"),
        findings.len(),
        t("proc_insights.suspicious_ports"),
        suspicious_ports,
        t("proc_insights.unspecified_endpoints"),
        unspecified_endpoints,
    ))
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/malicious_connection_tests.rs"]
mod tests;
