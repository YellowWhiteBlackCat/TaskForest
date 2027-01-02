//! Virtual-memory region inventory of a process, read from
//! `/proc/<pid>/maps`.
//!
//! Each map line becomes one typed [`MemoryRegion`]; the inventory
//! is capped at [`MAX_MEMORY_REGIONS`] entries with the unlisted
//! remainder reported as a truncated count. A vanished process or a
//! permission refusal produces a typed device state rather than a
//! fabricated empty address space.
//!
//! The same collector folds the lightweight process-wide
//! `/proc/<pid>/smaps_rollup` summary into the facet's two-tier
//! [`MemoryRollup`] tier: the rollup is a cheap kernel-computed summary,
//! while the detailed per-area metrics resolve on drilldown through the
//! region inventory itself.

use std::path::Path;

use taskforest_core::{MemoryRegion, MemoryRollup, ProcessMemoryMaps};

use super::{state_for_status, status_from_io_error};

/// Deterministic cap on regions carried by one maps facet.
pub const MAX_MEMORY_REGIONS: usize = 512;

/// Read `/proc/<pid>/maps` under `proc_dir` into a typed memory-maps
/// facet, folding the `smaps_rollup` summary from the same directory.
/// Designed to be called from a collector that has already pinned the
/// process start-time token.
pub fn collect_memory_maps_from_proc_dir(proc_dir: &Path, now_ms: u64) -> ProcessMemoryMaps {
    let maps_text = match std::fs::read_to_string(proc_dir.join("maps")) {
        Ok(text) => text,
        Err(error) => {
            return ProcessMemoryMaps {
                state: state_for_status(status_from_io_error(&error), now_ms),
                ..ProcessMemoryMaps::default()
            };
        }
    };
    let mut facet = parse_memory_maps(&maps_text, now_ms);
    facet.rollup = read_memory_rollup(proc_dir);
    let probe =
        super::memory_probe::collect_memory_probe_from_proc_dir(proc_dir, &facet.regions, now_ms);
    facet.string_probe = Some(probe);
    facet
}

/// Parse maps text into the bounded region inventory. Malformed
/// lines are skipped (the kernel emits only well-formed rows; a
/// raced partial read must not fabricate regions).
pub fn parse_memory_maps(text: &str, now_ms: u64) -> ProcessMemoryMaps {
    let mut regions = Vec::new();
    let mut truncated_count = 0_u64;
    for line in text.lines() {
        let Some(region) = parse_memory_region_line(line) else {
            continue;
        };
        if regions.len() < MAX_MEMORY_REGIONS {
            regions.push(region);
        } else {
            truncated_count += 1;
        }
    }
    ProcessMemoryMaps {
        state: state_for_status(taskforest_core::DeviceStatus::Healthy, now_ms),
        regions,
        truncated_count,
        rollup: None,
        string_probe: None,
    }
}

/// Read and parse one `smaps_rollup` block. A missing or unreadable
/// rollup is a typed `None`; a present-but-empty block is folded as a
/// `Some` with every counter absent, so the two tiers stay distinct.
fn read_memory_rollup(proc_dir: &Path) -> Option<MemoryRollup> {
    let text = std::fs::read_to_string(proc_dir.join("smaps_rollup")).ok()?;
    Some(parse_memory_rollup(&text))
}

/// Parse the process-wide smaps rollup summary from one block's text.
/// Each `Label: <kib> kB` line is converted from kernel `kib` to bytes;
/// unrecognized or malformed lines leave that counter `None`.
#[must_use]
pub fn parse_memory_rollup(text: &str) -> MemoryRollup {
    let mut rollup = MemoryRollup::default();
    for line in text.lines() {
        let Some((label, value)) = line.split_once(':') else {
            continue;
        };
        let label = label.trim();
        let Some(kib) = value
            .split_whitespace()
            .next()
            .and_then(|token| token.parse::<u64>().ok())
        else {
            continue;
        };
        let Some(bytes) = kib.checked_mul(1_024) else {
            continue;
        };
        match label {
            "Rss" => rollup.rss_bytes = Some(bytes),
            "Pss" => rollup.pss_bytes = Some(bytes),
            "Shared_Clean" => rollup.shared_clean_bytes = Some(bytes),
            "Shared_Dirty" => rollup.shared_dirty_bytes = Some(bytes),
            "Private_Clean" => rollup.private_clean_bytes = Some(bytes),
            "Private_Dirty" => rollup.private_dirty_bytes = Some(bytes),
            "Referenced" => rollup.referenced_bytes = Some(bytes),
            "Anonymous" => rollup.anonymous_bytes = Some(bytes),
            "AnonHugePages" => rollup.anon_huge_pages_bytes = Some(bytes),
            "Swap" => rollup.swap_bytes = Some(bytes),
            "Locked" => rollup.locked_bytes = Some(bytes),
            _ => {}
        }
    }
    rollup
}

pub(super) fn parse_memory_region_line(line: &str) -> Option<MemoryRegion> {
    let mut fields = Vec::with_capacity(5);
    let mut rest = line;
    for _ in 0..5 {
        rest = rest.trim_start();
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        fields.push(rest.get(..end)?);
        rest = rest.get(end..)?;
    }
    let (range, perms, offset, _dev, inode) =
        (fields[0], fields[1], fields[2], fields[3], fields[4]);
    let (start_raw, end_raw) = range.split_once('-')?;
    let start = u64::from_str_radix(start_raw, 16).ok()?;
    let end = u64::from_str_radix(end_raw, 16).ok()?;
    let perm_bytes = perms.as_bytes();
    if perm_bytes.len() < 4 {
        return None;
    }
    let pathname = {
        let trimmed = rest.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    };
    Some(MemoryRegion {
        start,
        end,
        readable: perm_bytes[0] == b'r',
        writable: perm_bytes[1] == b'w',
        executable: perm_bytes[2] == b'x',
        shared: perm_bytes[3] == b's',
        file_offset: u64::from_str_radix(offset, 16).ok()?,
        inode: inode.parse().ok()?,
        pathname,
    })
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_memory_maps_tests.rs"]
mod tests;
