//! Orphaned IPC reclamation presentation shared by frontends.
//!
//! The core fold owns the deterministic candidate selection; this module
//! renders the bounded summary and resource rows without claiming a
//! zero-consumer verdict when the provider did not complete its scan.

use super::bytes;
use taskforest_core::core::metrics::{
    IpcReclaimResource, SemaphoreInventory, SysvShmSegment, orphan_ipc_reclamation,
};
use taskmanager_application::i18n::{more_rows_label, t};

/// Maximum orphan IPC candidates rendered as rows before the shared
/// more-rows marker carries the remainder.
pub const MAX_DISPLAYED_ORPHAN_IPC: usize = 4;

/// Render the orphan IPC count summary, or `None` when no reclaimable
/// resource was observed.
#[must_use]
pub fn orphan_ipc_reclamation_summary(
    sysv_shm: &[SysvShmSegment],
    semaphores: &SemaphoreInventory,
) -> Option<String> {
    let audit = orphan_ipc_reclamation(sysv_shm, semaphores);
    if audit.is_empty() {
        return None;
    }
    let mut summary = format!("{} {}", audit.candidates.len(), t("mem.orphan_candidates"));
    let reclaimable = audit.total_reclaimable_bytes();
    if reclaimable > 0 {
        summary.push_str(&format!(
            " · {} {}",
            bytes(reclaimable),
            t("mem.orphan_reclaimable")
        ));
    }
    if audit.truncated_count > 0 {
        summary.push_str(&format!(" · +{}", audit.truncated_count));
    }
    Some(summary)
}

/// Render bounded label/detail rows for each orphan IPC candidate.
#[must_use]
pub fn orphan_ipc_reclamation_rows(
    sysv_shm: &[SysvShmSegment],
    semaphores: &SemaphoreInventory,
) -> Vec<(String, String)> {
    let audit = orphan_ipc_reclamation(sysv_shm, semaphores);
    let mut rows: Vec<(String, String)> = audit
        .candidates
        .iter()
        .take(MAX_DISPLAYED_ORPHAN_IPC)
        .map(|candidate| match &candidate.resource {
            IpcReclaimResource::SysvSharedMemory { id, key } => (
                format!("sysv shm {id}"),
                format!(
                    "key {key} · {} · {}",
                    bytes(candidate.reclaimable_bytes.unwrap_or(0)),
                    t("mem.orphan_unattached")
                ),
            ),
            IpcReclaimResource::PosixSemaphore { name } => (
                format!("posix sem {name}"),
                t("mem.orphan_zero_consumers").to_owned(),
            ),
        })
        .collect();
    let hidden = audit
        .candidates
        .len()
        .saturating_sub(MAX_DISPLAYED_ORPHAN_IPC);
    if hidden > 0 {
        rows.push((t("mem.orphan_more").to_owned(), more_rows_label(hidden)));
    }
    rows
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/ipc_reclamation_tests.rs"]
mod tests;
