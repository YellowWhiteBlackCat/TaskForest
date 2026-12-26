//! Bounded, read-only process memory string and signature probing.
//!
//! The probe opens `/proc/<pid>/mem` read-only and reads at most
//! [`MAX_MEMORY_PROBE_REGIONS`] readable, non-special mappings, each capped at
//! [`MAX_MEMORY_PROBE_BYTES_PER_REGION`] bytes from the mapping start. It never
//! attaches, stops, modifies, or writes to the target process; the kernel's
//! ptrace access check remains the privilege boundary and a denial becomes a
//! typed `PermissionDenied` probe state instead of an empty success. Kernel
//! synthetic mappings such as `[vvar]` and `[vsyscall]` are skipped because
//! they are not ordinary process memory.

use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::path::Path;

use taskforest_core::core::device_state::{DeviceState, DeviceStatus};
use taskforest_core::core::process_telemetry::{
    MAX_MEMORY_PROBE_BYTES_PER_REGION, MAX_MEMORY_PROBE_REGIONS, MAX_MEMORY_PROBE_SIGNATURES,
    MAX_MEMORY_PROBE_STRINGS, MemoryRegion, MemoryStringProbe, detect_memory_signatures,
    extract_printable_strings,
};

use super::{state_for_status, status_from_io_error};

fn skipped_kernel_region(region: &MemoryRegion) -> bool {
    region
        .pathname
        .as_deref()
        .is_some_and(|path| matches!(path, "[vvar]" | "[vvar_vclock]" | "[vsyscall]" | "[vdso]"))
}

fn failed_probe(status: DeviceStatus, now_ms: u64) -> MemoryStringProbe {
    MemoryStringProbe {
        state: state_for_status(status, now_ms),
        ..MemoryStringProbe::default()
    }
}

fn read_bounded_window(file: &File, address: u64, buffer: &mut [u8]) -> io::Result<usize> {
    let mut total = 0_usize;
    while total < buffer.len() {
        let offset = address.saturating_add(total as u64);
        match file.read_at(&mut buffer[total..], offset) {
            Ok(0) => break,
            Ok(read) => total = total.saturating_add(read),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => {
                if total > 0 {
                    return Ok(total);
                }
                return Err(error);
            }
        }
    }
    Ok(total)
}

/// Probe one process address space read-only through its procfs directory.
///
/// A missing/unreadable `/proc/<pid>/mem` or a kernel access denial returns a
/// typed unavailable state. A successful open yields a healthy receipt even
/// when individual mapping windows cannot be read (for example an unpopulated
/// page raced during collection); every bound hit is recorded in `truncated`.
pub(super) fn collect_memory_probe_from_proc_dir(
    proc_dir: &Path,
    regions: &[MemoryRegion],
    now_ms: u64,
) -> MemoryStringProbe {
    let file = match File::open(proc_dir.join("mem")) {
        Ok(file) => file,
        Err(error) => return failed_probe(status_from_io_error(&error), now_ms),
    };
    let mut readable: Vec<&MemoryRegion> = regions
        .iter()
        .filter(|region| {
            region.readable && region.end > region.start && !skipped_kernel_region(region)
        })
        .collect();
    readable.sort_by_key(|region| region.start);
    let mut probe = MemoryStringProbe {
        state: DeviceState::healthy(now_ms),
        ..MemoryStringProbe::default()
    };
    if readable.len() > MAX_MEMORY_PROBE_REGIONS {
        probe.truncated = true;
    }
    for region in readable.into_iter().take(MAX_MEMORY_PROBE_REGIONS) {
        let size = region.size_bytes();
        let window =
            usize::try_from(size.min(MAX_MEMORY_PROBE_BYTES_PER_REGION as u64)).unwrap_or(0);
        if window == 0 {
            continue;
        }
        if size > window as u64 {
            probe.truncated = true;
        }
        let mut buffer = vec![0_u8; window];
        let bytes_read = match read_bounded_window(&file, region.start, &mut buffer) {
            Ok(bytes_read) => bytes_read,
            Err(error) => {
                if error.kind() == io::ErrorKind::PermissionDenied {
                    if probe.scanned_regions == 0 {
                        return failed_probe(DeviceStatus::PermissionDenied, now_ms);
                    }
                    break;
                }
                if error.kind() == io::ErrorKind::NotFound {
                    if probe.scanned_regions == 0 {
                        return failed_probe(DeviceStatus::Stale, now_ms);
                    }
                    break;
                }
                continue;
            }
        };
        if bytes_read == 0 {
            continue;
        }
        probe.scanned_regions = probe.scanned_regions.saturating_add(1);
        probe.scanned_bytes = probe
            .scanned_bytes
            .saturating_add(u64::try_from(bytes_read).unwrap_or(0));
        let remaining_strings = MAX_MEMORY_PROBE_STRINGS.saturating_sub(probe.strings.len());
        if remaining_strings > 0 {
            let found =
                extract_printable_strings(region.start, &buffer[..bytes_read], remaining_strings);
            if found.len() >= remaining_strings {
                probe.truncated = true;
            }
            probe.strings.extend(found);
        }
        let remaining_signatures =
            MAX_MEMORY_PROBE_SIGNATURES.saturating_sub(probe.signatures.len());
        if remaining_signatures > 0 {
            let found =
                detect_memory_signatures(region.start, &buffer[..bytes_read], remaining_signatures);
            if found.len() >= remaining_signatures {
                probe.truncated = true;
            }
            probe.signatures.extend(found);
        }
    }
    probe
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_memory_probe_tests.rs"]
mod tests;
