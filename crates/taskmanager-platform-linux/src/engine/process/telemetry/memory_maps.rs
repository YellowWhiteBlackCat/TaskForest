//! Virtual-memory region inventory of a process, read from
//! `/proc/<pid>/maps`.
//!
//! Each map line becomes one typed [`MemoryRegion`]; the inventory
//! is capped at [`MAX_MEMORY_REGIONS`] entries with the unlisted
//! remainder reported as a truncated count. A vanished process or a
//! permission refusal produces a typed device state rather than a
//! fabricated empty address space.

use std::path::Path;

use taskforest_core::{MemoryRegion, ProcessMemoryMaps};

use super::{state_for_status, status_from_io_error};

/// Deterministic cap on regions carried by one maps facet.
pub const MAX_MEMORY_REGIONS: usize = 512;

/// Read `/proc/<pid>/maps` under `proc_dir` into a typed memory-maps
/// facet. Designed to be called from a collector that has already
/// pinned the process start-time token.
pub fn collect_memory_maps_from_proc_dir(proc_dir: &Path, now_ms: u64) -> ProcessMemoryMaps {
    match std::fs::read_to_string(proc_dir.join("maps")) {
        Ok(text) => parse_memory_maps(&text, now_ms),
        Err(error) => ProcessMemoryMaps {
            state: state_for_status(status_from_io_error(&error), now_ms),
            ..ProcessMemoryMaps::default()
        },
    }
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
    }
}

fn parse_memory_region_line(line: &str) -> Option<MemoryRegion> {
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
