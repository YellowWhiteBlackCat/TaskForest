//! Memory system-telemetry domain collector.
//!
//! Owns `LinuxMemoryTelemetryCollector`, which keeps a private sysinfo refresh
//! and used-memory rate baseline separate from other domains.

use std::path::Path;
use std::time::Instant;

use sysinfo::System;
use taskforest_core::core::metrics::{FdPoolReadout, SysvShmSegment};
use taskforest_core::{
    FailureKind, MemoryMetrics, MemoryTelemetryObservation, ProviderId, SourceOutcome, SourceStatus,
};

use super::{LinuxSystemDomainCollector, SourceQuality, source_quality, sysinfo_failure};
use crate::engine::collector::compute::{collect_memory, memory_sources};

/// Upper bound on SysV segments carried by one observation.
const MAX_SYSV_SHM_SEGMENTS: usize = 256;

/// Memory-only Linux collector with a private sysinfo refresh and rate state.
pub(crate) struct LinuxMemoryTelemetryCollector {
    /// `None` when sysinfo could not open its OS handles at construction.
    system: Option<System>,
    construction_failure: Option<FailureKind>,
    previous_used: Option<(u64, Instant)>,
    previous_swap_activity: Option<super::super::compute::SwapActivitySample>,
    previous_direct_scan: Option<super::super::compute::DirectScanSample>,
    last_value: Option<(MemoryMetrics, u64)>,
    last_sysv_shm: Vec<SysvShmSegment>,
    last_fd_pool: Option<FdPoolReadout>,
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
            last_value: None,
            last_sysv_shm: Vec::new(),
            last_fd_pool: None,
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
            .with_fd_pool(self.last_fd_pool);
        };
        system.refresh_memory();
        let mut snapshot = collect_memory(
            system,
            &mut self.previous_used,
            &mut self.previous_swap_activity,
            &mut self.previous_direct_scan,
            now,
            now_ms,
        );
        let segments = collect_sysv_shm_segments(Path::new("/proc"));
        let fd_pool = collect_fd_pool(Path::new("/proc"));
        if let Some((previous, _)) = &self.last_value {
            snapshot.value.retain_previous_observations(previous);
        }
        let quality = source_quality(&snapshot.sources);
        match quality {
            SourceQuality::Current => {
                self.last_value = Some((snapshot.value.clone(), now_ms));
                self.last_sysv_shm.clone_from(&segments);
                self.last_fd_pool = fd_pool;
                MemoryTelemetryObservation::current(snapshot.value, now_ms, snapshot.sources)
                    .with_sysv_shm_segments(segments)
                    .with_fd_pool(fd_pool)
            }
            SourceQuality::Partial(failure) => {
                self.last_value = Some((snapshot.value.clone(), now_ms));
                self.last_sysv_shm.clone_from(&segments);
                self.last_fd_pool = fd_pool;
                MemoryTelemetryObservation::partial(
                    snapshot.value,
                    now_ms,
                    failure,
                    snapshot.sources,
                )
                .with_sysv_shm_segments(segments)
                .with_fd_pool(fd_pool)
            }
            SourceQuality::Unavailable(failure) => self.last_value.as_ref().map_or_else(
                || {
                    MemoryTelemetryObservation::unavailable(failure, snapshot.sources.clone())
                        .with_sysv_shm_segments(self.last_sysv_shm.clone())
                        .with_fd_pool(self.last_fd_pool)
                },
                |(last_value, last_success_ms)| {
                    MemoryTelemetryObservation::stale(
                        last_value.clone(),
                        *last_success_ms,
                        failure,
                        snapshot.sources.clone(),
                    )
                    .with_sysv_shm_segments(self.last_sysv_shm.clone())
                    .with_fd_pool(self.last_fd_pool)
                },
            ),
        }
    }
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
            let perms = fields.next()?.parse::<u32>().ok()?;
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

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_collector_domains_memory_tests.rs"]
mod tests;
