//! Memory readout rules shared by every frontend.
//!
//! The used-rate row deliberately hides changes the host cannot distinguish
//! from zero. All four shapes ask the same question before painting
//! `mem.usage_rate`, so the floor and its predicate live here rather than in
//! a renderer.

use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::core::metrics::{
    FdPoolReadout, MemoryMetrics, MessageQueueInventory, SharedMemoryCrossAudit,
    SharedMemoryMappingKind, SysvShmSegment,
};
use taskforest_core::core::process_telemetry::MemoryStringProbe;
use taskmanager_application::i18n::{self, more_rows_label};

/// Absolute used-rate floor, in MiB/s, below which the row reports absence.
pub const MEMORY_USAGE_RATE_NOISE_FLOOR_MIB_PER_SEC: f32 = 0.05;

/// A compact one-line summary of a process's smaps rollup tier, folding
/// the shared memory/private memory/anonymous/swap counters with the
/// shared `bytes` formatter. Each observed counter is one `label value`
/// segment; counters the kernel did not expose are omitted, and a rollup
/// with no observed counter yields no line so the caller never claims a
/// summary from nothing.
#[must_use]
pub fn memory_rollup_summary(rollup: &taskforest_core::MemoryRollup) -> Option<String> {
    use crate::presentation::bytes;

    let mut parts: Vec<String> = Vec::new();
    let mut push = |label: &'static str, value: Option<u64>| {
        if let Some(value) = value {
            parts.push(format!("{} {}", i18n::t(label), bytes(value)));
        }
    };
    push("proc_insights.rollup_rss", rollup.rss_bytes);
    push("proc.pss", rollup.pss_bytes);
    let shared = rollup
        .shared_clean_bytes
        .zip(rollup.shared_dirty_bytes)
        .map(|(clean, dirty)| clean.saturating_add(dirty));
    push("proc.shared", shared);
    let private = rollup
        .private_clean_bytes
        .zip(rollup.private_dirty_bytes)
        .map(|(clean, dirty)| clean.saturating_add(dirty));
    push("proc_insights.rollup_private", private);
    push("proc_insights.rollup_anon", rollup.anonymous_bytes);
    push("proc_insights.rollup_huge", rollup.anon_huge_pages_bytes);
    push("mem.swap", rollup.swap_bytes);
    push("proc_insights.rollup_locked", rollup.locked_bytes);
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// A compact line summarizing a process's dirty-page accumulation and its
/// typed writeback-pressure verdict: the observed private + shared dirty
/// bytes, and the core's documented classification (dirty at or above 25%
/// of resident memory crosses the band). Absent counters yield no line;
/// a missing verdict is never rendered as a default.
#[must_use]
pub fn writeback_pressure_summary(rollup: &taskforest_core::MemoryRollup) -> Option<String> {
    use crate::presentation::bytes;
    let pressure = taskforest_core::writeback_pressure(rollup)?;
    let dirty = rollup
        .private_dirty_bytes
        .zip(rollup.shared_dirty_bytes)
        .map(|(private, shared)| private.saturating_add(shared));
    let dirty_part = match dirty {
        Some(value) => format!("{} {}", i18n::t("proc_insights.dirty"), bytes(value)),
        None => i18n::t("proc_insights.dirty").to_owned(),
    };
    let verdict = match pressure {
        taskforest_core::WritebackPressure::Normal => {
            i18n::t("proc_insights.writeback_normal").to_owned()
        }
        taskforest_core::WritebackPressure::Elevated => {
            i18n::t("proc_insights.writeback_elevated").to_owned()
        }
    };
    Some(format!(
        "{dirty_part} · {} {verdict}",
        i18n::t("proc_insights.writeback")
    ))
}

/// Render the code-injection indicators derived from the process's memory-map
/// permissions and pathnames: writable+executable regions and anonymous
/// executable regions. Returns `None` when no region qualifies, so a clean
/// map raises no warning line.
#[must_use]
pub fn code_injection_summary(regions: &[taskforest_core::MemoryRegion]) -> Option<String> {
    use taskforest_core::CodeInjectionIndicatorKind;
    let indicators = taskforest_core::code_injection_indicators(regions);
    if indicators.is_empty() {
        return None;
    }
    let entries = indicators
        .iter()
        .map(|indicator| {
            let label = match indicator.kind {
                CodeInjectionIndicatorKind::WritableExecutable => {
                    i18n::t("proc_insights.injection_rwx")
                }
                CodeInjectionIndicatorKind::AnonymousExecutable => {
                    i18n::t("proc_insights.injection_anon_exec")
                }
            };
            format!("0x{:x}-0x{:x} {label}", indicator.start, indicator.end)
        })
        .collect::<Vec<_>>()
        .join(" · ");
    Some(format!(
        "{}: {} · {entries}",
        i18n::t("proc_insights.code_injection"),
        indicators.len()
    ))
}

/// Render the shared-memory audit header: the number of world-accessible
/// segments across the POSIX and System V inventories. Uncollected pairs
/// yield `None`; a collected clean inventory reports the clean result.
#[must_use]
pub fn shared_memory_security_summary(
    sysv: &[taskforest_core::core::metrics::SysvShmSegment],
    posix: &[taskforest_core::core::metrics::PosixShmSegment],
) -> Option<String> {
    if sysv.is_empty() && posix.is_empty() {
        return None;
    }
    let exposures = taskforest_core::core::metrics::shared_memory_security_audit(sysv, posix);
    if exposures.is_empty() {
        return Some(i18n::t("mem.shm_none_exposed").to_owned());
    }
    Some(format!(
        "{} {}",
        exposures.len(),
        i18n::t("mem.shm_exposed")
    ))
}

/// Render the shared-memory cross-process audit header: how many carried
/// segments were observed in more than one process out of the bounded segment
/// total, with the omitted remainder when the fold was truncated. An
/// uncollected/empty audit yields `None`, never a fabricated zero summary.
#[must_use]
pub fn shared_memory_cross_audit_summary(audit: &SharedMemoryCrossAudit) -> Option<String> {
    if audit.is_empty() {
        return None;
    }
    let cross_process = audit.cross_process_count();
    let segments = audit.segments.len();
    let mut summary = format!(
        "{cross_process} {} · {segments} {}",
        i18n::t("mem.shm_cross_cross_process"),
        i18n::t("mem.shm_cross_segments")
    );
    if audit.truncated_count > 0 {
        summary.push_str(&format!(" · +{}", audit.truncated_count));
    }
    Some(summary)
}

/// Render two compact label/detail rows per correlated shared-memory segment,
/// keeping the owner's correlation order: the first row identifies the object
/// and carries its mapped bytes, the second carries the observed PID
/// references (bounded to four explicit PIDs plus a remainder count) and the
/// mapping count. Splitting the row keeps long PID/mapping values inside the
/// fixed statistics rail instead of clipping the PIDs. System V identities are
/// resolved through the kernel's shared-memory inventory when the mapped inode
/// matches a segment id. Empty input yields no rows.
#[must_use]
pub fn shared_memory_cross_audit_rows(
    audit: &SharedMemoryCrossAudit,
    sysv: &[SysvShmSegment],
) -> Vec<(String, String)> {
    let mut rows = Vec::with_capacity(audit.segments.len().saturating_mul(2));
    for segment in &audit.segments {
        let kind_label = i18n::t(match segment.kind {
            SharedMemoryMappingKind::Posix => "mem.shm_cross_posix",
            SharedMemoryMappingKind::Sysv => "mem.shm_cross_sysv",
            SharedMemoryMappingKind::Memfd => "mem.shm_cross_memfd",
        });
        let display_name = match segment.kind {
            SharedMemoryMappingKind::Sysv => sysv
                .iter()
                .find(|entry| u64::try_from(entry.id).ok() == Some(segment.inode))
                .map_or_else(|| segment.name.clone(), |entry| entry.id.to_string()),
            _ if segment.name.is_empty() => format!("#{}", segment.inode),
            _ => segment.name.clone(),
        };
        rows.push((
            format!("{kind_label} {} {display_name}", i18n::t("mem.shm_ref")),
            crate::presentation::bytes(segment.mapped_bytes),
        ));
        let listed_pids = segment
            .pids
            .iter()
            .take(4)
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let pid_list = if segment.pids.len() > 4 {
            format!("{listed_pids} +{}", segment.pids.len() - 4)
        } else {
            listed_pids
        };
        rows.push((
            i18n::t("mem.shm_cross_pids").to_owned(),
            format!(
                "{pid_list} · {} {}",
                i18n::t("mem.shm_cross_mappings"),
                segment.mapping_count
            ),
        ));
    }
    rows
}

/// Render one localized label/value row per world-accessible shared-memory
/// segment, ordered exactly like the core audit. Each value carries the mode
/// and its independent world read/write flags.
#[must_use]
pub fn shared_memory_exposure_rows(
    sysv: &[taskforest_core::core::metrics::SysvShmSegment],
    posix: &[taskforest_core::core::metrics::PosixShmSegment],
) -> Vec<(String, String)> {
    use taskforest_core::core::metrics::SharedMemorySegmentId;
    taskforest_core::core::metrics::shared_memory_security_audit(sysv, posix)
        .into_iter()
        .map(|exposure| {
            let label = match exposure.segment {
                SharedMemorySegmentId::Sysv(id) => format!("sysv {id}"),
                SharedMemorySegmentId::Posix(name) => format!("posix {name}"),
            };
            let mut flags: Vec<&str> = Vec::new();
            if exposure.world_readable {
                flags.push(i18n::t("mem.shm_world_read"));
            }
            if exposure.world_writable {
                flags.push(i18n::t("mem.shm_world_write"));
            }
            (
                label,
                format!("{:03o} {}", exposure.perms, flags.join(", ")),
            )
        })
        .collect()
}

/// Render the heuristic allocator-layout inference from a process's VMA
/// regions: mapped allocator runtimes (or the brk system allocator), the
/// private heap/arena region count, and the region-size dispersion. Returns
/// `None` when no layout signature is present.
#[must_use]
pub fn allocator_inference_summary(regions: &[taskforest_core::MemoryRegion]) -> Option<String> {
    use taskforest_core::AllocatorRuntime;
    use taskforest_core::core::percent::precise_percent_text;
    let inference = taskforest_core::infer_userspace_allocator(regions)?;
    let runtimes = if inference.runtimes.is_empty() {
        i18n::t("proc_insights.allocator_unknown").to_owned()
    } else {
        inference
            .runtimes
            .iter()
            .map(|runtime| match runtime {
                AllocatorRuntime::SystemBrk => {
                    i18n::t("proc_insights.allocator_system_brk").to_owned()
                }
                other => other.as_str().to_owned(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut parts = vec![
        runtimes,
        format!(
            "{} {}",
            i18n::t("proc_insights.allocator_arenas"),
            inference.arena_regions
        ),
    ];
    if let Some(pct) = inference.fragmentation_pct {
        parts.push(format!(
            "{} {}",
            i18n::t("proc_insights.allocator_fragmentation"),
            precise_percent_text(pct)
        ));
    }
    Some(format!(
        "{}: {}",
        i18n::t("proc_insights.allocator_inference"),
        parts.join(" · ")
    ))
}

/// Maximum signature matches rendered inline before the shared more-rows
/// marker carries the remainder.
pub const MAX_DISPLAYED_MEMORY_PROBE_SIGNATURES: usize = 4;

/// Maximum printable string matches rendered inline before the shared
/// more-rows marker carries the remainder.
pub const MAX_DISPLAYED_MEMORY_PROBE_STRINGS: usize = 6;

fn memory_probe_status_label(status: DeviceStatus) -> String {
    let key = match status {
        DeviceStatus::Healthy => "proc_insights.healthy",
        DeviceStatus::Stale => "proc_insights.process_unavailable",
        DeviceStatus::PermissionDenied => "proc_insights.permission_denied",
        DeviceStatus::MissingTool | DeviceStatus::Unsupported => {
            "proc_insights.unsupported_provider"
        }
    };
    i18n::t(key).to_owned()
}

/// Render the bounded read-only memory probe receipt header: scanned
/// regions/bytes, retained signature/string counts, and an explicit
/// truncation marker when the probe hit a safety bound. A non-healthy probe
/// renders its typed unavailable state instead of counts.
#[must_use]
pub fn memory_probe_summary(probe: &MemoryStringProbe) -> String {
    let label = i18n::t("proc_insights.memory_probe");
    if probe.state.status != DeviceStatus::Healthy {
        return format!("{label}: {}", memory_probe_status_label(probe.state.status));
    }
    let mut summary = format!(
        "{label} · {} {} · {} · {} {} · {} {}",
        probe.scanned_regions,
        i18n::t("proc_insights.memory_probe_regions"),
        crate::presentation::bytes(probe.scanned_bytes),
        probe.signatures.len(),
        i18n::t("proc_insights.memory_probe_signatures"),
        probe.strings.len(),
        i18n::t("proc_insights.memory_probe_strings"),
    );
    if probe.truncated {
        summary.push_str(&format!(
            " · {}",
            i18n::t("proc_insights.memory_probe_truncated")
        ));
    }
    summary
}

/// Render bounded address-ordered signature and string match rows. A
/// non-healthy probe yields no rows; hidden matches past the display bound
/// are reported through the shared more-rows marker.
#[must_use]
pub fn memory_probe_rows(probe: &MemoryStringProbe) -> Vec<String> {
    if probe.state.status != DeviceStatus::Healthy {
        return Vec::new();
    }
    let mut rows = Vec::new();
    let signature_label = i18n::t("proc_insights.memory_probe_signature");
    for signature in probe
        .signatures
        .iter()
        .take(MAX_DISPLAYED_MEMORY_PROBE_SIGNATURES)
    {
        rows.push(format!(
            "0x{:x} · {signature_label} {}",
            signature.address,
            signature.kind.as_str()
        ));
    }
    let string_label = i18n::t("proc_insights.memory_probe_string");
    for string in probe
        .strings
        .iter()
        .take(MAX_DISPLAYED_MEMORY_PROBE_STRINGS)
    {
        let value = string.value.replace(['\n', '\r'], " ");
        rows.push(format!(
            "0x{:x} · {string_label} \"{value}\"",
            string.address
        ));
    }
    let hidden = probe
        .signatures
        .len()
        .saturating_sub(MAX_DISPLAYED_MEMORY_PROBE_SIGNATURES)
        .saturating_add(
            probe
                .strings
                .len()
                .saturating_sub(MAX_DISPLAYED_MEMORY_PROBE_STRINGS),
        );
    if hidden > 0 {
        rows.push(more_rows_label(hidden));
    }
    rows
}

/// Whether a measured memory used-rate is large enough to paint as a rate.
/// Non-finite observations are absent, never fabricated as zero.
#[must_use]
pub fn memory_usage_rate_is_visible(rate: f32) -> bool {
    rate.is_finite() && rate.abs() >= MEMORY_USAGE_RATE_NOISE_FLOOR_MIB_PER_SEC
}

/// Available-memory ratio at or below which the OOM verdict arms.
pub const OOM_WARNING_AVAILABLE_RATIO: f64 = 0.05;

/// Available-memory ratio at or below which the OOM watch verdict arms.
pub const OOM_WATCH_AVAILABLE_RATIO: f64 = 0.10;

/// OOM-imminent warning over the typed memory facts: low available
/// memory alone is not a verdict — the kernel must also be paying
/// for it. A warning requires available memory at or below 5% with
/// direct-reclaim scanning active and swap-in traffic flowing; a
/// watch requires at or below 10% with either signal active.
/// Absent signals or ample available memory yield no verdict and
/// the caller omits the row; unavailable facts are never read as
/// measured zeroes.
#[must_use]
pub fn oom_imminent_warning(memory: &MemoryMetrics) -> Option<String> {
    let total = memory.current_total_bytes()?;
    let available = memory.current_available_bytes()?;
    if total == 0 {
        return None;
    }
    let ratio = available as f64 / total as f64;
    let scanning = memory
        .current_direct_scan_pages_per_sec()
        .is_some_and(|rate| rate > 0);
    let swapping = memory
        .current_swap_in_bytes_per_sec()
        .is_some_and(|rate| rate > 0);
    let key = if ratio <= OOM_WARNING_AVAILABLE_RATIO && scanning && swapping {
        "mem.oom_warning"
    } else if ratio <= OOM_WATCH_AVAILABLE_RATIO && (scanning || swapping) {
        "mem.oom_watch"
    } else {
        return None;
    };
    Some(i18n::t(key).to_owned())
}

/// Filling ratio at or above which an IPC channel reports saturated.
pub const IPC_SATURATION_RATIO: f64 = 0.90;

/// Filling ratio at or above which an IPC channel reports pressure.
pub const IPC_PRESSURE_RATIO: f64 = 0.75;

/// IPC buffer saturation verdict over the observed inventories:
/// the worst filling ratio across message-queue byte occupancy
/// (against the kernel per-queue ceiling, when known) and global
/// file-descriptor occupancy (against the kernel maximum, when
/// known). Channels without a known ceiling do not participate;
/// no participating channel yields no verdict, and a calm worst
/// ratio yields none either — the caller omits the row.
#[must_use]
pub fn ipc_buffer_saturation(
    queues: &MessageQueueInventory,
    fd_pool: Option<FdPoolReadout>,
) -> Option<String> {
    let mut worst: f64 = 0.0;
    let mut seen = false;
    if let Some(max_bytes) = queues.max_bytes.filter(|value| *value > 0) {
        for queue in &queues.sysv {
            seen = true;
            worst = worst.max(queue.bytes as f64 / max_bytes as f64);
        }
    }
    if let Some(fd_pool) = fd_pool.filter(|pool| pool.max > 0) {
        seen = true;
        worst = worst.max(fd_pool.allocated as f64 / fd_pool.max as f64);
    }
    if !seen {
        return None;
    }
    let key = if worst >= IPC_SATURATION_RATIO {
        "mem.ipc_saturated"
    } else if worst >= IPC_PRESSURE_RATIO {
        "mem.ipc_pressure"
    } else {
        return None;
    };
    Some(i18n::t(key).to_owned())
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/memory_tests.rs"]
mod tests;
