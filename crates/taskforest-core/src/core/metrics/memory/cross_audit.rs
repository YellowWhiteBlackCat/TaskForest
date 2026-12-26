//! Cross-process shared-memory mapping identity and correlation.
//!
//! Providers observe per-process mapping references from the operating
//! system's address-space inventory. The pathname classifier owns the
//! platform-neutral object identity rules, and the cross-audit fold
//! correlates references to the same object across process boundaries.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Maximum correlated shared-memory segments carried by one audit.
pub const MAX_SHARED_MEMORY_CROSS_AUDIT_SEGMENTS: usize = 64;

/// Shared-memory object family identified by a mapped pathname.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharedMemoryMappingKind {
    Posix,
    Sysv,
    Memfd,
}

impl SharedMemoryMappingKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Posix => "posix",
            Self::Sysv => "sysv",
            Self::Memfd => "memfd",
        }
    }
}

/// One process's aggregated observation of one shared-memory object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedMemoryMappingReference {
    pub pid: u32,
    pub kind: SharedMemoryMappingKind,
    /// Canonical object name within its kind: the `/dev/shm` entry name,
    /// the SysV hexadecimal key token, or the memfd name.
    pub name: String,
    /// Kernel object identity: the mapped inode (the SysV shmid for a
    /// System V mapping).
    pub inode: u64,
    /// Mapping regions observed in this process for the object.
    pub mapping_count: u64,
    /// Sum of the observed mapping region sizes in bytes.
    pub mapped_bytes: u64,
}

/// One shared-memory object correlated across all observed processes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedMemoryCrossReference {
    pub kind: SharedMemoryMappingKind,
    pub name: String,
    pub inode: u64,
    /// Unique observed PIDs, ascending.
    pub pids: Vec<u32>,
    pub mapping_count: u64,
    pub mapped_bytes: u64,
}

impl SharedMemoryCrossReference {
    /// Whether more than one process was observed mapping this object.
    #[must_use]
    pub fn crosses_processes(&self) -> bool {
        self.pids.len() > 1
    }
}

/// Bounded shared-memory cross-process audit result.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedMemoryCrossAudit {
    #[serde(default)]
    pub segments: Vec<SharedMemoryCrossReference>,
    /// Observed correlated segments omitted by the deterministic bound.
    #[serde(default)]
    pub truncated_count: u64,
}

impl SharedMemoryCrossAudit {
    /// Whether no observation or truncated remainder is present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty() && self.truncated_count == 0
    }

    /// Number of carried segments observed in more than one process.
    #[must_use]
    pub fn cross_process_count(&self) -> usize {
        self.segments
            .iter()
            .filter(|segment| segment.crosses_processes())
            .count()
    }
}

/// Classify a mapped pathname into its shared-memory family and canonical
/// name. A trailing kernel `` (deleted)`` suffix is removed first; glibc
/// named semaphores under `/dev/shm/sem.*` are not shared memory and are
/// rejected. Returns `None` for ordinary files, anonymous mappings, and
/// malformed SysV key tokens.
#[must_use]
pub fn classify_shared_memory_mapping(pathname: &str) -> Option<(SharedMemoryMappingKind, &str)> {
    let path = pathname.strip_suffix(" (deleted)").unwrap_or(pathname);
    if let Some(name) = path.strip_prefix("/dev/shm/") {
        if name.is_empty() || name.starts_with("sem.") || name.contains('/') {
            return None;
        }
        return Some((SharedMemoryMappingKind::Posix, name));
    }
    if let Some(hex) = path.strip_prefix("/SYSV") {
        if hex.len() == 8 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Some((SharedMemoryMappingKind::Sysv, hex));
        }
        return None;
    }
    if let Some(name) = path
        .strip_prefix("/memfd:")
        .or_else(|| path.strip_prefix("memfd:"))
    {
        return Some((SharedMemoryMappingKind::Memfd, name));
    }
    None
}

/// Fold observed per-process shared-memory mapping references into
/// correlated segment records ordered by descending PID-reference count,
/// descending mapped bytes, kind, name, and inode, bounded to
/// [`MAX_SHARED_MEMORY_CROSS_AUDIT_SEGMENTS`] carried segments. References
/// with no observed mapping or PID zero are ignored. The remainder is
/// reported as `truncated_count`, never silently dropped.
#[must_use]
pub fn shared_memory_cross_audit(
    mappings: &[SharedMemoryMappingReference],
) -> SharedMemoryCrossAudit {
    struct Accumulator {
        pids: BTreeSet<u32>,
        mapping_count: u64,
        mapped_bytes: u64,
    }

    let mut grouped: BTreeMap<(SharedMemoryMappingKind, String, u64), Accumulator> =
        BTreeMap::new();
    for mapping in mappings {
        if mapping.pid == 0 || mapping.mapping_count == 0 {
            continue;
        }
        let entry = grouped
            .entry((mapping.kind, mapping.name.clone(), mapping.inode))
            .or_insert_with(|| Accumulator {
                pids: BTreeSet::new(),
                mapping_count: 0,
                mapped_bytes: 0,
            });
        entry.pids.insert(mapping.pid);
        entry.mapping_count = entry.mapping_count.saturating_add(mapping.mapping_count);
        entry.mapped_bytes = entry.mapped_bytes.saturating_add(mapping.mapped_bytes);
    }

    let mut segments: Vec<SharedMemoryCrossReference> = grouped
        .into_iter()
        .map(
            |((kind, name, inode), accumulator)| SharedMemoryCrossReference {
                kind,
                name,
                inode,
                pids: accumulator.pids.into_iter().collect(),
                mapping_count: accumulator.mapping_count,
                mapped_bytes: accumulator.mapped_bytes,
            },
        )
        .collect();
    segments.sort_by(|left, right| {
        right
            .pids
            .len()
            .cmp(&left.pids.len())
            .then_with(|| right.mapped_bytes.cmp(&left.mapped_bytes))
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.inode.cmp(&right.inode))
    });
    let total = segments.len();
    segments.truncate(MAX_SHARED_MEMORY_CROSS_AUDIT_SEGMENTS);
    let truncated_count = u64::try_from(total.saturating_sub(segments.len())).unwrap_or(u64::MAX);
    SharedMemoryCrossAudit {
        segments,
        truncated_count,
    }
}
