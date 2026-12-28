//! Bounded recorded snapshot history and selection for full-system diffs.
//!
//! The frontend records each newly observed aggregate snapshot together with
//! its process set, optional service set, and source identity; this controller
//! owns the bounded ring and the selected base/target pair. The pure
//! differential rules stay in `taskforest-core`.

use std::sync::Arc;

use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::process::ProcessItem;
use taskforest_core::core::services::ServiceItem;
use taskforest_core::core::snapshot_diff::{
    SnapshotDiffDocument, SnapshotEndpoint, SystemSnapshotDiff, diff_system_snapshots,
};

use crate::trace_export::TraceExportSample;

/// Maximum recorded snapshots retained per session.
pub const MAX_SNAPSHOT_DIFF_SAMPLES: usize = 24;

/// One recorded observation retained for differential inspection.
#[derive(Clone, Debug)]
pub struct SnapshotDiffObservation {
    source: DiagnosticSourceIdentity,
    snapshot: Arc<SystemSnapshot>,
    processes: Arc<[ProcessItem]>,
    services: Option<Arc<[ServiceItem]>>,
}

impl SnapshotDiffObservation {
    #[must_use]
    pub fn new(
        source: DiagnosticSourceIdentity,
        snapshot: SystemSnapshot,
        processes: impl Into<Arc<[ProcessItem]>>,
        services: Option<Vec<ServiceItem>>,
    ) -> Self {
        Self {
            source,
            snapshot: Arc::new(snapshot),
            processes: processes.into(),
            services: services.map(Arc::from),
        }
    }

    #[must_use]
    pub fn timestamp_ms(&self) -> u64 {
        self.snapshot.timestamp_ms
    }

    #[must_use]
    pub fn process_count(&self) -> usize {
        self.processes.len()
    }

    #[must_use]
    pub const fn source(&self) -> &DiagnosticSourceIdentity {
        &self.source
    }

    #[must_use]
    pub fn snapshot(&self) -> &SystemSnapshot {
        &self.snapshot
    }

    #[must_use]
    pub fn processes(&self) -> &[ProcessItem] {
        &self.processes
    }

    #[must_use]
    pub fn services(&self) -> Option<&[ServiceItem]> {
        self.services.as_deref()
    }
}

/// Lightweight timeline point for timestamp controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapshotDiffPoint {
    pub timestamp_ms: u64,
    pub process_count: usize,
}

/// Bounded comparison history plus the base/target selection.
#[derive(Clone, Debug, Default)]
pub struct SnapshotDiffController {
    entries: Vec<SnapshotDiffObservation>,
    base_index: usize,
    target_index: usize,
    manual_selection: bool,
}

impl SnapshotDiffController {
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub fn points(&self) -> Vec<SnapshotDiffPoint> {
        self.entries
            .iter()
            .map(|entry| SnapshotDiffPoint {
                timestamp_ms: entry.timestamp_ms(),
                process_count: entry.process_count(),
            })
            .collect()
    }

    /// Whether a timestamp is already retained. Callers use this to avoid
    /// cloning an unchanged snapshot on every drain tick.
    #[must_use]
    pub fn contains_timestamp(&self, timestamp_ms: u64) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.timestamp_ms() == timestamp_ms)
    }

    #[must_use]
    pub const fn base_index(&self) -> usize {
        self.base_index
    }

    #[must_use]
    pub const fn target_index(&self) -> usize {
        self.target_index
    }

    #[must_use]
    pub fn base_timestamp_ms(&self) -> Option<u64> {
        self.entries
            .get(self.base_index)
            .map(SnapshotDiffObservation::timestamp_ms)
    }

    #[must_use]
    pub fn target_timestamp_ms(&self) -> Option<u64> {
        self.entries
            .get(self.target_index)
            .map(SnapshotDiffObservation::timestamp_ms)
    }

    /// Record one newly observed aggregate snapshot. A missing timestamp or
    /// an already recorded timestamp is ignored; the ring keeps the newest
    /// bound while preserving chronological order.
    pub fn record(&mut self, observation: SnapshotDiffObservation) -> bool {
        let timestamp_ms = observation.timestamp_ms();
        if timestamp_ms == 0
            || self
                .entries
                .iter()
                .any(|entry| entry.timestamp_ms() == timestamp_ms)
        {
            return false;
        }
        self.entries.push(observation);
        self.entries
            .sort_by_key(SnapshotDiffObservation::timestamp_ms);
        if self.entries.len() > MAX_SNAPSHOT_DIFF_SAMPLES {
            let excess = self.entries.len() - MAX_SNAPSHOT_DIFF_SAMPLES;
            self.entries.drain(..excess);
        }
        if self.manual_selection {
            let last = self.entries.len().saturating_sub(1);
            self.base_index = self.base_index.min(last);
            self.target_index = self.target_index.min(last);
        } else {
            self.target_index = self.entries.len().saturating_sub(1);
            self.base_index = self.target_index.saturating_sub(1);
        }
        true
    }

    /// Clear the retained history and selection.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.base_index = 0;
        self.target_index = 0;
        self.manual_selection = false;
    }

    /// Snapshot the retained ring as trace export samples in chronological
    /// order. The caller attaches the source identity and export target.
    #[must_use]
    pub fn trace_samples(&self) -> Vec<TraceExportSample> {
        self.entries
            .iter()
            .map(|entry| {
                TraceExportSample::new(
                    entry.timestamp_ms(),
                    (*entry.snapshot).clone(),
                    Arc::clone(&entry.processes),
                )
            })
            .collect()
    }

    #[must_use]
    pub fn diff(&self) -> Option<SystemSnapshotDiff> {
        let base = self.entries.get(self.base_index)?;
        let target = self.entries.get(self.target_index)?;
        let base_endpoint = endpoint_for(base);
        let target_endpoint = endpoint_for(target);
        Some(diff_system_snapshots(&base_endpoint, &target_endpoint))
    }

    /// The selected pair wrapped into the exported document schema.
    #[must_use]
    pub fn diff_document(&self) -> Option<SnapshotDiffDocument> {
        self.diff().map(SnapshotDiffDocument::from_diff)
    }

    /// Select one recorded base timestamp. Out-of-range and duplicate
    /// selections do not mutate the controller.
    pub fn select_base_timestamp(&mut self, timestamp_ms: u64) -> bool {
        let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.timestamp_ms() == timestamp_ms)
        else {
            return false;
        };
        if index == self.base_index && self.manual_selection {
            return false;
        }
        self.base_index = index;
        self.manual_selection = true;
        true
    }

    /// Select one recorded target timestamp.
    pub fn select_target_timestamp(&mut self, timestamp_ms: u64) -> bool {
        let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.timestamp_ms() == timestamp_ms)
        else {
            return false;
        };
        if index == self.target_index && self.manual_selection {
            return false;
        }
        self.target_index = index;
        self.manual_selection = true;
        true
    }

    /// Step the base selection one recorded timestamp in the given direction.
    pub fn step_base(&mut self, forward: bool) -> bool {
        let next = step_index(self.base_index, self.entries.len(), forward);
        if next == self.base_index {
            return false;
        }
        self.base_index = next;
        self.manual_selection = true;
        true
    }

    /// Step the target selection one recorded timestamp in the given direction.
    pub fn step_target(&mut self, forward: bool) -> bool {
        let next = step_index(self.target_index, self.entries.len(), forward);
        if next == self.target_index {
            return false;
        }
        self.target_index = next;
        self.manual_selection = true;
        true
    }

    /// Swap the selected base and target timestamps.
    pub fn swap(&mut self) -> bool {
        if self.base_index == self.target_index {
            return false;
        }
        std::mem::swap(&mut self.base_index, &mut self.target_index);
        self.manual_selection = true;
        true
    }
}

fn endpoint_for(entry: &SnapshotDiffObservation) -> SnapshotEndpoint<'_> {
    SnapshotEndpoint {
        source: entry.source(),
        timestamp_ms: entry.timestamp_ms(),
        snapshot: entry.snapshot(),
        processes: entry.processes(),
        services: entry.services(),
    }
}

fn step_index(index: usize, len: usize, forward: bool) -> usize {
    if len == 0 {
        return 0;
    }
    if forward {
        (index + 1).min(len - 1)
    } else {
        index.saturating_sub(1)
    }
}

#[cfg(test)]
#[path = "../tests/headless/application_snapshot_diff_tests.rs"]
mod tests;
