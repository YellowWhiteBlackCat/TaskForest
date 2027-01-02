//! Pure projection of browser input into normalized rows and availability.

use crate::core::device_state::{DeviceState, DeviceStatus};
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::failure::FailureKind;
use crate::core::process::identity::ProcessLiveKey;
use crate::core::process_telemetry::{ConnectionEndpoint, ConnectionState, ProcessConnection};

use super::model::{
    PortBrowserSnapshot, PortConnectionRow, PortQueryAvailability, SocketOwner, SocketRowOrigin,
    SocketScanFailure, SocketScanSource,
};
use super::order::{compare_rows, failure_sort_key};
use super::query::{PortAddressQuery, PortQuery, PortQueryResult};

pub(super) struct Projection {
    pub(super) rows: Vec<PortConnectionRow>,
    pub(super) failures: Vec<SocketScanFailure>,
    readable_sources: usize,
    failed_sources: usize,
    had_sources: bool,
}

impl Projection {
    pub(super) fn availability(&self) -> (PortQueryAvailability, DiagnosticEvidenceState) {
        if !self.had_sources || self.readable_sources == 0 {
            let state = dominant_failure_state(&self.failures)
                .unwrap_or(DiagnosticEvidenceState::MissingObservation);
            return (PortQueryAvailability::Unavailable, state);
        }
        if self.failed_sources > 0 {
            let state = dominant_failure_state(&self.failures)
                .unwrap_or(DiagnosticEvidenceState::MissingObservation);
            return (PortQueryAvailability::Partial, state);
        }
        (
            PortQueryAvailability::Complete,
            DiagnosticEvidenceState::Observed,
        )
    }
}

impl PortBrowserSnapshot {
    /// Query the browser with typed filters and an explicit bounded result.
    #[must_use]
    pub fn query(&self, query: &PortQuery) -> PortQueryResult {
        let projection = self.project();
        let (availability, evidence) = projection.availability();
        let limit_applied = query.effective_limit();
        let mut matched: Vec<PortConnectionRow> = projection
            .rows
            .into_iter()
            .filter(|row| query.matches(row))
            .collect();
        let total_matched = matched.len();
        matched.sort_by(compare_rows);
        matched.truncate(limit_applied);
        let truncated = total_matched > limit_applied;
        PortQueryResult {
            rows: matched,
            total_matched,
            limit_applied,
            truncated,
            availability,
            evidence,
            failures: projection.failures,
        }
    }

    /// Reverse lookup by IP port across both local and remote endpoints.
    #[must_use]
    pub fn lookup_by_port(&self, port: u16, limit: usize) -> PortQueryResult {
        self.query(&PortQuery {
            port: Some(port),
            limit,
            ..PortQuery::default()
        })
    }

    /// Reverse lookup by address across both local and remote endpoints.
    #[must_use]
    pub fn lookup_by_address(&self, address: PortAddressQuery, limit: usize) -> PortQueryResult {
        self.query(&PortQuery {
            address: Some(address),
            limit,
            ..PortQuery::default()
        })
    }

    pub(super) fn project(&self) -> Projection {
        let mut rows = Vec::new();
        let mut failures = Vec::new();
        let mut readable_sources = 0_usize;
        let mut failed_sources = 0_usize;
        let had_sources = !self.processes.is_empty() || self.host_listeners.is_some();

        for process in &self.processes {
            let network_state = source_evidence(process.network.state);
            let live_key = ProcessLiveKey::new(process.identity.pid, process.identity.start_token);
            let failure_state = if network_state != DiagnosticEvidenceState::Observed {
                Some(network_state)
            } else if live_key.is_none() {
                Some(DiagnosticEvidenceState::MissingObservation)
            } else {
                None
            };
            if network_state == DiagnosticEvidenceState::Observed {
                readable_sources += 1;
            }
            if let Some(state) = failure_state {
                failed_sources += 1;
                failures.push(SocketScanFailure {
                    source: SocketScanSource::Process {
                        identity: process.identity,
                        process_name: process.process_name.clone(),
                    },
                    state,
                });
            }
            let owner = match live_key {
                Some(key) => SocketOwner::Exact(key),
                None if process.identity.pid > 0 => SocketOwner::PidOnly(process.identity.pid),
                None => SocketOwner::Unattributed,
            };
            for connection in &process.network.connections {
                rows.push(PortConnectionRow {
                    connection: connection.clone(),
                    owner: owner.clone(),
                    process_name: process.process_name.clone(),
                    service: process.service.clone(),
                    container: process.container.clone(),
                    origin: SocketRowOrigin::ProcessConnection,
                    source_state: network_state,
                });
            }
        }

        if let Some(host) = &self.host_listeners {
            let host_state = source_evidence(host.state);
            if host_state == DiagnosticEvidenceState::Observed {
                readable_sources += 1;
            } else {
                failed_sources += 1;
                failures.push(SocketScanFailure {
                    source: SocketScanSource::HostListeners,
                    state: host_state,
                });
            }
            let process_listeners: Vec<usize> = rows
                .iter()
                .enumerate()
                .filter(|(_, row)| {
                    row.origin == SocketRowOrigin::ProcessConnection
                        && row.connection.state.is_listening()
                })
                .map(|(index, _)| index)
                .collect();
            for socket in &host.listeners {
                let owner = match socket.pid.filter(|pid| *pid > 0) {
                    Some(pid) => SocketOwner::PidOnly(pid),
                    None => SocketOwner::Unattributed,
                };
                let host_row = PortConnectionRow {
                    connection: ProcessConnection {
                        transport: socket.transport.clone(),
                        family: socket.family.clone(),
                        local: socket.local.clone(),
                        remote: ConnectionEndpoint::Unspecified,
                        state: ConnectionState::Listen,
                        provider_key: None,
                        rtt_ms: None,
                        send_queue_bytes: None,
                        recv_queue_bytes: None,
                    },
                    owner,
                    process_name: socket.process_name.clone(),
                    service: None,
                    container: None,
                    origin: SocketRowOrigin::HostListener,
                    source_state: host_state,
                };
                if let Some(index) = process_listeners
                    .iter()
                    .copied()
                    .find(|index| same_listener_socket(&rows[*index], &host_row))
                {
                    if rows[index].process_name.is_none() {
                        rows[index].process_name = host_row.process_name;
                    }
                } else {
                    rows.push(host_row);
                }
            }
        }

        failures.sort_by_key(failure_sort_key);
        Projection {
            rows,
            failures,
            readable_sources,
            failed_sources,
            had_sources,
        }
    }
}

fn source_evidence(state: DeviceState) -> DiagnosticEvidenceState {
    if state.status == DeviceStatus::Healthy && state.last_success_ms.is_none() {
        DiagnosticEvidenceState::MissingObservation
    } else {
        DiagnosticEvidenceState::from_device_state(state)
    }
}

fn same_listener_socket(process_row: &PortConnectionRow, host_row: &PortConnectionRow) -> bool {
    if process_row.origin != SocketRowOrigin::ProcessConnection
        || host_row.origin != SocketRowOrigin::HostListener
    {
        return false;
    }
    if process_row.connection.transport != host_row.connection.transport
        || process_row.connection.family != host_row.connection.family
        || process_row.connection.local != host_row.connection.local
    {
        return false;
    }
    match (process_row.owner.pid(), host_row.owner.pid()) {
        (Some(process_pid), Some(host_pid)) => process_pid == host_pid,
        (_, None) => true,
        (None, Some(_)) => false,
    }
}

fn dominant_failure_state(failures: &[SocketScanFailure]) -> Option<DiagnosticEvidenceState> {
    let representative = |state: DiagnosticEvidenceState| match state {
        DiagnosticEvidenceState::Observed => None,
        DiagnosticEvidenceState::MissingObservation => Some(FailureKind::IdentityChanged),
        DiagnosticEvidenceState::PermissionDenied => Some(FailureKind::PermissionDenied),
        DiagnosticEvidenceState::Unsupported => Some(FailureKind::Unsupported),
        DiagnosticEvidenceState::ExternalBlocked => Some(FailureKind::TemporarilyUnavailable),
    };
    failures
        .iter()
        .filter_map(|failure| representative(failure.state))
        .fold(None, |current, candidate| {
            Some(FailureKind::strongest(current, candidate))
        })
        .map(DiagnosticEvidenceState::from_failure_kind)
}
