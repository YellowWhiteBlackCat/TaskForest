//! Memory detail-page projection: ordered stat rows and total readout mirroring GPUI `memory_page_stats`.

use super::fact_icon::{fact_row, pair_row};
use super::*;
use taskforest_core::core::metrics::SharedMemoryCrossAudit;
use taskmanager_shell::memory::{MemSegmentKind, memory_segments, swap_breakdown};

/// Colorless memory-composition facts shared by the desktop card and the
/// terminal cell rows. Segment math stays in `taskmanager-shell::memory`;
/// this bridge only freezes the owner result for the selected device.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MemoryCompositionView {
    pub(crate) total_bytes: u64,
    pub(crate) used_bytes: Option<u64>,
    pub(crate) segments: Vec<MemorySegmentView>,
    pub(crate) swap: Option<MemorySwapView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MemorySegmentView {
    pub(crate) kind: MemSegmentKind,
    pub(crate) bytes: u64,
    pub(crate) label: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MemorySwapView {
    pub(crate) used_bytes: u64,
    pub(crate) total_bytes: u64,
    pub(crate) zram_bytes: Option<u64>,
    pub(crate) zswap_on: bool,
    pub(crate) zram_original_bytes: Option<u64>,
    pub(crate) zram_compressed_bytes: Option<u64>,
    pub(crate) zram_memory_used_bytes: Option<u64>,
    pub(crate) zram_compression_ratio: Option<f32>,
}

pub(crate) fn memory_composition(memory: &MemoryMetrics) -> Option<MemoryCompositionView> {
    let total_bytes = memory.current_total_bytes()?;
    let segments = memory_segments(memory)
        .into_iter()
        .map(|segment| MemorySegmentView {
            kind: segment.kind,
            bytes: segment.bytes,
            label: segment.label,
        })
        .collect::<Vec<_>>();
    if segments.is_empty() {
        return None;
    }
    let swap = swap_breakdown(memory).map(|swap| MemorySwapView {
        used_bytes: swap.used_bytes,
        total_bytes: swap.total_bytes,
        zram_bytes: swap.zram_bytes,
        zswap_on: swap.zswap_on,
        zram_original_bytes: swap.zram_original_bytes,
        zram_compressed_bytes: swap.zram_compressed_bytes,
        zram_memory_used_bytes: swap.zram_memory_used_bytes,
        zram_compression_ratio: swap.zram_compression_ratio,
    });
    Some(MemoryCompositionView {
        total_bytes,
        used_bytes: memory.current_used_bytes(),
        segments,
        swap,
    })
}

/// The snapshot-owned inventories the memory detail page renders beside
/// the scalar rows. Bundled so the projection takes one context instead
/// of a parameter list that grows with every inventory the page learns.
pub(crate) struct MemoryDetailInventories<'a> {
    pub(crate) sysv_shm: &'a [SysvShmSegment],
    pub(crate) posix_shm: &'a [PosixShmSegment],
    pub(crate) fd_pool: Option<FdPoolReadout>,
    pub(crate) msg_queues: &'a MessageQueueInventory,
    pub(crate) semaphores: &'a SemaphoreInventory,
    pub(crate) file_locks: &'a [FileLockReadout],
    pub(crate) shared_memory_cross_audit: &'a SharedMemoryCrossAudit,
}

fn in_use_text(memory: &MemoryMetrics, units: UnitPreferences) -> Option<String> {
    match (
        memory.current_used_bytes(),
        memory.used_percentage_observed(),
    ) {
        (Some(used), Some(percentage)) => Some(format!(
            "{} ({})",
            units.format_quantity(used, QuantityFamily::Memory, false),
            percent_text(percentage)
        )),
        (Some(used), None) => Some(units.format_quantity(used, QuantityFamily::Memory, false)),
        _ => None,
    }
}

pub(crate) fn memory_detail(
    memory: &MemoryMetrics,
    units: UnitPreferences,
    inventories: MemoryDetailInventories<'_>,
) -> PerfDetailView {
    let MemoryDetailInventories {
        sysv_shm,
        posix_shm,
        fd_pool,
        msg_queues,
        semaphores,
        file_locks,
        shared_memory_cross_audit,
    } = inventories;
    let qty = |value: Option<u64>| {
        value.map(|value| units.format_quantity(value, QuantityFamily::Memory, false))
    };
    let pair = |used: Option<u64>, total: Option<u64>| match (used, total) {
        (Some(used), Some(total)) => {
            Some(units.format_quantity_pair(used, total, QuantityFamily::Memory, false))
        }
        _ => None,
    };
    let mut rows = vec![
        fact_row("mem.in_use", t("mem.in_use"), in_use_text(memory, units)),
        fact_row(
            "mem.available",
            t("mem.available"),
            qty(memory.projected_available_bytes()),
        ),
        fact_row(
            "mem.hardware_reserved",
            t("mem.hardware_reserved"),
            qty(memory.current_hardware_reserved_bytes()),
        ),
        fact_row(
            "mem.cached",
            t("mem.cached"),
            qty(memory.current_cached_bytes()),
        ),
        pair_row(
            "mem.swap",
            t("mem.swap"),
            pair(
                memory.current_swap_used_bytes(),
                memory.current_swap_total_bytes(),
            ),
        ),
        fact_row(
            "common.speed",
            t("common.speed"),
            memory
                .current_speed_mhz()
                .map(|speed| format!("{speed} MT/s")),
        ),
        pair_row(
            "mem.slots",
            t("mem.slots"),
            match (memory.current_slots_used(), memory.current_slots_total()) {
                (Some(used), Some(total)) => Some(format!("{used} / {total}")),
                _ => None,
            },
        ),
    ];
    if let Some(value) = memory.current_buffers_bytes() {
        rows.insert(
            4,
            fact_row("mem.buffers", t("mem.buffers"), qty(Some(value))),
        );
    }
    if !posix_shm.is_empty() {
        rows.push(fact_row(
            "mem.posix_shm_segments",
            t("mem.posix_shm_segments"),
            Some(posix_shm.len().to_string()),
        ));
        for object in posix_shm.iter().take(16) {
            rows.push(StatRow::text(
                format!("posix shm {}", object.name),
                Some(format!(
                    "{} · {:03o}",
                    units.format_quantity(object.size_bytes, QuantityFamily::Memory, false),
                    object.perms,
                )),
            ));
        }
    }
    if let Some(audit) = shared_memory_security_summary(sysv_shm, posix_shm) {
        rows.push(fact_row("mem.shm_audit", t("mem.shm_audit"), Some(audit)));
        for (label, detail) in shared_memory_exposure_rows(sysv_shm, posix_shm) {
            rows.push(StatRow::text(label, Some(detail)));
        }
    }
    if let Some(summary) = shared_memory_cross_audit_summary(shared_memory_cross_audit) {
        rows.push(fact_row(
            "mem.shm_cross_audit",
            t("mem.shm_cross_audit"),
            Some(summary),
        ));
        for (label, detail) in shared_memory_cross_audit_rows(shared_memory_cross_audit, sysv_shm) {
            rows.push(StatRow::text(label, Some(detail)));
        }
    }
    if let Some(summary) = orphan_ipc_reclamation_summary(sysv_shm, semaphores) {
        rows.push(fact_row(
            "mem.orphan_ipc",
            t("mem.orphan_ipc"),
            Some(summary),
        ));
        for (label, detail) in orphan_ipc_reclamation_rows(sysv_shm, semaphores) {
            rows.push(StatRow::text(label, Some(detail)));
        }
    }
    if let Some(arc) = memory.current_zfs_arc_bytes() {
        let insertion = rows
            .iter()
            .position(|row| row.label() == t("mem.swap"))
            .unwrap_or(rows.len());
        rows.insert(
            insertion,
            fact_row("mem.zfs_arc", t("mem.zfs_arc"), qty(Some(arc))),
        );
    }
    if let (Some(committed), Some(limit)) = (
        memory.current_committed_bytes(),
        memory.current_commit_limit_bytes(),
    ) && limit > 0
    {
        rows.push(fact_row(
            "mem.committed",
            t("mem.committed"),
            pair(Some(committed), Some(limit)),
        ));
    }
    if let (Some(used), Some(capacity)) = (
        memory.current_compressed_swap_used_bytes(),
        memory.current_compressed_swap_capacity_bytes(),
    ) && capacity > 0
    {
        rows.push(fact_row(
            "mem.zram_swap",
            t("mem.zram_swap"),
            pair(Some(used), Some(capacity)),
        ));
    }
    if let Some(ratio) = memory.current_compressed_swap_ratio() {
        rows.push(fact_row(
            "mem.compression_ratio",
            t("mem.compression_ratio"),
            Some(format!("{ratio:.1}:1")),
        ));
    }
    if let Some(ram) = memory.current_compressed_swap_memory_used_bytes() {
        rows.push(fact_row(
            "mem.zram_ram_used",
            t("mem.zram_ram_used"),
            qty(Some(ram)),
        ));
    }
    if let Some(enabled) = memory.current_compressed_swap_cache_enabled() {
        rows.push(fact_row(
            "mem.zswap",
            t("mem.zswap"),
            Some(
                t(if enabled {
                    "common.enabled"
                } else {
                    "common.disabled"
                })
                .to_owned(),
            ),
        ));
    }
    if let Some(rate) = memory
        .current_used_rate_mib_per_sec()
        .filter(|rate| memory_usage_rate_is_visible(*rate))
    {
        rows.push(fact_row(
            "mem.usage_rate",
            t("mem.usage_rate"),
            Some(signed_memory_rate_text(units, rate)),
        ));
    }
    if let Some(rate) = memory.current_swap_in_bytes_per_sec() {
        rows.push(fact_row(
            "mem.swap_in_rate",
            t("mem.swap_in_rate"),
            Some(units.format_quantity(rate, QuantityFamily::Memory, true)),
        ));
    }
    if let Some(rate) = memory.current_swap_out_bytes_per_sec() {
        rows.push(fact_row(
            "mem.swap_out_rate",
            t("mem.swap_out_rate"),
            Some(units.format_quantity(rate, QuantityFamily::Memory, true)),
        ));
    }
    if let Some(verdict) = oom_imminent_warning(memory) {
        rows.push(fact_row("mem.oom_risk", t("mem.oom_risk"), Some(verdict)));
    }
    if let Some(dirty) = memory.current_dirty_bytes() {
        rows.push(fact_row("mem.dirty", t("mem.dirty"), qty(Some(dirty))));
    }
    if let Some(writeback) = memory.current_writeback_bytes() {
        rows.push(fact_row(
            "mem.writeback",
            t("mem.writeback"),
            qty(Some(writeback)),
        ));
    }
    if let Some(paged_pool) = memory.current_paged_pool_bytes() {
        rows.push(fact_row(
            "mem.paged_pool",
            t("mem.paged_pool"),
            qty(Some(paged_pool)),
        ));
    }
    if let Some(nonpaged_pool) = memory.current_nonpaged_pool_bytes() {
        rows.push(fact_row(
            "mem.nonpaged_pool",
            t("mem.nonpaged_pool"),
            qty(Some(nonpaged_pool)),
        ));
    }
    if let Some(fd_pool) = fd_pool {
        let value = if fd_pool.max > 0 {
            let pct = fd_pool.allocated as f64 * 100.0 / fd_pool.max as f64;
            format!(
                "{} / {} ({})",
                fd_pool.allocated,
                fd_pool.max,
                percent_text(pct)
            )
        } else {
            format!("{} / {}", fd_pool.allocated, fd_pool.max)
        };
        rows.push(fact_row("mem.fd_pool", t("mem.fd_pool"), Some(value)));
    }
    let msg_total = msg_queues.sysv.len() + msg_queues.posix_names.len();
    if msg_total > 0
        || msg_queues.max_queues.is_some()
        || msg_queues.max_bytes.is_some()
        || msg_queues.max_msg_bytes.is_some()
    {
        rows.push(fact_row(
            "mem.msg_queues",
            t("mem.msg_queues"),
            Some(msg_total.to_string()),
        ));
        for queue in msg_queues.sysv.iter().take(16) {
            rows.push(StatRow::text(
                format!("msg {}", queue.id),
                Some(format!(
                    "{} · {}",
                    queue.depth,
                    units.format_quantity(queue.bytes, QuantityFamily::Memory, false)
                )),
            ));
        }
        for name in msg_queues.posix_names.iter().take(16) {
            rows.push(StatRow::text(
                name.clone(),
                Some(t("mem.msg_posix").to_owned()),
            ));
        }
        if let Some(max_queues) = msg_queues.max_queues {
            rows.push(fact_row(
                "mem.msg_max_queues",
                t("mem.msg_max_queues"),
                Some(max_queues.to_string()),
            ));
        }
        if let Some(max_bytes) = msg_queues.max_bytes {
            rows.push(fact_row(
                "mem.msg_max_bytes",
                t("mem.msg_max_bytes"),
                qty(Some(max_bytes)),
            ));
        }
        if let Some(max_msg_bytes) = msg_queues.max_msg_bytes {
            rows.push(fact_row(
                "mem.msg_max_msg_bytes",
                t("mem.msg_max_msg_bytes"),
                qty(Some(max_msg_bytes)),
            ));
        }
    }
    let sem_total = semaphores.sysv.len() + semaphores.posix_names.len();
    if sem_total > 0 {
        rows.push(fact_row(
            "mem.semaphores",
            t("mem.semaphores"),
            Some(sem_total.to_string()),
        ));
        for set in semaphores.sysv.iter().take(16) {
            rows.push(StatRow::text(
                format!("sem {}", set.id),
                Some(set.count.to_string()),
            ));
        }
        for name in semaphores.posix_names.iter().take(16) {
            rows.push(StatRow::text(
                name.clone(),
                Some(t("mem.msg_posix").to_owned()),
            ));
        }
    }
    if !file_locks.is_empty() {
        rows.push(fact_row(
            "mem.file_locks",
            t("mem.file_locks"),
            Some(file_locks.len().to_string()),
        ));
        for lock in file_locks.iter().take(16) {
            let end = lock
                .end
                .map_or_else(|| "EOF".to_owned(), |end| end.to_string());
            rows.push(StatRow::text(
                format!("{} {}", lock.lock_type, lock.pid),
                Some(format!(
                    "{} {} {} {}..{end}",
                    lock.lock_class, lock.mode, lock.device_inode, lock.start
                )),
            ));
        }
    }
    if let Some(verdict) = ipc_buffer_saturation(msg_queues, fd_pool) {
        rows.push(fact_row(
            "mem.ipc_saturation",
            t("mem.ipc_saturation"),
            Some(verdict),
        ));
    }
    if let Some(rate) = memory.current_compaction_stall_per_sec() {
        rows.push(fact_row(
            "mem.compaction_stall",
            t("mem.compaction_stall"),
            Some(rate.to_string()),
        ));
    }
    if let Some(rate) = memory.current_thp_fault_alloc_per_sec() {
        rows.push(fact_row(
            "mem.thp_fault_alloc",
            t("mem.thp_fault_alloc"),
            Some(rate.to_string()),
        ));
    }
    if !sysv_shm.is_empty() {
        rows.push(fact_row(
            "mem.shm_segments",
            t("mem.shm_segments"),
            Some(sysv_shm.len().to_string()),
        ));
        for segment in sysv_shm.iter().take(16) {
            let pid = segment
                .last_pid
                .or(segment.creator_pid)
                .map_or_else(missing_value, |pid| pid.to_string());
            rows.push(StatRow::text(
                format!("shm {}", segment.id),
                Some(format!(
                    "{} · {} {} · {} {}",
                    units.format_quantity(segment.size_bytes, QuantityFamily::Memory, false),
                    segment.attached_count,
                    t("mem.shm_attached"),
                    pid,
                    t("mem.shm_pid"),
                )),
            ));
        }
    }
    let total_readout = memory
        .current_total_bytes()
        .map_or_else(missing_value, |value| {
            units.format_quantity(value, QuantityFamily::Memory, false)
        });
    let mut detail = detail(
        "memory",
        t("common.memory").to_owned(),
        format!("{} {}", t("mem.total"), total_readout),
        None,
        rows,
        None,
    );
    detail.memory_composition = memory_composition(memory);
    detail
}

fn signed_memory_rate_text(units: UnitPreferences, rate_mib_per_second: f32) -> String {
    let sign = if rate_mib_per_second < 0.0 {
        "−"
    } else {
        "+"
    };
    let magnitude = taskforest_core::core::units::format_quantity_f64(
        f64::from(rate_mib_per_second.abs()) * taskforest_core::core::units::BYTES_PER_MIB as f64,
        QuantityFamily::Memory,
        true,
        &units,
    );
    format!("{sign}{magnitude}")
}

#[cfg(test)]
#[path = "../../../tests/headless/bridge_memory_composition_tests.rs"]
mod tests;
