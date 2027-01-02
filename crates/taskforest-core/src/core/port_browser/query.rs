//! Port/connection browser query filters, result model, and matching rules.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::process::container::ContainerMetadata;
use crate::core::process_telemetry::{
    ApplicationProtocol, ConnectionAddressFamily, ConnectionEndpoint, ConnectionState,
    ConnectionTransport, infer_application_protocol,
};

use super::model::{
    PortConnectionRow, PortQueryAvailability, SocketScanFailure, contains_case_insensitive,
};

/// Default bound on rows returned by one port-browser query.
pub const DEFAULT_PORT_QUERY_LIMIT: usize = 256;
/// Hard ceiling on rows returned by one port-browser query or topology view.
pub const MAX_PORT_QUERY_LIMIT: usize = 1_024;

/// Typed address criterion for the reverse address lookup.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum PortAddressQuery {
    /// Match either endpoint's IP address.
    Ip(IpAddr),
    /// Match a local-domain endpoint path.
    LocalPath(String),
    /// Match an opaque provider endpoint value.
    Opaque(String),
}

/// Search/filter criteria for the port/connection browser.
///
/// Scalar string filters match case-insensitively on substrings; an empty or
/// whitespace-only string is treated as no constraint. Multiple criteria are
/// folded with logical AND.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortQuery {
    /// Match either local or remote IP port.
    #[serde(default)]
    pub port: Option<u16>,
    /// Match the local IP port.
    #[serde(default)]
    pub local_port: Option<u16>,
    /// Match the remote IP port.
    #[serde(default)]
    pub remote_port: Option<u16>,
    /// Match either endpoint address.
    #[serde(default)]
    pub address: Option<PortAddressQuery>,
    /// Match the connection transport.
    #[serde(default)]
    pub transport: Option<ConnectionTransport>,
    /// Match the address family.
    #[serde(default)]
    pub family: Option<ConnectionAddressFamily>,
    /// Match the connection state.
    #[serde(default)]
    pub state: Option<ConnectionState>,
    /// Match the owning process PID (exact binding or PID-only hint).
    #[serde(default)]
    pub pid: Option<u32>,
    /// Match the process display name (case-insensitive substring).
    #[serde(default)]
    pub process_name: Option<String>,
    /// Match service id or name (case-insensitive substring).
    #[serde(default)]
    pub service: Option<String>,
    /// Match container id, name, or runtime label (case-insensitive substring).
    #[serde(default)]
    pub container: Option<String>,
    /// Match the inferred application protocol.
    #[serde(default)]
    pub application_protocol: Option<ApplicationProtocol>,
    /// Requested maximum row count; clamped to [`MAX_PORT_QUERY_LIMIT`].
    #[serde(default = "default_query_limit")]
    pub limit: usize,
}

const fn default_query_limit() -> usize {
    DEFAULT_PORT_QUERY_LIMIT
}

impl Default for PortQuery {
    fn default() -> Self {
        Self {
            port: None,
            local_port: None,
            remote_port: None,
            address: None,
            transport: None,
            family: None,
            state: None,
            pid: None,
            process_name: None,
            service: None,
            container: None,
            application_protocol: None,
            limit: DEFAULT_PORT_QUERY_LIMIT,
        }
    }
}

impl PortQuery {
    /// A query with no filters and the default row bound.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Effective row bound after clamping to [`MAX_PORT_QUERY_LIMIT`].
    #[must_use]
    pub fn effective_limit(&self) -> usize {
        self.limit.min(MAX_PORT_QUERY_LIMIT)
    }

    pub(super) fn matches(&self, row: &PortConnectionRow) -> bool {
        let local_address = row.connection.local.as_socket_addr();
        let remote_address = row.connection.remote.as_socket_addr();

        if let Some(port) = self.port {
            let matched = local_address.is_some_and(|address| address.port() == port)
                || remote_address.is_some_and(|address| address.port() == port);
            if !matched {
                return false;
            }
        }
        if let Some(port) = self.local_port
            && local_address.map(|address| address.port()) != Some(port)
        {
            return false;
        }
        if let Some(port) = self.remote_port
            && remote_address.map(|address| address.port()) != Some(port)
        {
            return false;
        }
        if let Some(address) = &self.address {
            let matched = endpoint_matches_address(&row.connection.local, address)
                || endpoint_matches_address(&row.connection.remote, address);
            if !matched {
                return false;
            }
        }
        if let Some(transport) = &self.transport
            && &row.connection.transport != transport
        {
            return false;
        }
        if let Some(family) = &self.family
            && &row.connection.family != family
        {
            return false;
        }
        if let Some(state) = self.state
            && row.connection.state != state
        {
            return false;
        }
        if let Some(pid) = self.pid
            && row.owner.pid() != Some(pid)
        {
            return false;
        }
        if let Some(needle) = self.process_name.as_deref() {
            let needle = needle.trim();
            if !needle.is_empty()
                && !row
                    .process_name
                    .as_deref()
                    .is_some_and(|name| contains_case_insensitive(name, needle))
            {
                return false;
            }
        }
        if let Some(needle) = self.service.as_deref() {
            let needle = needle.trim();
            if !needle.is_empty()
                && !row
                    .service
                    .as_ref()
                    .is_some_and(|service| service.matches(needle))
            {
                return false;
            }
        }
        if let Some(needle) = self.container.as_deref() {
            let needle = needle.trim();
            if !needle.is_empty()
                && !row
                    .container
                    .as_ref()
                    .is_some_and(|container| container_matches(container, needle))
            {
                return false;
            }
        }
        if let Some(protocol) = self.application_protocol
            && infer_application_protocol(&row.connection) != Some(protocol)
        {
            return false;
        }
        true
    }
}

/// One bounded query result with explicit completeness and truncation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortQueryResult {
    /// Matching rows in deterministic order, truncated to `limit_applied`.
    pub rows: Vec<PortConnectionRow>,
    /// Number of matching rows before the limit was applied.
    pub total_matched: usize,
    /// Effective row bound applied to this result.
    pub limit_applied: usize,
    /// Whether rows were omitted because `total_matched > limit_applied`.
    pub truncated: bool,
    /// Availability verdict over all consulted sources.
    pub availability: PortQueryAvailability,
    /// `Observed` only when every consulted source was healthy; otherwise the
    /// dominant failure state.
    pub evidence: DiagnosticEvidenceState,
    /// Typed failures for unreadable or partially readable members.
    pub failures: Vec<SocketScanFailure>,
}

impl PortQueryResult {
    /// True only when every consulted source was observed, nothing was
    /// truncated, and no row matched; unreadable or partial sources never
    /// count as a confirmed no-match.
    #[must_use]
    pub fn is_confirmed_no_match(&self) -> bool {
        self.rows.is_empty()
            && self.total_matched == 0
            && !self.truncated
            && self.availability == PortQueryAvailability::Complete
    }

    /// Whether some source failed while other sources were still readable.
    #[must_use]
    pub const fn is_partial(&self) -> bool {
        matches!(self.availability, PortQueryAvailability::Partial)
    }
}

fn endpoint_matches_address(endpoint: &ConnectionEndpoint, query: &PortAddressQuery) -> bool {
    match (endpoint, query) {
        (ConnectionEndpoint::Ip(address), PortAddressQuery::Ip(ip)) => address.ip() == *ip,
        (ConnectionEndpoint::Local { path }, PortAddressQuery::LocalPath(expected)) => {
            path == expected
        }
        (ConnectionEndpoint::Opaque { value }, PortAddressQuery::Opaque(expected)) => {
            value == expected
        }
        _ => false,
    }
}

fn container_matches(container: &ContainerMetadata, needle: &str) -> bool {
    contains_case_insensitive(&container.container_id, needle)
        || container
            .name
            .as_deref()
            .is_some_and(|name| contains_case_insensitive(name, needle))
        || contains_case_insensitive(container.runtime.display_label(), needle)
}
