//! Per-target process-insight history trackers.
//!
//! The shell store keeps one bounded history per derived insight domain for
//! the currently observed frozen process identity. Each tracker owns its own
//! baseline and reset semantics; this owner only routes the same projection
//! target identity into them.

use taskforest_core::core::process_telemetry::{
    MutexContentionProjection, MutexContentionTracker, ProcessIdentity,
    SocketConnectionAuditHistory, SocketConnectionAuditTracker, VmaSnapshotState,
    VmaSnapshotTracker,
};
use taskmanager_application::{ProcessInsightFacetState, ProjectedProcessInsights};

#[derive(Debug, Clone, Default)]
pub(crate) struct ProcessInsightTracking {
    vma_tracker: VmaSnapshotTracker,
    vma_state: Option<VmaSnapshotState>,
    mutex_tracker: MutexContentionTracker,
    mutex_projection: Option<MutexContentionProjection>,
    connection_audit_tracker: SocketConnectionAuditTracker,
    connection_audit_history: Option<SocketConnectionAuditHistory>,
}

impl ProcessInsightTracking {
    pub(crate) fn observe_projection(&mut self, projection: &ProjectedProcessInsights) {
        let identity = projection
            .target
            .authoritative_start_token()
            .map(|start_token| ProcessIdentity {
                pid: projection.target.pid,
                start_token,
            });
        let Some(identity) = identity else {
            self.reset();
            return;
        };
        match &projection.memory_maps {
            ProcessInsightFacetState::Current(maps) => {
                self.vma_state = self.vma_tracker.observe(identity, maps);
            }
            ProcessInsightFacetState::Pending | ProcessInsightFacetState::Unavailable(_) => {
                self.vma_tracker.reset();
                self.vma_state = None;
            }
        }
        match &projection.threads {
            ProcessInsightFacetState::Current(threads) => {
                self.mutex_projection = self.mutex_tracker.observe(identity, threads);
            }
            ProcessInsightFacetState::Pending | ProcessInsightFacetState::Unavailable(_) => {
                self.mutex_tracker.reset();
                self.mutex_projection = None;
            }
        }
        match &projection.network {
            ProcessInsightFacetState::Current(network) => {
                self.connection_audit_history =
                    self.connection_audit_tracker.observe(identity, network);
            }
            ProcessInsightFacetState::Pending | ProcessInsightFacetState::Unavailable(_) => {
                self.connection_audit_tracker.reset();
                self.connection_audit_history = None;
            }
        }
    }

    pub(crate) fn reset(&mut self) {
        self.vma_tracker.reset();
        self.vma_state = None;
        self.mutex_tracker.reset();
        self.mutex_projection = None;
        self.connection_audit_tracker.reset();
        self.connection_audit_history = None;
    }

    #[must_use]
    pub(crate) const fn vma_state(&self) -> Option<&VmaSnapshotState> {
        self.vma_state.as_ref()
    }

    #[must_use]
    pub(crate) const fn mutex_projection(&self) -> Option<&MutexContentionProjection> {
        self.mutex_projection.as_ref()
    }

    #[must_use]
    pub(crate) const fn connection_audit_history(&self) -> Option<&SocketConnectionAuditHistory> {
        self.connection_audit_history.as_ref()
    }
}
