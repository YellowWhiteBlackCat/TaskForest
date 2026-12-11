//! Memory detail-page projection: ordered stat rows and total readout mirroring GPUI `memory_page_stats`.

use super::*;

pub(crate) fn memory_detail(
    memory: &MemoryMetrics,
    units: UnitPreferences,
    sysv_shm: &[SysvShmSegment],
    fd_pool: Option<FdPoolReadout>,
    msg_queues: &MessageQueueInventory,
    semaphores: &SemaphoreInventory,
    file_locks: &[FileLockReadout],
) -> PerfDetailView {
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
        StatRow::text(
            t("mem.in_use"),
            match (
                memory.current_used_bytes(),
                memory.used_percentage_observed(),
            ) {
                (Some(used), Some(percentage)) => Some(format!(
                    "{} ({})",
                    units.format_quantity(used, QuantityFamily::Memory, false),
                    percent_text(percentage)
                )),
                (Some(used), None) => {
                    Some(units.format_quantity(used, QuantityFamily::Memory, false))
                }
                _ => None,
            },
        ),
        StatRow::text(t("mem.available"), qty(memory.projected_available_bytes())),
        StatRow::text(
            t("mem.hardware_reserved"),
            qty(memory.current_hardware_reserved_bytes()),
        ),
        StatRow::text(t("mem.cached"), qty(memory.current_cached_bytes())),
        StatRow::pair(
            t("mem.swap"),
            pair(
                memory.current_swap_used_bytes(),
                memory.current_swap_total_bytes(),
            ),
        ),
        StatRow::text(
            t("common.speed"),
            memory
                .current_speed_mhz()
                .map(|speed| format!("{speed} MT/s")),
        ),
        StatRow::pair(
            t("mem.slots"),
            match (memory.current_slots_used(), memory.current_slots_total()) {
                (Some(used), Some(total)) => Some(format!("{used} / {total}")),
                _ => None,
            },
        ),
    ];
    if let Some(value) = memory.current_buffers_bytes() {
        rows.insert(4, StatRow::text(t("mem.buffers"), qty(Some(value))));
    }
    if let Some(arc) = memory.current_zfs_arc_bytes() {
        let insertion = rows
            .iter()
            .position(|row| row.label() == t("mem.swap"))
            .unwrap_or(rows.len());
        rows.insert(insertion, StatRow::text(t("mem.zfs_arc"), qty(Some(arc))));
    }
    if let (Some(committed), Some(limit)) = (
        memory.current_committed_bytes(),
        memory.current_commit_limit_bytes(),
    ) && limit > 0
    {
        rows.push(StatRow::text(
            t("mem.committed"),
            pair(Some(committed), Some(limit)),
        ));
    }
    if let (Some(used), Some(capacity)) = (
        memory.current_compressed_swap_used_bytes(),
        memory.current_compressed_swap_capacity_bytes(),
    ) && capacity > 0
    {
        rows.push(StatRow::text(
            t("mem.zram_swap"),
            pair(Some(used), Some(capacity)),
        ));
    }
    if let Some(ratio) = memory.current_compressed_swap_ratio() {
        rows.push(StatRow::text(
            t("mem.compression_ratio"),
            Some(format!("{ratio:.1}:1")),
        ));
    }
    if let Some(ram) = memory.current_compressed_swap_memory_used_bytes() {
        rows.push(StatRow::text(t("mem.zram_ram_used"), qty(Some(ram))));
    }
    if let Some(enabled) = memory.current_compressed_swap_cache_enabled() {
        rows.push(StatRow::text(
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
        rows.push(StatRow::text(
            t("mem.usage_rate"),
            Some(signed_memory_rate_text(units, rate)),
        ));
    }
    if let Some(rate) = memory.current_swap_in_bytes_per_sec() {
        rows.push(StatRow::text(
            t("mem.swap_in_rate"),
            Some(units.format_quantity(rate, QuantityFamily::Memory, true)),
        ));
    }
    if let Some(rate) = memory.current_swap_out_bytes_per_sec() {
        rows.push(StatRow::text(
            t("mem.swap_out_rate"),
            Some(units.format_quantity(rate, QuantityFamily::Memory, true)),
        ));
    }
    if let Some(verdict) = oom_imminent_warning(memory) {
        rows.push(StatRow::text(t("mem.oom_risk"), Some(verdict)));
    }
    if let Some(dirty) = memory.current_dirty_bytes() {
        rows.push(StatRow::text(t("mem.dirty"), qty(Some(dirty))));
    }
    if let Some(writeback) = memory.current_writeback_bytes() {
        rows.push(StatRow::text(t("mem.writeback"), qty(Some(writeback))));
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
        rows.push(StatRow::text(t("mem.fd_pool"), Some(value)));
    }
    let msg_total = msg_queues.sysv.len() + msg_queues.posix_names.len();
    if msg_total > 0
        || msg_queues.max_queues.is_some()
        || msg_queues.max_bytes.is_some()
        || msg_queues.max_msg_bytes.is_some()
    {
        rows.push(StatRow::text(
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
            rows.push(StatRow::text(
                t("mem.msg_max_queues"),
                Some(max_queues.to_string()),
            ));
        }
        if let Some(max_bytes) = msg_queues.max_bytes {
            rows.push(StatRow::text(t("mem.msg_max_bytes"), qty(Some(max_bytes))));
        }
        if let Some(max_msg_bytes) = msg_queues.max_msg_bytes {
            rows.push(StatRow::text(
                t("mem.msg_max_msg_bytes"),
                qty(Some(max_msg_bytes)),
            ));
        }
    }
    let sem_total = semaphores.sysv.len() + semaphores.posix_names.len();
    if sem_total > 0 {
        rows.push(StatRow::text(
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
        rows.push(StatRow::text(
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
        rows.push(StatRow::text(t("mem.ipc_saturation"), Some(verdict)));
    }
    if let Some(rate) = memory.current_compaction_stall_per_sec() {
        rows.push(StatRow::text(
            t("mem.compaction_stall"),
            Some(rate.to_string()),
        ));
    }
    if let Some(rate) = memory.current_thp_fault_alloc_per_sec() {
        rows.push(StatRow::text(
            t("mem.thp_fault_alloc"),
            Some(rate.to_string()),
        ));
    }
    if !sysv_shm.is_empty() {
        rows.push(StatRow::text(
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
    detail(
        "memory",
        t("common.memory").to_owned(),
        format!("{} {}", t("mem.total"), total_readout),
        None,
        rows,
        None,
    )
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
