//! Per-process virtual-memory region inventory: the typed VMA map a
//! provider collected from the process address space. Each region is
//! one contiguous mapping with its permission flags and backing
//! pathname; the inventory is capped by the provider with the
//! unlisted remainder reported as a truncated count, never silently
//! presented as the whole address space.

use serde::{Deserialize, Serialize};

use crate::core::device_state::DeviceState;

/// One contiguous virtual-memory region (VMA) from a process's
/// address-space map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryRegion {
    pub start: u64,
    pub end: u64,
    pub readable: bool,
    pub writable: bool,
    pub executable: bool,
    /// Shared (`s`) versus private (`p`) mapping permission.
    pub shared: bool,
    pub file_offset: u64,
    pub inode: u64,
    /// Verbatim map pathname (`/usr/lib/libc.so`, `/dev/shm/seg`,
    /// `[heap]`, ...); `None` for anonymous mappings with no name.
    pub pathname: Option<String>,
}

impl MemoryRegion {
    #[must_use]
    pub fn size_bytes(&self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    /// Whether this region is a shared-memory segment: a shared
    /// mapping backed by a tmpfs/memfd object rather than a
    /// regular file. Anonymous shared mappings and heap/stack
    /// specials never qualify.
    #[must_use]
    pub fn is_shared_memory(&self) -> bool {
        if !self.shared {
            return false;
        }
        self.pathname.as_deref().is_some_and(|path| {
            path.starts_with("/dev/shm/")
                || path.starts_with("/memfd:")
                || path.starts_with("memfd:")
        })
    }
}

/// The bounded VMA inventory for one process plus the typed
/// collection state, mirroring the other process-insight facets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ProcessMemoryMaps {
    pub state: DeviceState,
    pub regions: Vec<MemoryRegion>,
    #[serde(default)]
    pub truncated_count: u64,
}
