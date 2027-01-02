//! Listener topology and port-conflict projection over browser rows.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::process_telemetry::ConnectionTransport;

use super::model::{
    PortBrowserSnapshot, PortConnectionRow, PortQueryAvailability, SocketScanFailure,
};
use super::order::compare_listener_rows;
use super::query::MAX_PORT_QUERY_LIMIT;

/// Kind of listener overlap detected on one transport and port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortConflictKind {
    /// Two listeners bind the same transport, family, and exact endpoint.
    DuplicateEndpoint,
    /// A wildcard bind and another listener overlap on the same transport,
    /// family, and port.
    WildcardOverlap,
    /// IPv4 and IPv6 wildcard binds share a port; whether this conflicts
    /// depends on the platform's `IPV6_V6ONLY` setting.
    CrossFamilyWildcardOverlap,
}

/// One pair of overlapping listeners on the same transport and port.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortConflict {
    /// Shared transport.
    pub transport: ConnectionTransport,
    /// Shared port.
    pub port: u16,
    /// Classified overlap kind.
    pub kind: PortConflictKind,
    /// First listener in deterministic sorted order.
    pub first: PortConnectionRow,
    /// Second listener in deterministic sorted order.
    pub second: PortConnectionRow,
}

/// Bounded listener topology with conflicts and source completeness.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListenerTopology {
    /// Listening rows in deterministic order, truncated to `limit_applied`.
    pub listeners: Vec<PortConnectionRow>,
    /// Total listening rows before truncation.
    pub total_listeners: usize,
    /// Conflicting listener pairs over the complete listener set, truncated to
    /// `limit_applied`.
    pub conflicts: Vec<PortConflict>,
    /// Total conflicting pairs before truncation.
    pub total_conflicts: usize,
    /// Effective bound applied to both lists.
    pub limit_applied: usize,
    /// Whether either list was truncated by the bound.
    pub truncated: bool,
    /// Availability verdict over all consulted sources.
    pub availability: PortQueryAvailability,
    /// Dominant evidence state over all consulted sources.
    pub evidence: DiagnosticEvidenceState,
    /// Typed failures for unreadable or partially readable members.
    pub failures: Vec<SocketScanFailure>,
}

impl PortBrowserSnapshot {
    /// Listener topology and port-conflict projection.
    #[must_use]
    pub fn listener_topology(&self, limit: usize) -> ListenerTopology {
        let projection = self.project();
        let (availability, evidence) = projection.availability();
        let limit_applied = limit.min(MAX_PORT_QUERY_LIMIT);
        let mut listeners: Vec<PortConnectionRow> = projection
            .rows
            .into_iter()
            .filter(PortConnectionRow::is_listener)
            .collect();
        listeners.sort_by(compare_listener_rows);
        let total_listeners = listeners.len();
        let mut conflicts = detect_port_conflicts(&listeners);
        let total_conflicts = conflicts.len();
        listeners.truncate(limit_applied);
        conflicts.truncate(limit_applied);
        let truncated = total_listeners > limit_applied || total_conflicts > limit_applied;
        ListenerTopology {
            listeners,
            total_listeners,
            conflicts,
            total_conflicts,
            limit_applied,
            truncated,
            availability,
            evidence,
            failures: projection.failures,
        }
    }
}

fn detect_port_conflicts(listeners: &[PortConnectionRow]) -> Vec<PortConflict> {
    let mut candidates: Vec<&PortConnectionRow> = listeners
        .iter()
        .filter(|row| row.connection.state.is_listening())
        .filter(|row| {
            row.connection
                .local
                .as_socket_addr()
                .is_some_and(|address| address.port() != 0)
        })
        .collect();
    candidates.sort_by(|left, right| compare_listener_rows(left, right));
    let mut conflicts = Vec::new();
    let mut start = 0;
    while start < candidates.len() {
        let transport = &candidates[start].connection.transport;
        let port = candidates[start]
            .connection
            .local
            .as_socket_addr()
            .map(|address| address.port());
        let mut end = start + 1;
        while end < candidates.len()
            && &candidates[end].connection.transport == transport
            && candidates[end]
                .connection
                .local
                .as_socket_addr()
                .map(|address| address.port())
                == port
        {
            end += 1;
        }
        for first in start..end {
            for second in (first + 1)..end {
                if let Some(kind) = port_conflict_kind(candidates[first], candidates[second]) {
                    conflicts.push(PortConflict {
                        transport: candidates[first].connection.transport.clone(),
                        port: port.unwrap_or_default(),
                        kind,
                        first: candidates[first].clone(),
                        second: candidates[second].clone(),
                    });
                }
            }
        }
        start = end;
    }
    conflicts
}

fn port_conflict_kind(
    first: &PortConnectionRow,
    second: &PortConnectionRow,
) -> Option<PortConflictKind> {
    if first.connection.transport != second.connection.transport {
        return None;
    }
    let first_address = first.connection.local.as_socket_addr()?;
    let second_address = second.connection.local.as_socket_addr()?;
    if first_address.port() == 0 || first_address.port() != second_address.port() {
        return None;
    }
    match (first_address.ip(), second_address.ip()) {
        (IpAddr::V4(left), IpAddr::V4(right)) if left == right => {
            Some(PortConflictKind::DuplicateEndpoint)
        }
        (IpAddr::V6(left), IpAddr::V6(right)) if left == right => {
            Some(PortConflictKind::DuplicateEndpoint)
        }
        (IpAddr::V4(left), IpAddr::V4(right))
            if left.is_unspecified() || right.is_unspecified() =>
        {
            Some(PortConflictKind::WildcardOverlap)
        }
        (IpAddr::V6(left), IpAddr::V6(right))
            if left.is_unspecified() || right.is_unspecified() =>
        {
            Some(PortConflictKind::WildcardOverlap)
        }
        (IpAddr::V4(left), IpAddr::V6(right))
            if left.is_unspecified() && right.is_unspecified() =>
        {
            Some(PortConflictKind::CrossFamilyWildcardOverlap)
        }
        (IpAddr::V6(left), IpAddr::V4(right))
            if left.is_unspecified() && right.is_unspecified() =>
        {
            Some(PortConflictKind::CrossFamilyWildcardOverlap)
        }
        _ => None,
    }
}
