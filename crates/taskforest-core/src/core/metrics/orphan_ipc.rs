//! Orphaned IPC resource detection and typed reclamation candidates.
//!
//! The audit folds only definitive observations: a System V shared-memory
//! segment whose kernel attachment count is zero, and a POSIX named
//! semaphore present in the shared-memory root whose bounded process-map
//! scan completed with zero consumer PIDs. An unobserved or truncated
//! consumer scan never produces a zero-consumer claim.

use serde::{Deserialize, Serialize};

use super::{SemaphoreInventory, SysvShmSegment};

/// Maximum reclamation candidates carried by one audit.
pub const MAX_ORPHAN_IPC_CANDIDATES: usize = 32;

/// Stable identity of one reclaimable IPC resource.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IpcReclaimResource {
    SysvSharedMemory { id: i64, key: i64 },
    PosixSemaphore { name: String },
}

/// Why the audit classified a resource as reclaimable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IpcOrphanReason {
    /// System V shared-memory segment with zero attached processes.
    Unattached,
    /// POSIX named semaphore with zero observed consumer processes.
    ZeroConsumers,
}

impl IpcOrphanReason {
    /// Stable machine token for diagnostics and presentation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unattached => "unattached",
            Self::ZeroConsumers => "zero_consumers",
        }
    }
}

/// One orphaned IPC resource candidate and its typed reclaim identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcReclaimCandidate {
    pub resource: IpcReclaimResource,
    pub reason: IpcOrphanReason,
    /// Bytes recoverable when the resource is released, when the resource
    /// owns a byte quantity. Named semaphores carry `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reclaimable_bytes: Option<u64>,
}

/// Typed reclamation operation requested for one candidate. The audit never
/// performs the syscall itself; frontends surface the operation as an explicit
/// typed action rather than fabricating a successful cleanup.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum IpcReclaimAction {
    RemoveSysvSharedMemory { id: i64 },
    RemovePosixSemaphore { name: String },
}

impl IpcReclaimAction {
    /// Stable machine token for diagnostics.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::RemoveSysvSharedMemory { .. } => "remove_sysv_shared_memory",
            Self::RemovePosixSemaphore { .. } => "remove_posix_semaphore",
        }
    }
}

impl IpcReclaimCandidate {
    /// The typed reclamation operation that would release this resource.
    #[must_use]
    pub fn reclaim_action(&self) -> IpcReclaimAction {
        match &self.resource {
            IpcReclaimResource::SysvSharedMemory { id, .. } => {
                IpcReclaimAction::RemoveSysvSharedMemory { id: *id }
            }
            IpcReclaimResource::PosixSemaphore { name } => {
                IpcReclaimAction::RemovePosixSemaphore { name: name.clone() }
            }
        }
    }
}

/// Bounded orphaned IPC reclamation audit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrphanIpcReclamation {
    #[serde(default)]
    pub candidates: Vec<IpcReclaimCandidate>,
    /// Observed candidates omitted by the deterministic bound.
    #[serde(default)]
    pub truncated_count: u64,
}

impl OrphanIpcReclamation {
    /// Whether the audit found no candidates and omitted no remainder.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.candidates.is_empty() && self.truncated_count == 0
    }

    /// Number of unattached System V shared-memory candidates.
    #[must_use]
    pub fn unattached_shm_count(&self) -> usize {
        self.candidates
            .iter()
            .filter(|candidate| candidate.reason == IpcOrphanReason::Unattached)
            .count()
    }

    /// Number of zero-consumer POSIX semaphore candidates.
    #[must_use]
    pub fn zero_consumer_semaphore_count(&self) -> usize {
        self.candidates
            .iter()
            .filter(|candidate| candidate.reason == IpcOrphanReason::ZeroConsumers)
            .count()
    }

    /// Sum of byte-bearing reclaimable resources carried by the audit.
    #[must_use]
    pub fn total_reclaimable_bytes(&self) -> u64 {
        self.candidates
            .iter()
            .filter_map(|candidate| candidate.reclaimable_bytes)
            .fold(0_u64, u64::saturating_add)
    }

    /// Typed reclamation operations for every carried candidate in audit
    /// order.
    #[must_use]
    pub fn reclaim_actions(&self) -> Vec<IpcReclaimAction> {
        self.candidates
            .iter()
            .map(IpcReclaimCandidate::reclaim_action)
            .collect()
    }
}

/// Fold observed IPC inventories into bounded reclamation candidates.
/// System V segments are ordered by id; POSIX semaphore names are ordered
/// lexicographically. A names-only POSIX inventory without a completed
/// consumer scan yields no semaphore candidates.
#[must_use]
pub fn orphan_ipc_reclamation(
    sysv_shm: &[SysvShmSegment],
    semaphores: &SemaphoreInventory,
) -> OrphanIpcReclamation {
    let mut candidates = Vec::new();
    let mut segments: Vec<&SysvShmSegment> = sysv_shm.iter().collect();
    segments.sort_by_key(|segment| segment.id);
    for segment in segments {
        if segment.attached_count == 0 {
            candidates.push(IpcReclaimCandidate {
                resource: IpcReclaimResource::SysvSharedMemory {
                    id: segment.id,
                    key: segment.key,
                },
                reason: IpcOrphanReason::Unattached,
                reclaimable_bytes: Some(segment.size_bytes),
            });
        }
    }
    if let Some(consumers) = &semaphores.posix_consumers {
        let mut names = semaphores.posix_names.clone();
        names.sort();
        names.dedup();
        for name in names {
            let consumed = consumers
                .iter()
                .any(|entry| entry.name == name && !entry.pids.is_empty());
            if !consumed {
                candidates.push(IpcReclaimCandidate {
                    resource: IpcReclaimResource::PosixSemaphore { name },
                    reason: IpcOrphanReason::ZeroConsumers,
                    reclaimable_bytes: None,
                });
            }
        }
    }
    let truncated_count = candidates.len().saturating_sub(MAX_ORPHAN_IPC_CANDIDATES) as u64;
    candidates.truncate(MAX_ORPHAN_IPC_CANDIDATES);
    OrphanIpcReclamation {
        candidates,
        truncated_count,
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/metrics/orphan_ipc.rs"]
mod tests;
