//! Safe read-only process memory string and signature probing.
//!
//! The platform provider reads bounded byte windows from readable memory
//! regions through `/proc/<pid>/mem`; this module owns the pure extraction of
//! printable strings and recognizable binary magic signatures, plus the typed
//! probe receipt carried by the memory-maps facet.

use serde::{Deserialize, Serialize};

use crate::core::device_state::DeviceState;

/// Maximum memory regions sampled by one probe pass.
pub const MAX_MEMORY_PROBE_REGIONS: usize = 4;
/// Maximum bytes read from one sampled region.
pub const MAX_MEMORY_PROBE_BYTES_PER_REGION: usize = 4_096;
/// Maximum printable strings retained by one probe.
pub const MAX_MEMORY_PROBE_STRINGS: usize = 16;
/// Maximum binary signatures retained by one probe.
pub const MAX_MEMORY_PROBE_SIGNATURES: usize = 8;
/// Minimum printable ASCII run length counted as a string.
pub const MIN_MEMORY_PROBE_STRING_LEN: usize = 4;

/// One printable ASCII string observed at a virtual address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryStringMatch {
    pub address: u64,
    pub value: String,
}

/// Recognized executable or script magic signature found in probed bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemorySignatureKind {
    Elf,
    Pe,
    MachO,
    Script,
}

impl MemorySignatureKind {
    /// Stable machine token for diagnostics and presentation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Elf => "elf",
            Self::Pe => "pe",
            Self::MachO => "macho",
            Self::Script => "script",
        }
    }
}

/// One binary signature found at a virtual address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemorySignatureMatch {
    pub address: u64,
    pub kind: MemorySignatureKind,
}

/// Bounded read-only probe receipt for one process address space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MemoryStringProbe {
    /// Probe state: `PermissionDenied` when `/proc/<pid>/mem` cannot be read.
    pub state: DeviceState,
    pub scanned_regions: u32,
    pub scanned_bytes: u64,
    /// Whether the probe hit its region/byte/string bound before exhausting
    /// the readable address space.
    pub truncated: bool,
    pub strings: Vec<MemoryStringMatch>,
    pub signatures: Vec<MemorySignatureMatch>,
}

/// Extract printable ASCII runs of at least [`MIN_MEMORY_PROBE_STRING_LEN`]
/// bytes from one bounded memory window, retaining at most `limit` strings.
#[must_use]
pub fn extract_printable_strings(
    base_address: u64,
    bytes: &[u8],
    limit: usize,
) -> Vec<MemoryStringMatch> {
    let mut strings = Vec::new();
    if limit == 0 {
        return strings;
    }
    let mut start = None;
    let mut run = String::new();
    let flush =
        |run: &mut String, start: &mut Option<usize>, strings: &mut Vec<MemoryStringMatch>| {
            if let Some(origin) = start.take() {
                if run.len() >= MIN_MEMORY_PROBE_STRING_LEN {
                    strings.push(MemoryStringMatch {
                        address: base_address.saturating_add(origin as u64),
                        value: std::mem::take(run),
                    });
                } else {
                    run.clear();
                }
            }
        };
    for (offset, byte) in bytes.iter().copied().enumerate() {
        if (0x20..=0x7e).contains(&byte) {
            if start.is_none() {
                start = Some(offset);
            }
            run.push(byte as char);
        } else {
            flush(&mut run, &mut start, &mut strings);
            if strings.len() >= limit {
                return strings;
            }
        }
    }
    flush(&mut run, &mut start, &mut strings);
    strings.truncate(limit);
    strings
}

fn is_macho_magic(bytes: &[u8]) -> bool {
    matches!(
        bytes,
        [0xfe, 0xed, 0xfa, 0xce]
            | [0xfe, 0xed, 0xfa, 0xcf]
            | [0xce, 0xfa, 0xed, 0xfe]
            | [0xcf, 0xfa, 0xed, 0xfe]
            | [0xca, 0xfe, 0xba, 0xbe]
            | [0xbe, 0xba, 0xfe, 0xca]
    )
}

fn pe_magic_at(bytes: &[u8], offset: usize) -> bool {
    let Some(tail) = bytes.get(offset..) else {
        return false;
    };
    if !tail.starts_with(b"MZ") {
        return false;
    }
    let Some(lfanew_bytes) = tail.get(0x3c..0x40) else {
        return false;
    };
    let lfanew = u32::from_le_bytes([
        lfanew_bytes[0],
        lfanew_bytes[1],
        lfanew_bytes[2],
        lfanew_bytes[3],
    ]) as usize;
    tail.get(lfanew..lfanew.saturating_add(4)) == Some(b"PE\0\0")
}

/// Detect executable/script magic signatures in one bounded memory window,
/// retaining at most `limit` findings ordered by address.
#[must_use]
pub fn detect_memory_signatures(
    base_address: u64,
    bytes: &[u8],
    limit: usize,
) -> Vec<MemorySignatureMatch> {
    let mut signatures = Vec::new();
    if limit == 0 {
        return signatures;
    }
    for offset in 0..bytes.len() {
        let tail = &bytes[offset..];
        let kind = if tail.starts_with(&[0x7f, b'E', b'L', b'F']) {
            Some(MemorySignatureKind::Elf)
        } else if pe_magic_at(bytes, offset) {
            Some(MemorySignatureKind::Pe)
        } else if tail.len() >= 4 && is_macho_magic(&tail[..4]) {
            Some(MemorySignatureKind::MachO)
        } else if tail.starts_with(b"#!")
            && (offset == 0 || bytes.get(offset.wrapping_sub(1)) == Some(&b'\n'))
        {
            Some(MemorySignatureKind::Script)
        } else {
            None
        };
        if let Some(kind) = kind {
            signatures.push(MemorySignatureMatch {
                address: base_address.saturating_add(offset as u64),
                kind,
            });
            if signatures.len() >= limit {
                break;
            }
        }
    }
    signatures
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_memory_probe_tests.rs"]
mod tests;
