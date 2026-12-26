//! Per-process virtual-memory region inventory: the typed VMA map a
//! provider collected from the process address space. Each region is
//! one contiguous mapping with its permission flags and backing
//! pathname; the inventory is capped by the provider with the
//! unlisted remainder reported as a truncated count, never silently
//! presented as the whole address space.

use serde::{Deserialize, Serialize};

use crate::core::device_state::DeviceState;

use super::memory_probe::MemoryStringProbe;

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

/// Kind of code-injection indicator observed in a memory map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeInjectionIndicatorKind {
    /// A mapping is both writable and executable.
    WritableExecutable,
    /// An executable mapping has no backing pathname (anonymous memory).
    AnonymousExecutable,
}

/// Allocator runtime inferred from mapped address-space signatures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllocatorRuntime {
    /// System allocator using the brk heap (`[heap]`) with no alternate
    /// allocator library mapped.
    SystemBrk,
    Jemalloc,
    Tcmalloc,
    Mimalloc,
    Scudo,
}

impl AllocatorRuntime {
    /// Stable machine name for the runtime.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SystemBrk => "system_brk",
            Self::Jemalloc => "jemalloc",
            Self::Tcmalloc => "tcmalloc",
            Self::Mimalloc => "mimalloc",
            Self::Scudo => "scudo",
        }
    }
}

/// Heuristic heap-topology inference from a process's VMA inventory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AllocatorInference {
    /// Allocator runtimes suggested by mapped libraries or the brk heap.
    pub runtimes: Vec<AllocatorRuntime>,
    /// Private writable non-executable heap/arena region count.
    pub arena_regions: u32,
    /// Total bytes across the inferred heap/arena regions.
    pub heap_bytes: u64,
    /// Layout size dispersion `1 - largest/total`, in percent. `None` when
    /// no heap/arena bytes were observed.
    pub fragmentation_pct: Option<f32>,
}

/// Infer heap topology and allocator signatures from a VMA inventory.
///
/// This is a layout-signature heuristic, never allocator introspection: a
/// mapped allocator library names its runtime, otherwise a `[heap]` mapping
/// is consistent with the system brk allocator. Heap/arena regions are the
/// `[heap]` mapping plus anonymous private writable non-executable regions;
/// their size dispersion (`1 - largest/total`) is the fragmentation metric.
/// An inventory with no allocator library, brk heap, or arena region yields
/// `None` rather than a guessed allocator.
#[must_use]
pub fn infer_userspace_allocator(regions: &[MemoryRegion]) -> Option<AllocatorInference> {
    use AllocatorRuntime::{Jemalloc, Mimalloc, Scudo, SystemBrk, Tcmalloc};
    let mut runtimes: Vec<AllocatorRuntime> = Vec::new();
    let mut arena_regions = 0_u32;
    let mut heap_bytes = 0_u64;
    let mut largest = 0_u64;
    let mut brk_heap = false;
    for region in regions {
        let size = region.size_bytes();
        match region.pathname.as_deref() {
            Some("[heap]") => {
                brk_heap = true;
                arena_regions = arena_regions.saturating_add(1);
                heap_bytes = heap_bytes.saturating_add(size);
                largest = largest.max(size);
            }
            Some(path) => {
                let file = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
                let runtime = if file.contains("libjemalloc") {
                    Some(Jemalloc)
                } else if file.contains("libtcmalloc") {
                    Some(Tcmalloc)
                } else if file.contains("libmimalloc") {
                    Some(Mimalloc)
                } else if file.contains("libscudo") {
                    Some(Scudo)
                } else {
                    None
                };
                if let Some(runtime) = runtime
                    && !runtimes.contains(&runtime)
                {
                    runtimes.push(runtime);
                }
            }
            None if region.writable && !region.shared && !region.executable => {
                arena_regions = arena_regions.saturating_add(1);
                heap_bytes = heap_bytes.saturating_add(size);
                largest = largest.max(size);
            }
            None => {}
        }
    }
    if runtimes.is_empty() && brk_heap {
        runtimes.push(SystemBrk);
    }
    if runtimes.is_empty() && arena_regions == 0 {
        return None;
    }
    runtimes.sort_unstable();
    let fragmentation_pct = (heap_bytes > 0)
        .then(|| (((heap_bytes - largest) as f64 / heap_bytes as f64) * 100.0) as f32);
    Some(AllocatorInference {
        runtimes,
        arena_regions,
        heap_bytes,
        fragmentation_pct,
    })
}

/// One virtual-memory region flagged as a code-injection indicator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeInjectionIndicator {
    /// First virtual address of the flagged region.
    pub start: u64,
    /// First virtual address after the flagged region.
    pub end: u64,
    /// Why the region was flagged.
    pub kind: CodeInjectionIndicatorKind,
}

/// Scan a process's virtual-memory regions for code-injection indicators.
///
/// Two documented conditions qualify: a mapping that is simultaneously
/// writable and executable (a W^X violation commonly used to stage injected
/// code), and an executable mapping with no backing pathname (anonymous
/// executable memory outside the named kernel synthetic mappings such as
/// `[vdso]`). Each region yields at most one indicator, with the W+X
/// condition taking precedence, and the result is ordered by ascending start
/// address. An empty inventory yields no indicators.
#[must_use]
pub fn code_injection_indicators(regions: &[MemoryRegion]) -> Vec<CodeInjectionIndicator> {
    let mut indicators: Vec<CodeInjectionIndicator> = regions
        .iter()
        .filter_map(|region| {
            let kind = if region.writable && region.executable {
                CodeInjectionIndicatorKind::WritableExecutable
            } else if region.executable && region.pathname.is_none() {
                CodeInjectionIndicatorKind::AnonymousExecutable
            } else {
                return None;
            };
            Some(CodeInjectionIndicator {
                start: region.start,
                end: region.end,
                kind,
            })
        })
        .collect();
    indicators.sort_by_key(|indicator| indicator.start);
    indicators
}

/// The bounded VMA inventory for one process plus the typed
/// collection state, mirroring the other process-insight facets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ProcessMemoryMaps {
    pub state: DeviceState,
    pub regions: Vec<MemoryRegion>,
    #[serde(default)]
    pub truncated_count: u64,
    /// The two-tier rollup summary folded from the lightweight
    /// `/proc/<pid>/smaps_rollup` sample collected alongside the map,
    /// resolving the detailed per-area metrics on drilldown.
    #[serde(default)]
    pub rollup: Option<MemoryRollup>,
    /// Bounded read-only string/signature probe receipt, when the provider
    /// sampled the process address space. `None` means no probe was attempted
    /// or the platform cannot read process memory.
    #[serde(default)]
    pub string_probe: Option<MemoryStringProbe>,
}

/// Lightweight process-wide smaps rollup summary (Linux
/// `/proc/<pid>/smaps_rollup`).
///
/// The kernel's writeback-pressure verdict for a process's dirty-page
/// backlog, derived purely from the observed rollup counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WritebackPressure {
    /// Dirty accumulation stays within the documented normal band.
    Normal,
    /// Dirty accumulation crosses the documented writeback-pressure band.
    Elevated,
}

impl WritebackPressure {
    /// Stable machine name for the verdict.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Elevated => "elevated",
        }
    }
}

/// Dirty-page accumulation (private + shared) relative to the process's
/// resident footprint.
///
/// The verdict is a documented pure rule over the observed counters: the
/// accumulated dirty bytes are compared against one quarter of the observed
/// RSS, i.e. dirty pages at or above 25% of resident memory cross the
/// writeback-pressure band. Any absent counter yields `None` rather than a
/// default verdict.
#[must_use]
pub fn writeback_pressure(rollup: &MemoryRollup) -> Option<WritebackPressure> {
    let dirty = rollup
        .private_dirty_bytes?
        .saturating_add(rollup.shared_dirty_bytes?);
    let rss = rollup.rss_bytes?;
    if rss == 0 {
        return Some(WritebackPressure::Normal);
    }
    Some(if dirty.saturating_mul(4) >= rss {
        WritebackPressure::Elevated
    } else {
        WritebackPressure::Normal
    })
}

/// Every counter is an independently-absent optional so a kernel or a
/// restricted procfs mount that hides one counter never turns an already
/// readable rollup into a fabricated zero or a failed facet. The provider
/// folds this as the lightweight tier and resolves the detailed per-area
/// metrics on drilldown, matching the process-list sample tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MemoryRollup {
    #[serde(default)]
    pub rss_bytes: Option<u64>,
    #[serde(default)]
    pub pss_bytes: Option<u64>,
    #[serde(default)]
    pub shared_clean_bytes: Option<u64>,
    #[serde(default)]
    pub shared_dirty_bytes: Option<u64>,
    #[serde(default)]
    pub private_clean_bytes: Option<u64>,
    #[serde(default)]
    pub private_dirty_bytes: Option<u64>,
    #[serde(default)]
    pub referenced_bytes: Option<u64>,
    #[serde(default)]
    pub anonymous_bytes: Option<u64>,
    #[serde(default)]
    pub anon_huge_pages_bytes: Option<u64>,
    #[serde(default)]
    pub swap_bytes: Option<u64>,
    #[serde(default)]
    pub locked_bytes: Option<u64>,
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_memory_maps_tests.rs"]
mod tests;
