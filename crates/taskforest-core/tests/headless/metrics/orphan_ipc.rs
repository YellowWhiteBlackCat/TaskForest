use super::*;
use crate::core::metrics::{
    IpcOrphanReason, IpcReclaimAction, IpcReclaimResource, PosixSemaphoreConsumers,
    SemaphoreInventory, SysvSemaphoreSet, SysvShmSegment, orphan_ipc_reclamation,
};

fn sysv_segment(id: i64, key: i64, attached_count: u64, size_bytes: u64) -> SysvShmSegment {
    SysvShmSegment {
        id,
        key,
        perms: 0o600,
        size_bytes,
        creator_pid: Some(4242),
        last_pid: Some(4242),
        attached_count,
    }
}

fn semaphore_inventory(
    posix_names: &[&str],
    consumers: Option<Vec<PosixSemaphoreConsumers>>,
) -> SemaphoreInventory {
    SemaphoreInventory {
        sysv: vec![SysvSemaphoreSet {
            key: 0x5a5a,
            id: 917_504,
            perms: 0o600,
            count: 3,
            creator_uid: 1000,
        }],
        posix_names: posix_names.iter().map(|name| (*name).to_owned()).collect(),
        posix_consumers: consumers,
    }
}

#[test]
fn orphan_audit_flags_unattached_sysv_shm_and_zero_consumer_semaphores() {
    let segments = vec![
        sysv_segment(100, 0, 0, 1024),
        sysv_segment(50, 0x42, 3, 4096),
        sysv_segment(75, 0x7, 0, 2048),
    ];
    let semaphores = semaphore_inventory(
        &["zzz", "aaa", "used"],
        Some(vec![
            PosixSemaphoreConsumers {
                name: "aaa".into(),
                pids: vec![],
            },
            PosixSemaphoreConsumers {
                name: "used".into(),
                pids: vec![11, 12],
            },
            PosixSemaphoreConsumers {
                name: "zzz".into(),
                pids: vec![],
            },
        ]),
    );
    let audit = orphan_ipc_reclamation(&segments, &semaphores);
    assert_eq!(audit.unattached_shm_count(), 2);
    assert_eq!(audit.zero_consumer_semaphore_count(), 2);
    assert_eq!(audit.total_reclaimable_bytes(), 1024 + 2048);
    assert_eq!(audit.truncated_count, 0);
    assert_eq!(
        audit
            .candidates
            .iter()
            .map(|candidate| (candidate.reason.as_str(), candidate.reclaim_action()))
            .collect::<Vec<_>>(),
        vec![
            (
                "unattached",
                IpcReclaimAction::RemoveSysvSharedMemory { id: 75 }
            ),
            (
                "unattached",
                IpcReclaimAction::RemoveSysvSharedMemory { id: 100 }
            ),
            (
                "zero_consumers",
                IpcReclaimAction::RemovePosixSemaphore { name: "aaa".into() }
            ),
            (
                "zero_consumers",
                IpcReclaimAction::RemovePosixSemaphore { name: "zzz".into() }
            ),
        ]
    );
    assert_eq!(audit.reclaim_actions().len(), 4);
    assert_eq!(
        audit.candidates[0].resource,
        IpcReclaimResource::SysvSharedMemory { id: 75, key: 0x7 }
    );
    assert_eq!(audit.candidates[2].reason, IpcOrphanReason::ZeroConsumers);
    assert_eq!(audit.candidates[2].reclaimable_bytes, None);
    assert_eq!(
        IpcReclaimAction::RemoveSysvSharedMemory { id: 75 }.as_str(),
        "remove_sysv_shared_memory"
    );
    assert_eq!(
        IpcReclaimAction::RemovePosixSemaphore { name: "aaa".into() }.as_str(),
        "remove_posix_semaphore"
    );
}

#[test]
fn unobserved_consumer_scan_never_claims_zero_consumer_semaphores() {
    let segments = vec![sysv_segment(10, 1, 1, 1024)];
    let semaphores = semaphore_inventory(&["guard"], None);
    let audit = orphan_ipc_reclamation(&segments, &semaphores);
    assert!(audit.is_empty());
    assert_eq!(audit.zero_consumer_semaphore_count(), 0);

    let empty_inventory = SemaphoreInventory::default();
    assert!(orphan_ipc_reclamation(&[], &empty_inventory).is_empty());
}

#[test]
fn orphan_audit_is_bounded_and_reports_the_omitted_remainder() {
    let segments: Vec<SysvShmSegment> = (0..(MAX_ORPHAN_IPC_CANDIDATES as i64 + 5))
        .map(|index| sysv_segment(index + 1, index, 0, 64))
        .collect();
    let audit = orphan_ipc_reclamation(&segments, &SemaphoreInventory::default());
    assert_eq!(audit.candidates.len(), MAX_ORPHAN_IPC_CANDIDATES);
    assert_eq!(audit.truncated_count, 5);
    assert!(!audit.is_empty());
    assert_eq!(
        audit.candidates[0].resource,
        IpcReclaimResource::SysvSharedMemory { id: 1, key: 0 }
    );
}
