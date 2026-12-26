//! Memory system-telemetry domain collector.
//!
//! Owns `LinuxMemoryTelemetryCollector`, which keeps a private sysinfo refresh
//! and used-memory rate baseline separate from other domains.

use std::path::Path;
use std::time::{Duration, Instant};

use sysinfo::System;
use taskforest_core::core::metrics::{
    FdPoolReadout, FileLockReadout, MessageQueueInventory, PosixSemaphoreConsumers,
    PosixShmSegment, SemaphoreInventory, SharedMemoryCrossAudit, SysvMessageQueue,
    SysvSemaphoreSet, SysvShmSegment,
};
use taskforest_core::{
    FailureKind, MemoryMetrics, MemoryTelemetryObservation, ProviderId, SourceOutcome, SourceStatus,
};

use super::{LinuxSystemDomainCollector, SourceQuality, source_quality, sysinfo_failure};
use crate::engine::collector::compute::{MemoryCollectionState, collect_memory, memory_sources};

/// Upper bound on SysV segments carried by one observation.
const MAX_SYSV_SHM_SEGMENTS: usize = 256;

/// Cross-process shared-memory scan cadence shared with the process map
/// freshness window.
const SHARED_MEMORY_AUDIT_REFRESH: Duration = Duration::from_secs(5);

mod shared_memory;
use shared_memory::collect_shared_memory_scan;

/// Memory-only Linux collector with a private sysinfo refresh and rate state.
pub(crate) struct LinuxMemoryTelemetryCollector {
    /// `None` when sysinfo could not open its OS handles at construction.
    system: Option<System>,
    construction_failure: Option<FailureKind>,
    previous_used: Option<(u64, Instant)>,
    previous_swap_activity: Option<super::super::compute::SwapActivitySample>,
    previous_direct_scan: Option<super::super::compute::VmstatCounterSample>,
    previous_compact_stall: Option<super::super::compute::VmstatCounterSample>,
    previous_thp_fault_alloc: Option<super::super::compute::VmstatCounterSample>,
    last_value: Option<(MemoryMetrics, u64)>,
    last_sysv_shm: Vec<SysvShmSegment>,
    last_posix_shm: Vec<PosixShmSegment>,
    last_fd_pool: Option<FdPoolReadout>,
    last_msg_queues: MessageQueueInventory,
    last_semaphores: SemaphoreInventory,
    last_file_locks: Vec<FileLockReadout>,
    last_shared_memory_audit: SharedMemoryCrossAudit,
    last_posix_semaphore_consumers: Option<Vec<PosixSemaphoreConsumers>>,
    last_shared_memory_scan: Option<Instant>,
}

impl LinuxMemoryTelemetryCollector {
    #[must_use]
    pub(crate) fn new() -> Self {
        let (system, construction_failure) = match System::new() {
            Ok(system) => (Some(system), None),
            Err(error) => (None, Some(sysinfo_failure(&error))),
        };
        Self {
            system,
            construction_failure,
            previous_used: None,
            previous_swap_activity: None,
            previous_direct_scan: None,
            previous_compact_stall: None,
            previous_thp_fault_alloc: None,
            last_value: None,
            last_sysv_shm: Vec::new(),
            last_posix_shm: Vec::new(),
            last_fd_pool: None,
            last_msg_queues: MessageQueueInventory::default(),
            last_semaphores: SemaphoreInventory::default(),
            last_file_locks: Vec::new(),
            last_shared_memory_audit: SharedMemoryCrossAudit::default(),
            last_posix_semaphore_consumers: None,
            last_shared_memory_scan: None,
        }
    }

    pub(crate) fn observe(&mut self, now: Instant, now_ms: u64) -> MemoryTelemetryObservation {
        <Self as LinuxSystemDomainCollector>::observe(self, now, now_ms)
    }
}

impl Default for LinuxMemoryTelemetryCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxSystemDomainCollector for LinuxMemoryTelemetryCollector {
    type Observation = MemoryTelemetryObservation;

    fn observe(&mut self, now: Instant, now_ms: u64) -> Self::Observation {
        let Some(system) = self.system.as_mut() else {
            let failure = self
                .construction_failure
                .unwrap_or(FailureKind::ProviderFault);
            return MemoryTelemetryObservation::unavailable(
                failure,
                vec![SourceStatus {
                    provider: ProviderId::borrowed(memory_sources::SYSINFO_PROVIDER),
                    outcome: SourceOutcome::Unavailable(failure),
                    item_count: 0,
                }],
            )
            .with_sysv_shm_segments(self.last_sysv_shm.clone())
            .with_posix_shm_segments(self.last_posix_shm.clone())
            .with_fd_pool(self.last_fd_pool)
            .with_msg_queues(self.last_msg_queues.clone())
            .with_semaphores(self.last_semaphores.clone())
            .with_file_locks(self.last_file_locks.clone())
            .with_shared_memory_cross_audit(self.last_shared_memory_audit.clone());
        };
        let shared_memory_audit = if self
            .last_shared_memory_scan
            .is_none_or(|last| now.saturating_duration_since(last) >= SHARED_MEMORY_AUDIT_REFRESH)
        {
            let scan = collect_shared_memory_scan(Path::new("/proc"));
            self.last_shared_memory_audit = scan.cross_audit.clone();
            self.last_posix_semaphore_consumers = scan.posix_semaphore_consumers;
            self.last_shared_memory_scan = Some(now);
            scan.cross_audit
        } else {
            self.last_shared_memory_audit.clone()
        };
        system.refresh_memory();
        let mut snapshot = collect_memory(
            system,
            MemoryCollectionState {
                previous_used: &mut self.previous_used,
                previous_swap_activity: &mut self.previous_swap_activity,
                previous_direct_scan: &mut self.previous_direct_scan,
                previous_compact_stall: &mut self.previous_compact_stall,
                previous_thp_fault_alloc: &mut self.previous_thp_fault_alloc,
                now,
                now_ms,
            },
        );
        let segments = collect_sysv_shm_segments(Path::new("/proc"));
        let posix_shm = collect_posix_shm_segments(Path::new("/dev/shm"));
        let fd_pool = collect_fd_pool(Path::new("/proc"));
        let msg_queues = collect_msg_queues(Path::new("/proc"), Path::new("/dev/mqueue"));
        let mut semaphores = collect_semaphores(Path::new("/proc"), Path::new("/dev/shm"));
        semaphores.posix_consumers = self.last_posix_semaphore_consumers.clone();
        let file_locks = collect_file_locks(Path::new("/proc"));
        if let Some((previous, _)) = &self.last_value {
            snapshot.value.retain_previous_observations(previous);
        }
        let quality = source_quality(&snapshot.sources);
        match quality {
            SourceQuality::Current => {
                self.last_value = Some((snapshot.value.clone(), now_ms));
                self.last_sysv_shm.clone_from(&segments);
                self.last_posix_shm.clone_from(&posix_shm);
                self.last_fd_pool = fd_pool;
                self.last_msg_queues.clone_from(&msg_queues);
                self.last_semaphores.clone_from(&semaphores);
                self.last_file_locks.clone_from(&file_locks);
                MemoryTelemetryObservation::current(snapshot.value, now_ms, snapshot.sources)
                    .with_sysv_shm_segments(segments)
                    .with_posix_shm_segments(posix_shm)
                    .with_fd_pool(fd_pool)
                    .with_msg_queues(msg_queues)
                    .with_semaphores(semaphores)
                    .with_file_locks(file_locks)
                    .with_shared_memory_cross_audit(shared_memory_audit.clone())
            }
            SourceQuality::Partial(failure) => {
                self.last_value = Some((snapshot.value.clone(), now_ms));
                self.last_sysv_shm.clone_from(&segments);
                self.last_posix_shm.clone_from(&posix_shm);
                self.last_fd_pool = fd_pool;
                self.last_msg_queues.clone_from(&msg_queues);
                self.last_semaphores.clone_from(&semaphores);
                self.last_file_locks.clone_from(&file_locks);
                MemoryTelemetryObservation::partial(
                    snapshot.value,
                    now_ms,
                    failure,
                    snapshot.sources,
                )
                .with_sysv_shm_segments(segments)
                .with_posix_shm_segments(posix_shm)
                .with_fd_pool(fd_pool)
                .with_msg_queues(msg_queues)
                .with_semaphores(semaphores)
                .with_file_locks(file_locks)
                .with_shared_memory_cross_audit(shared_memory_audit)
            }
            SourceQuality::Unavailable(failure) => self.last_value.as_ref().map_or_else(
                || {
                    MemoryTelemetryObservation::unavailable(failure, snapshot.sources.clone())
                        .with_sysv_shm_segments(self.last_sysv_shm.clone())
                        .with_posix_shm_segments(self.last_posix_shm.clone())
                        .with_fd_pool(self.last_fd_pool)
                        .with_msg_queues(self.last_msg_queues.clone())
                        .with_semaphores(self.last_semaphores.clone())
                        .with_file_locks(self.last_file_locks.clone())
                        .with_shared_memory_cross_audit(self.last_shared_memory_audit.clone())
                },
                |(last_value, last_success_ms)| {
                    MemoryTelemetryObservation::stale(
                        last_value.clone(),
                        *last_success_ms,
                        failure,
                        snapshot.sources.clone(),
                    )
                    .with_sysv_shm_segments(self.last_sysv_shm.clone())
                    .with_posix_shm_segments(self.last_posix_shm.clone())
                    .with_fd_pool(self.last_fd_pool)
                    .with_msg_queues(self.last_msg_queues.clone())
                    .with_semaphores(self.last_semaphores.clone())
                    .with_file_locks(self.last_file_locks.clone())
                    .with_shared_memory_cross_audit(self.last_shared_memory_audit.clone())
                },
            ),
        }
    }
}

/// Upper bound on file locks carried by one observation.
const MAX_FILE_LOCKS: usize = 256;

/// Read active kernel file locks from `<proc_root>/locks`. Absent
/// or malformed tables yield an empty inventory — uncollected,
/// never a fabricated "no locks" claim beyond what the kernel
/// table itself reports.
fn collect_file_locks(proc_root: &Path) -> Vec<FileLockReadout> {
    let Ok(text) = std::fs::read_to_string(proc_root.join("locks")) else {
        return Vec::new();
    };
    parse_file_locks(&text)
}

fn parse_file_locks(text: &str) -> Vec<FileLockReadout> {
    let mut locks: Vec<FileLockReadout> = text
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            // Leading token is the lock id (`1:`); blocked-lock
            // continuation rows carry the same shape.
            let _id = fields.next()?;
            let lock_type = fields.next()?.to_owned();
            let lock_class = fields.next()?.to_owned();
            let mode = fields.next()?.to_owned();
            let pid = fields.next()?.parse::<u32>().ok()?;
            let device_inode = fields.next()?.to_owned();
            let start = fields.next()?.parse::<u64>().ok()?;
            let end_token = fields.next()?;
            let end = if end_token == "EOF" {
                None
            } else {
                Some(end_token.parse::<u64>().ok()?)
            };
            Some(FileLockReadout {
                lock_type,
                lock_class,
                mode,
                pid,
                device_inode,
                start,
                end,
            })
        })
        .collect();
    locks.sort_by(|left, right| {
        (left.pid, &left.device_inode, left.start).cmp(&(
            right.pid,
            &right.device_inode,
            right.start,
        ))
    });
    locks.truncate(MAX_FILE_LOCKS);
    locks
}

/// Upper bound on System V semaphore sets carried by one observation.
const MAX_SYSV_SEMAPHORES: usize = 256;

/// Upper bound on POSIX semaphore names carried by one observation.
const MAX_POSIX_SEMAPHORES: usize = 256;

/// Collect the named-semaphore inventory: System V sets from
/// `<proc_root>/sysvipc/sem` and POSIX names (`sem.*` entries) from
/// the shared-memory root. Absent lanes stay empty — uncollected,
/// never fabricated zeroes.
fn collect_semaphores(proc_root: &Path, shm_root: &Path) -> SemaphoreInventory {
    let sysv = std::fs::read_to_string(proc_root.join("sysvipc/sem"))
        .map(|text| parse_sysvipc_sem_table(&text))
        .unwrap_or_default();
    SemaphoreInventory {
        sysv,
        posix_names: collect_posix_sem_names(shm_root),
        posix_consumers: None,
    }
}

fn collect_posix_sem_names(shm_root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(shm_root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .strip_prefix("sem.")
                .map(ToOwned::to_owned)
        })
        .collect();
    names.sort();
    names.truncate(MAX_POSIX_SEMAPHORES);
    names
}

fn parse_sysvipc_sem_table(text: &str) -> Vec<SysvSemaphoreSet> {
    let mut sets: Vec<SysvSemaphoreSet> = text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let key = fields.next()?.parse::<i64>().ok()?;
            let id = fields.next()?.parse::<i64>().ok()?;
            let perms = fields.next()?.parse::<u32>().ok()?;
            let count = fields.next()?.parse::<u64>().ok()?;
            let _uid = fields.next()?;
            let _gid = fields.next()?;
            let creator_uid = fields.next()?.parse::<u32>().ok()?;
            Some(SysvSemaphoreSet {
                key,
                id,
                perms,
                count,
                creator_uid,
            })
        })
        .collect();
    sets.sort_by_key(|set| set.id);
    sets.truncate(MAX_SYSV_SEMAPHORES);
    sets
}

/// Upper bound on System V queues carried by one observation.
const MAX_SYSV_MSG_QUEUES: usize = 256;

/// Upper bound on POSIX queue names carried by one observation.
const MAX_POSIX_MSG_QUEUES: usize = 256;

/// Collect the message-queue inventory: System V queues from
/// `<proc_root>/sysvipc/msg`, kernel ceilings from
/// `<proc_root>/sys/kernel/msg*`, and POSIX queue names from the
/// mqueue filesystem root. Absent lanes stay empty/`None` —
/// uncollected, never fabricated zeroes.
fn collect_msg_queues(proc_root: &Path, mqueue_root: &Path) -> MessageQueueInventory {
    let sysv = std::fs::read_to_string(proc_root.join("sysvipc/msg"))
        .map(|text| parse_sysvipc_msg_table(&text))
        .unwrap_or_default();
    let read_limit = |file: &str| {
        std::fs::read_to_string(proc_root.join("sys/kernel").join(file))
            .map(|text| text.trim().parse::<u64>().ok())
            .ok()
            .flatten()
    };
    let posix_names = collect_posix_msg_names(mqueue_root);
    MessageQueueInventory {
        sysv,
        posix_names,
        max_queues: read_limit("msgmni"),
        max_bytes: read_limit("msgmnb"),
        max_msg_bytes: read_limit("msgmax"),
    }
}

fn collect_posix_msg_names(mqueue_root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(mqueue_root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.truncate(MAX_POSIX_MSG_QUEUES);
    names
}

fn parse_sysvipc_msg_table(text: &str) -> Vec<SysvMessageQueue> {
    let mut queues: Vec<SysvMessageQueue> = text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let key = fields.next()?.parse::<i64>().ok()?;
            let id = fields.next()?.parse::<i64>().ok()?;
            let perms = fields.next()?.parse::<u32>().ok()?;
            let bytes = fields.next()?.parse::<u64>().ok()?;
            let depth = fields.next()?.parse::<u64>().ok()?;
            let last_sender = fields.next().and_then(|value| value.parse::<i32>().ok())?;
            let last_receiver = fields.next().and_then(|value| value.parse::<i32>().ok())?;
            let creator_uid = fields.next()?.parse::<u32>().ok()?;
            Some(SysvMessageQueue {
                key,
                id,
                perms,
                bytes,
                depth,
                last_sender_pid: (last_sender != 0).then_some(last_sender),
                last_receiver_pid: (last_receiver != 0).then_some(last_receiver),
                creator_uid,
            })
        })
        .collect();
    queues.sort_by_key(|queue| queue.id);
    queues.truncate(MAX_SYSV_MSG_QUEUES);
    queues
}

/// Read system-wide file-descriptor pool occupancy from
/// `<proc_root>/sys/fs/file-nr` (allocated, unused, maximum).
/// Absent or malformed tables yield `None` — uncollected, never a
/// fabricated zero pool.
fn collect_fd_pool(proc_root: &Path) -> Option<FdPoolReadout> {
    let text = std::fs::read_to_string(proc_root.join("sys/fs/file-nr")).ok()?;
    parse_fd_pool(&text)
}

fn parse_fd_pool(text: &str) -> Option<FdPoolReadout> {
    let mut fields = text.split_whitespace();
    let allocated = fields.next()?.parse::<u64>().ok()?;
    let unused = fields.next()?.parse::<u64>().ok()?;
    let max = fields.next()?.parse::<u64>().ok()?;
    Some(FdPoolReadout {
        allocated,
        unused,
        max,
    })
}

/// Parse `/proc/sysvipc/shm` under one proc root into the bounded
/// SysV segment inventory (sorted by segment id). Unreadable or
/// absent tables yield an empty inventory — uncollected, never a
/// fabricated "zero segments" claim. Kernel pid 0 records no pid.
fn collect_sysv_shm_segments(proc_root: &Path) -> Vec<SysvShmSegment> {
    let Ok(text) = std::fs::read_to_string(proc_root.join("sysvipc/shm")) else {
        return Vec::new();
    };
    parse_sysv_shm_table(&text)
}

fn parse_sysv_shm_table(text: &str) -> Vec<SysvShmSegment> {
    let mut segments: Vec<SysvShmSegment> = text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let key = fields.next()?.parse::<i64>().ok()?;
            let id = fields.next()?.parse::<i64>().ok()?;
            // `/proc/sysvipc/shm` prints the mode field in octal (`600`).
            let perms = fields
                .next()
                .and_then(|value| u32::from_str_radix(value, 8).ok())?;
            let size_bytes = fields.next()?.parse::<u64>().ok()?;
            let creator_pid = fields.next()?.parse::<u32>().ok()?;
            let last_pid = fields.next()?.parse::<u32>().ok()?;
            let attached_count = fields.next()?.parse::<u64>().ok()?;
            Some(SysvShmSegment {
                id,
                key,
                perms,
                size_bytes,
                creator_pid: (creator_pid != 0).then_some(creator_pid),
                last_pid: (last_pid != 0).then_some(last_pid),
                attached_count,
            })
        })
        .collect();
    segments.sort_by_key(|segment| segment.id);
    segments.truncate(MAX_SYSV_SHM_SEGMENTS);
    segments
}

/// Upper bound on POSIX shared-memory objects carried by one observation.
const MAX_POSIX_SHM_SEGMENTS: usize = 256;

fn posix_shm_perms(mode: u32) -> u32 {
    mode & 0o777
}

/// Read POSIX shared-memory objects under `<shm_root>` (`/dev/shm`): regular
/// files with the low nine permission bits and byte size, excluding glibc
/// named semaphores (`sem.*`) that share the directory. Absent or unreadable
/// directories yield an empty inventory, never a fabricated zero.
fn collect_posix_shm_segments(shm_root: &Path) -> Vec<PosixShmSegment> {
    let Ok(entries) = std::fs::read_dir(shm_root) else {
        return Vec::new();
    };
    let mut segments: Vec<PosixShmSegment> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if name.starts_with("sem.") {
                return None;
            }
            let metadata = entry.metadata().ok()?;
            if !metadata.is_file() {
                return None;
            }
            let mode = posix_shm_perms(std::os::unix::fs::PermissionsExt::mode(
                &metadata.permissions(),
            ));
            Some(PosixShmSegment {
                name,
                perms: mode,
                size_bytes: metadata.len(),
            })
        })
        .collect();
    segments.sort_by(|left, right| left.name.cmp(&right.name));
    segments.truncate(MAX_POSIX_SHM_SEGMENTS);
    segments
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_collector_domains_memory_tests.rs"]
mod tests;
