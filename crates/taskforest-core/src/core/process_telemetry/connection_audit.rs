//! Socket connection lifecycle audit from consecutive snapshot deltas.
//!
//! A connection is correlated across observations by its provider key when
//! available, otherwise by its transport, address family, and endpoint pair.
//! The first healthy snapshot establishes a baseline with no events; later
//! snapshots emit bounded open, state-change, and close events. Unhealthy,
//! timestampless, duplicate, or rolled-back observations never invent events.

use std::collections::{HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::core::device_state::DeviceStatus;

use super::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionProviderKey, ConnectionState,
    ConnectionTransport, ProcessConnection, ProcessIdentity, ProcessNetworkSnapshot,
};

/// Maximum socket lifecycle events retained in one tracker history.
pub const MAX_CONNECTION_AUDIT_EVENTS: usize = 128;

/// Kind of a socket lifecycle delta event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionAuditEventKind {
    /// A connection appeared that was not present in the previous snapshot.
    Opened,
    /// A correlated connection changed its protocol lifecycle state.
    StateChanged,
    /// A previously observed connection disappeared from the snapshot.
    Closed,
}

impl ConnectionAuditEventKind {
    /// Stable machine token for diagnostics and presentation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Opened => "opened",
            Self::StateChanged => "state_changed",
            Self::Closed => "closed",
        }
    }
}

/// One socket lifecycle delta observed between two healthy snapshots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectionAuditEvent {
    /// Monotonic sequence number within the tracker lifetime.
    pub sequence: u64,
    /// Observation instant of the snapshot that produced this event.
    pub observed_at_ms: u64,
    /// Lifecycle transition kind.
    pub kind: ConnectionAuditEventKind,
    /// State of the correlated connection in the previous snapshot, when any.
    pub previous_state: Option<ConnectionState>,
    /// Connection facts from the snapshot that produced this event.
    pub connection: ProcessConnection,
    /// Connection state at the snapshot that produced this event.
    pub state: ConnectionState,
}

/// Bounded socket lifecycle audit history for one process identity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SocketConnectionAuditHistory {
    /// Instant of the latest healthy snapshot folded into this history.
    pub observed_at_ms: Option<u64>,
    /// Healthy snapshot count, including the baseline observation.
    pub sampled_observations: u64,
    /// Connections present in the latest healthy snapshot.
    pub active_connections: usize,
    /// Total opened events emitted since the baseline.
    pub opened_total: u64,
    /// Total state-change events emitted since the baseline.
    pub state_changed_total: u64,
    /// Total closed events emitted since the baseline.
    pub closed_total: u64,
    /// Chronological retained events, capped at [`MAX_CONNECTION_AUDIT_EVENTS`].
    pub events: Vec<ConnectionAuditEvent>,
}

impl SocketConnectionAuditHistory {
    /// Whether any event has been recorded since the baseline.
    #[must_use]
    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    /// Total events emitted since the baseline, including evicted ones.
    #[must_use]
    pub fn total_events(&self) -> u64 {
        self.opened_total
            .saturating_add(self.state_changed_total)
            .saturating_add(self.closed_total)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ConnectionAuditKey {
    Provider(ConnectionProviderKey),
    Endpoints {
        transport: ConnectionTransport,
        family: ConnectionAddressFamily,
        local: ConnectionEndpoint,
        remote: ConnectionEndpoint,
    },
}

fn audit_key(connection: &ProcessConnection) -> ConnectionAuditKey {
    match &connection.provider_key {
        Some(key) => ConnectionAuditKey::Provider(key.clone()),
        None => ConnectionAuditKey::Endpoints {
            transport: connection.transport.clone(),
            family: connection.family.clone(),
            local: connection.local.clone(),
            remote: connection.remote.clone(),
        },
    }
}

fn next_event(
    sequence: &mut u64,
    observed_at_ms: u64,
    kind: ConnectionAuditEventKind,
    previous_state: Option<ConnectionState>,
    connection: &ProcessConnection,
    state: ConnectionState,
) -> ConnectionAuditEvent {
    let current = sequence.saturating_add(1);
    *sequence = current;
    ConnectionAuditEvent {
        sequence: current,
        observed_at_ms,
        kind,
        previous_state,
        connection: connection.clone(),
        state,
    }
}

fn diff_connections(
    previous: &[ProcessConnection],
    current: &[ProcessConnection],
    observed_at_ms: u64,
    sequence: &mut u64,
) -> Vec<ConnectionAuditEvent> {
    let mut previous_by_key: HashMap<ConnectionAuditKey, VecDeque<usize>> = HashMap::new();
    for (index, connection) in previous.iter().enumerate() {
        previous_by_key
            .entry(audit_key(connection))
            .or_default()
            .push_back(index);
    }
    let mut matched = vec![false; previous.len()];
    let mut events = Vec::new();
    for connection in current {
        let prior_index = previous_by_key
            .get_mut(&audit_key(connection))
            .and_then(VecDeque::pop_front);
        match prior_index {
            Some(index) => {
                matched[index] = true;
                let prior = &previous[index];
                if prior.state != connection.state {
                    events.push(next_event(
                        sequence,
                        observed_at_ms,
                        ConnectionAuditEventKind::StateChanged,
                        Some(prior.state),
                        connection,
                        connection.state,
                    ));
                }
            }
            None => events.push(next_event(
                sequence,
                observed_at_ms,
                ConnectionAuditEventKind::Opened,
                None,
                connection,
                connection.state,
            )),
        }
    }
    for (index, prior) in previous.iter().enumerate() {
        if !matched[index] {
            events.push(next_event(
                sequence,
                observed_at_ms,
                ConnectionAuditEventKind::Closed,
                Some(prior.state),
                prior,
                prior.state,
            ));
        }
    }
    events
}

/// Bounded single-identity tracker producing socket lifecycle audit events.
#[derive(Debug, Clone, Default)]
pub struct SocketConnectionAuditTracker {
    identity: Option<ProcessIdentity>,
    last_observed_ms: Option<u64>,
    previous: Vec<ProcessConnection>,
    next_sequence: u64,
    history: SocketConnectionAuditHistory,
}

impl SocketConnectionAuditTracker {
    /// Observe one network snapshot for `identity`.
    ///
    /// Returns `None` and clears history for missing timestamps or unhealthy
    /// snapshots. Duplicate and older timestamps leave the current history
    /// unchanged. A new identity starts a fresh baseline.
    pub fn observe(
        &mut self,
        identity: ProcessIdentity,
        snapshot: &ProcessNetworkSnapshot,
    ) -> Option<SocketConnectionAuditHistory> {
        let Some(now_ms) = snapshot.state.last_success_ms else {
            self.reset();
            return None;
        };
        if snapshot.state.status != DeviceStatus::Healthy {
            self.reset();
            return None;
        }
        let current = snapshot.connections.clone();
        if self.identity != Some(identity) {
            self.reset();
            self.identity = Some(identity);
            self.last_observed_ms = Some(now_ms);
            self.previous = current;
            self.history = SocketConnectionAuditHistory {
                observed_at_ms: Some(now_ms),
                sampled_observations: 1,
                active_connections: self.previous.len(),
                ..SocketConnectionAuditHistory::default()
            };
            return Some(self.history.clone());
        }
        let Some(previous_ms) = self.last_observed_ms else {
            self.reset();
            return None;
        };
        if now_ms <= previous_ms {
            return Some(self.history.clone());
        }
        let events = diff_connections(&self.previous, &current, now_ms, &mut self.next_sequence);
        for event in events {
            match event.kind {
                ConnectionAuditEventKind::Opened => {
                    self.history.opened_total = self.history.opened_total.saturating_add(1);
                }
                ConnectionAuditEventKind::StateChanged => {
                    self.history.state_changed_total =
                        self.history.state_changed_total.saturating_add(1);
                }
                ConnectionAuditEventKind::Closed => {
                    self.history.closed_total = self.history.closed_total.saturating_add(1);
                }
            }
            self.history.events.push(event);
        }
        if self.history.events.len() > MAX_CONNECTION_AUDIT_EVENTS {
            let excess = self.history.events.len() - MAX_CONNECTION_AUDIT_EVENTS;
            self.history.events.drain(..excess);
        }
        self.history.observed_at_ms = Some(now_ms);
        self.history.sampled_observations = self.history.sampled_observations.saturating_add(1);
        self.history.active_connections = current.len();
        self.previous = current;
        self.last_observed_ms = Some(now_ms);
        Some(self.history.clone())
    }

    /// Latest audit history, or `None` before any healthy observation.
    #[must_use]
    pub fn history(&self) -> Option<&SocketConnectionAuditHistory> {
        self.last_observed_ms?;
        Some(&self.history)
    }

    /// Drop the baseline, previous snapshot, events, and counters.
    pub fn reset(&mut self) {
        self.identity = None;
        self.last_observed_ms = None;
        self.previous.clear();
        self.next_sequence = 0;
        self.history = SocketConnectionAuditHistory::default();
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_connection_audit_tests.rs"]
mod tests;
