//! Snapshot availability and pure projections into shared core shapes.
//!
//! [`MacosProcessFactsSnapshot`] owns overall completeness, identity
//! validation, and lossless-enough projection into the file-occupation
//! reverse-lookup snapshot and the port/connection browser snapshot.

use serde::{Deserialize, Serialize};

use crate::core::device_state::{DeviceState, DeviceStatus};
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::file_occupation::{
    FileHandleObservation, FileLockEntry, FileLockInventory, FileOccupationScanStatus,
    FileOccupationScanSummary, FileOccupationSnapshot, OccupationProcessIdentity,
    ProcessFileObservation, ProcessMountView,
};
use crate::core::port_browser::{PortBrowserSnapshot, ProcessSocketInventory};
use crate::core::process::identity::ProcessLiveKey;
use crate::core::process_telemetry::{ProcessIdentity, ProcessNetworkSnapshot};

use super::bounds::MacosProcessFactsBounds;
use super::model::{
    MacosFileLockFact, MacosOpenFileFact, MacosProcessIdentity, MacosProcessIdentityError,
    MacosSocketFact, MacosSourceOutcome, MacosSourceSnapshot,
};
use super::order::{sort_file_lock_facts, sort_open_file_facts, sort_socket_facts};

/// Overall completeness of a macOS process-facts snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacosProcessFactsAvailability {
    /// Every source was observed completely.
    Complete,
    /// Some source was observed while another failed or was partial.
    Partial,
    /// No source was usable or the identity failed validation.
    Unavailable,
}

impl MacosProcessFactsAvailability {
    /// Stable machine token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Partial => "partial",
            Self::Unavailable => "unavailable",
        }
    }
}

/// One process's macOS open-files, sockets, and locks snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacosProcessFactsSnapshot {
    /// Caller-supplied observation instant in milliseconds.
    #[serde(default)]
    pub observed_at_ms: Option<u64>,
    /// Exact process identity bound to PID + start token.
    pub identity: MacosProcessIdentity,
    /// Open file descriptor source.
    pub open_files: MacosSourceSnapshot<MacosOpenFileFact>,
    /// Socket/connection source.
    pub sockets: MacosSourceSnapshot<MacosSocketFact>,
    /// File-lock source.
    pub locks: MacosSourceSnapshot<MacosFileLockFact>,
}

impl MacosProcessFactsSnapshot {
    /// Assemble a snapshot, sort every source deterministically, and clamp rows
    /// to the default ceilings.
    #[must_use]
    pub fn new(
        observed_at_ms: Option<u64>,
        identity: MacosProcessIdentity,
        open_files: MacosSourceSnapshot<MacosOpenFileFact>,
        sockets: MacosSourceSnapshot<MacosSocketFact>,
        locks: MacosSourceSnapshot<MacosFileLockFact>,
    ) -> Self {
        Self {
            observed_at_ms,
            identity,
            open_files,
            sockets,
            locks,
        }
        .bounded(MacosProcessFactsBounds::default())
    }

    /// Sort every source and clamp rows/paths to the supplied bounds.
    #[must_use]
    pub fn bounded(mut self, bounds: MacosProcessFactsBounds) -> Self {
        let bounds = bounds.hardened();
        sort_open_file_facts(&mut self.open_files.rows);
        sort_socket_facts(&mut self.sockets.rows);
        sort_file_lock_facts(&mut self.locks.rows);
        self.open_files.enforce_row_bound(bounds.max_open_files);
        self.sockets.enforce_row_bound(bounds.max_sockets);
        self.locks.enforce_row_bound(bounds.max_locks);
        self
    }

    /// Validate the snapshot identity, failing closed on zero PID/token.
    pub fn validate_identity(&self) -> Result<ProcessLiveKey, MacosProcessIdentityError> {
        self.identity.live_key()
    }

    /// Validate the snapshot identity against an expected identity.
    pub fn validate_against(
        &self,
        expected: ProcessIdentity,
    ) -> Result<ProcessLiveKey, MacosProcessIdentityError> {
        self.identity.validate_against(expected)
    }

    /// Overall completeness verdict across all three sources.
    #[must_use]
    pub fn availability(&self) -> MacosProcessFactsAvailability {
        if self.validate_identity().is_err() {
            return MacosProcessFactsAvailability::Unavailable;
        }
        let outcomes = [
            self.open_files.outcome,
            self.sockets.outcome,
            self.locks.outcome,
        ];
        if !outcomes.iter().any(|outcome| outcome.is_available()) {
            return MacosProcessFactsAvailability::Unavailable;
        }
        let complete = outcomes.iter().all(|outcome| outcome.is_observed())
            && !self.open_files.is_partial()
            && !self.sockets.is_partial()
            && !self.locks.is_partial();
        if complete {
            MacosProcessFactsAvailability::Complete
        } else {
            MacosProcessFactsAvailability::Partial
        }
    }

    /// Whether every source was completely observed and empty.
    #[must_use]
    pub fn is_confirmed_empty(&self) -> bool {
        self.validate_identity().is_ok()
            && self.open_files.is_empty_observed()
            && self.sockets.is_empty_observed()
            && self.locks.is_empty_observed()
    }

    /// Project into the shared file-occupation reverse-lookup snapshot.
    ///
    /// Fails closed on identity validation. Partial open-file/lock sources keep
    /// their observed rows while marking the scan truncated so a reverse lookup
    /// stays explicitly partial instead of claiming complete coverage.
    pub fn project_file_occupation(
        &self,
    ) -> Result<FileOccupationSnapshot, MacosProcessIdentityError> {
        let live_key = self.validate_identity()?;
        let identity = OccupationProcessIdentity::new(
            live_key.pid(),
            Some(live_key.start_token()),
            self.identity.process_name.clone(),
        );
        let open_state = self.open_files.evidence_state();
        let mut handles: Vec<FileHandleObservation> = Vec::new();
        let mut skipped_handles = 0_u64;
        if self.open_files.is_available() {
            for fact in &self.open_files.rows {
                if let Some(handle) = fact.to_handle_observation() {
                    handles.push(handle);
                } else {
                    skipped_handles = skipped_handles.saturating_add(1);
                }
            }
        }
        handles.sort_by(handle_sort_key);
        let open_partial = self.open_files.is_partial();
        let mut omitted_handles = skipped_handles;
        if open_partial {
            omitted_handles = omitted_handles
                .saturating_add(self.open_files.malformed_lines as u64)
                .saturating_add(u64::from(self.open_files.truncated));
        }
        let locks_state = self.locks.evidence_state();
        let mut lock_entries: Vec<FileLockEntry> = if self.locks.is_available() {
            self.locks
                .rows
                .iter()
                .map(MacosFileLockFact::to_file_lock_entry)
                .collect()
        } else {
            Vec::new()
        };
        lock_entries.sort();
        let degraded = open_partial || self.locks.is_partial();
        let scan = FileOccupationScanSummary {
            performed: true,
            root_state: DiagnosticEvidenceState::Observed,
            status: if degraded {
                FileOccupationScanStatus::Truncated
            } else {
                FileOccupationScanStatus::Complete
            },
            processes_scanned: 1,
            handles_scanned: handles.len(),
            omitted_processes: 0,
            omitted_handles,
            truncated_paths: 0,
        };
        let process = ProcessFileObservation {
            identity,
            mount: ProcessMountView::default(),
            state: open_state,
            handles,
            omitted_handles,
        };
        Ok(FileOccupationSnapshot {
            observed_at_ms: self.observed_at_ms,
            processes: vec![process],
            locks: FileLockInventory {
                state: locks_state,
                entries: lock_entries,
            },
            scan,
        })
    }

    /// Project into the shared port/connection browser snapshot.
    ///
    /// Fails closed on identity validation. A permission/system-restricted,
    /// unsupported, or malformed socket source becomes a typed non-healthy
    /// process network state, so the browser reports a failure rather than a
    /// confirmed empty list. Partial rows remain projected and the native
    /// snapshot keeps the exact partial provenance.
    pub fn project_port_browser(&self) -> Result<PortBrowserSnapshot, MacosProcessIdentityError> {
        let live_key = self.validate_identity()?;
        let state = source_device_state(self.sockets.outcome, self.observed_at_ms);
        let connections = if self.sockets.is_available() {
            self.sockets
                .rows
                .iter()
                .map(|fact| fact.connection.clone())
                .collect()
        } else {
            Vec::new()
        };
        let network = ProcessNetworkSnapshot {
            state,
            connections,
            ..ProcessNetworkSnapshot::default()
        };
        let inventory = ProcessSocketInventory {
            identity: live_key.identity(),
            process_name: self.identity.process_name.clone(),
            service: None,
            container: None,
            network,
        };
        Ok(PortBrowserSnapshot {
            observed_at_ms: self.observed_at_ms,
            processes: vec![inventory],
            host_listeners: None,
        })
    }
}

fn source_device_state(outcome: MacosSourceOutcome, observed_at_ms: Option<u64>) -> DeviceState {
    match outcome {
        MacosSourceOutcome::Observed
        | MacosSourceOutcome::ObservedEmpty
        | MacosSourceOutcome::Partial => DeviceState {
            status: DeviceStatus::Healthy,
            last_success_ms: observed_at_ms,
        },
        MacosSourceOutcome::PermissionDenied | MacosSourceOutcome::SystemProcessRestricted => {
            DeviceState {
                status: DeviceStatus::PermissionDenied,
                last_success_ms: None,
            }
        }
        MacosSourceOutcome::Unsupported => DeviceState {
            status: DeviceStatus::Unsupported,
            last_success_ms: None,
        },
        MacosSourceOutcome::Malformed => DeviceState {
            status: DeviceStatus::MissingTool,
            last_success_ms: None,
        },
    }
}

fn handle_sort_key(
    left: &FileHandleObservation,
    right: &FileHandleObservation,
) -> std::cmp::Ordering {
    left.handle
        .cmp(&right.handle)
        .then_with(|| left.kind.cmp(&right.kind))
        .then_with(|| left.raw_target.cmp(&right.raw_target))
        .then_with(|| left.normalized_path.cmp(&right.normalized_path))
        .then_with(|| left.ghost.cmp(&right.ghost))
        .then_with(|| left.state.cmp(&right.state))
}
