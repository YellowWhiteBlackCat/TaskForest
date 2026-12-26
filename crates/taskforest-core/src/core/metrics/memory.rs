//! Memory telemetry metrics: total/used/available and swap scalar observations
//! with availability, plus optional page-state composition, virtual-memory
//! commitment, and compressed-memory/swap accounting.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{OptionalObservation, ScalarAvailability, ScalarObservation};
use crate::core::FailureKind;

mod optional;
pub use optional::{
    MemoryCompositionObservations, MemoryCompressionObservations, MemoryModuleObservations,
    MemoryOptionalObservations, VirtualMemoryCommitObservations,
};
mod cross_audit;
pub use cross_audit::{
    MAX_SHARED_MEMORY_CROSS_AUDIT_SEGMENTS, SharedMemoryCrossAudit, SharedMemoryCrossReference,
    SharedMemoryMappingKind, SharedMemoryMappingReference, classify_shared_memory_mapping,
    shared_memory_cross_audit,
};

/// One System V shared-memory segment from the provider's IPC
/// inventory: kernel identity, permission mode, size, attachment
/// count, and creator/last-operator pids when the kernel reports
/// them (`None` when the kernel records no pid).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SysvShmSegment {
    pub id: i64,
    pub key: i64,
    pub perms: u32,
    pub size_bytes: u64,
    pub creator_pid: Option<u32>,
    pub last_pid: Option<u32>,
    pub attached_count: u64,
}

/// One POSIX shared-memory object from the provider's `/dev/shm` inventory:
/// the directory entry name, the low nine permission bits, and its size.
/// Named semaphores (`sem.*`) share the directory and are excluded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PosixShmSegment {
    pub name: String,
    pub perms: u32,
    pub size_bytes: u64,
}

/// Identity of one shared-memory segment flagged by the security audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "class", content = "id", rename_all = "snake_case")]
pub enum SharedMemorySegmentId {
    Sysv(i64),
    Posix(String),
}

/// One shared-memory segment whose mode grants access beyond its owner:
/// world-readable (`0o004`) or world-writable (`0o002`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedMemoryExposure {
    pub segment: SharedMemorySegmentId,
    /// Low nine permission bits observed for the segment.
    pub perms: u32,
    pub world_readable: bool,
    pub world_writable: bool,
}

fn shared_memory_exposure(
    segment: SharedMemorySegmentId,
    perms: u32,
) -> Option<SharedMemoryExposure> {
    let perms = perms & 0o777;
    let world_readable = perms & 0o004 != 0;
    let world_writable = perms & 0o002 != 0;
    (world_readable || world_writable).then_some(SharedMemoryExposure {
        segment,
        perms,
        world_readable,
        world_writable,
    })
}

/// Audit POSIX and System V shared-memory segments for permissions exposed
/// beyond the owning user: world read (`0o004`) or world write (`0o002`).
/// The flags are independent, System V segments are ordered by id, and POSIX
/// objects by name. Uncollected inventories yield no exposures.
#[must_use]
pub fn shared_memory_security_audit(
    sysv: &[SysvShmSegment],
    posix: &[PosixShmSegment],
) -> Vec<SharedMemoryExposure> {
    let mut exposures = Vec::new();
    let mut sysv_ordered: Vec<&SysvShmSegment> = sysv.iter().collect();
    sysv_ordered.sort_by_key(|segment| segment.id);
    for segment in sysv_ordered {
        if let Some(exposure) =
            shared_memory_exposure(SharedMemorySegmentId::Sysv(segment.id), segment.perms)
        {
            exposures.push(exposure);
        }
    }
    let mut posix_ordered: Vec<&PosixShmSegment> = posix.iter().collect();
    posix_ordered.sort_by(|left, right| left.name.cmp(&right.name));
    for object in posix_ordered {
        if let Some(exposure) = shared_memory_exposure(
            SharedMemorySegmentId::Posix(object.name.clone()),
            object.perms,
        ) {
            exposures.push(exposure);
        }
    }
    exposures
}

/// System-wide file-descriptor pool occupancy as the kernel reports
/// it (`/proc/sys/fs/file-nr`): allocated handles, allocated-but-
/// unused handles, and the kernel maximum. Saturation is judged
/// against `max`; the three counters are carried verbatim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FdPoolReadout {
    pub allocated: u64,
    pub unused: u64,
    pub max: u64,
}

/// One System V message queue from the provider's IPC inventory:
/// kernel identity, permission mode, queued bytes/messages, and
/// last sender/receiver pids when the kernel records them (`None`
/// when it records none).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SysvMessageQueue {
    pub key: i64,
    pub id: i64,
    pub perms: u32,
    /// Bytes currently queued (`cbytes`).
    pub bytes: u64,
    /// Messages currently queued (`qnum`) — the unread depth.
    pub depth: u64,
    pub last_sender_pid: Option<i32>,
    pub last_receiver_pid: Option<i32>,
    pub creator_uid: u32,
}

/// Message-queue inventory collected alongside the memory values:
/// System V queues with depths, POSIX queue names, and the kernel
/// queue-count/byte ceilings. Every lane stays independently empty
/// or `None` when its provider exposed nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageQueueInventory {
    #[serde(default)]
    pub sysv: Vec<SysvMessageQueue>,
    #[serde(default)]
    pub posix_names: Vec<String>,
    /// System-wide queue count ceiling (`msgmni`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_queues: Option<u64>,
    /// Per-queue byte ceiling (`msgmnb`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
    /// Per-message byte ceiling (`msgmax`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_msg_bytes: Option<u64>,
}

/// One System V semaphore set from the provider's IPC inventory:
/// kernel identity, permission mode, semaphore count in the set,
/// and creator uid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SysvSemaphoreSet {
    pub key: i64,
    pub id: i64,
    pub perms: u32,
    /// Number of semaphores in the set (`nsems`).
    pub count: u64,
    pub creator_uid: u32,
}

/// Observed consumer process mappings for one POSIX named semaphore.
/// Carried only when the provider's process-map scan completed within its
/// bounds; the presence of a name with no PIDs is a real zero-consumer
/// observation, while an absent consumer list means the scan did not run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PosixSemaphoreConsumers {
    pub name: String,
    #[serde(default)]
    pub pids: Vec<u32>,
}

/// Named-semaphore inventory collected alongside the memory
/// values: System V sets with counts plus POSIX semaphore names.
/// Per-semaphore values and holding processes have no file-based
/// enumeration source and are deliberately not claimed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemaphoreInventory {
    #[serde(default)]
    pub sysv: Vec<SysvSemaphoreSet>,
    #[serde(default)]
    pub posix_names: Vec<String>,
    /// Observed POSIX named-semaphore consumer mappings, or `None` when the
    /// provider did not complete a bounded process-map scan. A zero-consumer
    /// verdict requires `Some`; an unreadable or truncated scan stays absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posix_consumers: Option<Vec<PosixSemaphoreConsumers>>,
}

/// One active kernel file lock from `/proc/locks`: lock type and
/// class verbatim (`POSIX`/`ADVISORY`/...), access mode, owner pid,
/// device:inode identity, and the locked byte range (`None` end is
/// the kernel's `EOF` — to end of file).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileLockReadout {
    pub lock_type: String,
    pub lock_class: String,
    pub mode: String,
    pub pid: u32,
    pub device_inode: String,
    pub start: u64,
    pub end: Option<u64>,
}

#[cfg(test)]
#[path = "../../../tests/headless/metrics/memory.rs"]
mod tests;

/// Optional operating-system memory-state composition.
///
/// Each slot is independently optional because native providers do not share
/// one universal page-state taxonomy. A platform should populate only facts
/// whose semantics match these categories. This is the frozen schema-v1
/// flattened wire shape; the ZFS ARC fact is a v2 addition and exists only in
/// the typed `optional_observations.composition` group.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
struct MemoryComposition {
    /// Memory currently classified as active/recently used.
    #[serde(default)]
    pub active_bytes: Option<u64>,
    /// Memory currently classified as inactive or an early reclaim candidate.
    #[serde(default)]
    pub inactive_bytes: Option<u64>,
    /// Completely free physical memory, distinct from broadly available memory.
    #[serde(default, rename = "mem_free_bytes", alias = "free_bytes")]
    pub free_bytes: Option<u64>,
    /// Provider-classified reclaimable kernel or system memory.
    #[serde(
        default,
        rename = "slab_reclaimable_bytes",
        alias = "reclaimable_bytes"
    )]
    pub reclaimable_bytes: Option<u64>,
}

/// Optional virtual-address commitment accounting.
///
/// This can represent Linux committed address space and the equivalent Windows
/// commit charge/limit without naming either provider in the shared API.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
struct VirtualMemoryCommit {
    /// Virtual memory for which backing has been committed.
    #[serde(default)]
    pub committed_bytes: Option<u64>,
    /// Current provider-reported commitment ceiling.
    #[serde(default, rename = "commit_limit_bytes", alias = "limit_bytes")]
    pub limit_bytes: Option<u64>,
}

/// Optional compressed-memory and compressed-swap facts.
///
/// Resident compressed memory is deliberately separate from compressed swap:
/// Windows memory compression is not Linux zram, and neither should masquerade
/// as the other in a native adapter.
///
/// This is the frozen schema-v1 flattened wire shape. The zram `mm_stat`
/// depth facts (original/compressed/resident bytes) are v2 additions and
/// exist only in the typed `optional_observations.compression` group.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
struct MemoryCompression {
    /// Resident memory held in compressed form by the operating system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compressed_memory_used_bytes: Option<u64>,
    /// Used bytes in a compressed swap device or equivalent store.
    #[serde(
        default,
        rename = "zram_swap_used_bytes",
        alias = "compressed_swap_used_bytes"
    )]
    pub compressed_swap_used_bytes: Option<u64>,
    /// Configured capacity of that compressed swap store.
    #[serde(
        default,
        rename = "zram_total_bytes",
        alias = "compressed_swap_capacity_bytes"
    )]
    pub compressed_swap_capacity_bytes: Option<u64>,
    /// Whether an in-memory compressed cache fronts the swap backing store.
    #[serde(
        default,
        rename = "zswap_enabled",
        alias = "compressed_swap_cache_enabled"
    )]
    pub compressed_swap_cache_enabled: Option<bool>,
}

/// Independently fallible live memory measurements.
///
/// Schema-v1 compatibility values exist only in the private wire DTO. Consumers
/// use the typed accessors so an unavailable source cannot look like a measured
/// zero and a retained value cannot look current.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct MemoryScalarObservations {
    pub total_bytes: ScalarObservation<u64>,
    pub used_bytes: ScalarObservation<u64>,
    pub available_bytes: ScalarObservation<u64>,
    pub swap_total_bytes: ScalarObservation<u64>,
    pub swap_used_bytes: ScalarObservation<u64>,
    pub used_rate_mib_per_sec: ScalarObservation<f32>,
    /// Bytes paged into swap per second, derived from the kernel's cumulative
    /// `pswpin` counter. The first sample is unavailable because a rate needs
    /// two identity-bound counter readings.
    #[serde(default)]
    pub swap_in_bytes_per_sec: ScalarObservation<u64>,
    /// Bytes paged out of RAM per second, derived from the kernel's cumulative
    /// `pswpout` counter.
    #[serde(default)]
    pub swap_out_bytes_per_sec: ScalarObservation<u64>,
    /// Pages scanned by direct reclaim per second, derived from the
    /// kernel's cumulative `pgscan_direct` counter (Linux vmstat).
    /// Platforms without the counter report unavailable, never zero.
    #[serde(default)]
    pub direct_scan_pages_per_sec: ScalarObservation<u64>,
    /// Compaction stalls per second, derived from the kernel's
    /// cumulative `compact_stall` counter (Linux vmstat).
    #[serde(default)]
    pub compaction_stall_per_sec: ScalarObservation<u64>,
    /// Transparent-huge-page fault allocations per second, derived
    /// from the kernel's cumulative `thp_fault_alloc` counter.
    #[serde(default)]
    pub thp_fault_alloc_per_sec: ScalarObservation<u64>,
}

impl MemoryScalarObservations {
    /// Retain prior successful values only as stale when a field fails.
    #[must_use]
    pub fn retain_previous(self, previous: Self) -> Self {
        Self {
            total_bytes: self.total_bytes.retain_previous(previous.total_bytes),
            used_bytes: self.used_bytes.retain_previous(previous.used_bytes),
            available_bytes: self
                .available_bytes
                .retain_previous(previous.available_bytes),
            swap_total_bytes: self
                .swap_total_bytes
                .retain_previous(previous.swap_total_bytes),
            swap_used_bytes: self
                .swap_used_bytes
                .retain_previous(previous.swap_used_bytes),
            used_rate_mib_per_sec: self
                .used_rate_mib_per_sec
                .retain_previous(previous.used_rate_mib_per_sec),
            swap_in_bytes_per_sec: self
                .swap_in_bytes_per_sec
                .retain_previous(previous.swap_in_bytes_per_sec),
            swap_out_bytes_per_sec: self
                .swap_out_bytes_per_sec
                .retain_previous(previous.swap_out_bytes_per_sec),
            direct_scan_pages_per_sec: self
                .direct_scan_pages_per_sec
                .retain_previous(previous.direct_scan_pages_per_sec),
            compaction_stall_per_sec: self
                .compaction_stall_per_sec
                .retain_previous(previous.compaction_stall_per_sec),
            thp_fault_alloc_per_sec: self
                .thp_fault_alloc_per_sec
                .retain_previous(previous.thp_fault_alloc_per_sec),
        }
    }

    #[must_use]
    pub fn unavailable(failure: FailureKind) -> Self {
        Self {
            total_bytes: ScalarObservation::unavailable(failure),
            used_bytes: ScalarObservation::unavailable(failure),
            available_bytes: ScalarObservation::unavailable(failure),
            swap_total_bytes: ScalarObservation::unavailable(failure),
            swap_used_bytes: ScalarObservation::unavailable(failure),
            used_rate_mib_per_sec: ScalarObservation::unavailable(failure),
            swap_in_bytes_per_sec: ScalarObservation::unavailable(failure),
            swap_out_bytes_per_sec: ScalarObservation::unavailable(failure),
            direct_scan_pages_per_sec: ScalarObservation::unavailable(failure),
            compaction_stall_per_sec: ScalarObservation::unavailable(failure),
            thp_fault_alloc_per_sec: ScalarObservation::unavailable(failure),
        }
    }
}

/// Structured detailed memory breakdown.
#[derive(Debug, Clone, Default)]
pub struct MemoryMetrics {
    /// Authoritative typed truth for live memory scalars.
    scalar_observations: MemoryScalarObservations,
    /// Authoritative typed truth for optional memory enrichments.
    optional_observations: MemoryOptionalObservations,
}

/// Compatibility-only schema-v1 memory shape. Canonical memory state owns no
/// duplicate scalar, composition, module, commit, compression, or rate fields.
#[derive(Serialize, Deserialize, Default)]
struct MemoryMetricsWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    total_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    used_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    available_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cached_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    buffers_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    swap_total_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    swap_used_bytes: Option<u64>,
    #[serde(default)]
    scalar_observations: MemoryScalarObservations,
    #[serde(default)]
    optional_observations: MemoryOptionalObservations,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hardware_reserved_bytes: Option<u64>,
    #[serde(default, flatten)]
    composition: MemoryComposition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    speed_mhz: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    slots_used: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    slots_total: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    module_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    module_manufacturer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    module_form_factor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    module_part_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    module_serial_number: Option<String>,
    #[serde(default, flatten)]
    virtual_memory_commit: VirtualMemoryCommit,
    #[serde(default, flatten)]
    compression: MemoryCompression,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mem_used_rate_mbps: Option<f32>,
}

impl Serialize for MemoryMetrics {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let scalar = &self.scalar_observations;
        let optional = &self.optional_observations;
        MemoryMetricsWire {
            total_bytes: legacy_scalar_projection(&scalar.total_bytes),
            used_bytes: legacy_scalar_projection(&scalar.used_bytes),
            available_bytes: legacy_scalar_projection(&scalar.available_bytes),
            cached_bytes: legacy_optional_projection(&optional.composition.cached_bytes),
            buffers_bytes: legacy_optional_projection(&optional.composition.buffers_bytes),
            swap_total_bytes: legacy_scalar_projection(&scalar.swap_total_bytes),
            swap_used_bytes: legacy_scalar_projection(&scalar.swap_used_bytes),
            scalar_observations: *scalar,
            optional_observations: optional.clone(),
            hardware_reserved_bytes: legacy_optional_projection(&optional.hardware_reserved_bytes),
            composition: MemoryComposition {
                active_bytes: legacy_optional_projection(&optional.composition.active_bytes),
                inactive_bytes: legacy_optional_projection(&optional.composition.inactive_bytes),
                free_bytes: legacy_optional_projection(&optional.composition.free_bytes),
                reclaimable_bytes: legacy_optional_projection(
                    &optional.composition.reclaimable_bytes,
                ),
            },
            speed_mhz: legacy_optional_projection(&optional.modules.speed_mhz),
            slots_used: legacy_optional_projection(&optional.modules.slots_used),
            slots_total: legacy_optional_projection(&optional.modules.slots_total),
            module_type: legacy_optional_projection(&optional.modules.module_type),
            module_manufacturer: legacy_optional_projection(&optional.modules.manufacturer),
            module_form_factor: legacy_optional_projection(&optional.modules.form_factor),
            module_part_number: legacy_optional_projection(&optional.modules.part_number),
            module_serial_number: legacy_optional_projection(&optional.modules.serial_number),
            virtual_memory_commit: VirtualMemoryCommit {
                committed_bytes: legacy_optional_projection(
                    &optional.virtual_memory_commit.committed_bytes,
                ),
                limit_bytes: legacy_optional_projection(
                    &optional.virtual_memory_commit.limit_bytes,
                ),
            },
            compression: MemoryCompression {
                compressed_memory_used_bytes: legacy_optional_projection(
                    &optional.compression.compressed_memory_used_bytes,
                ),
                compressed_swap_used_bytes: legacy_optional_projection(
                    &optional.compression.compressed_swap_used_bytes,
                ),
                compressed_swap_capacity_bytes: legacy_optional_projection(
                    &optional.compression.compressed_swap_capacity_bytes,
                ),
                compressed_swap_cache_enabled: legacy_optional_projection(
                    &optional.compression.compressed_swap_cache_enabled,
                ),
            },
            mem_used_rate_mbps: legacy_scalar_projection(&scalar.used_rate_mib_per_sec),
        }
        .serialize(serializer)
    }
}

/// Hydrate typed observation fields from legacy schema-v1 mirror values.
///
/// One row per typed field that has a frozen schema-v1 mirror, naming the
/// legacy source expression — a flat key, a nested wire group, or a
/// pre-filtered value such as `nonempty(..)`. Typed-only additions without a
/// legacy mirror deliberately carry no row and stay `Unknown` on read. Every
/// row expands to the same guarded merge: typed truth wins, and only an
/// `Unknown` observation adopts the legacy value.
macro_rules! hydrate_legacy_fields {
    ($target:ident : $hydrate:path {
        $($($segment:ident).+ <- $source:expr),+ $(,)?
    }) => {
        $(
            $target.$($segment).+ = $hydrate($target.$($segment).+, $source);
        )+
    };
}

impl<'de> Deserialize<'de> for MemoryMetrics {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let wire = MemoryMetricsWire::deserialize(deserializer)?;
        let trustworthy_legacy_denominator = wire.total_bytes.is_some_and(|total| total > 0);
        let mut scalar = wire.scalar_observations;
        if trustworthy_legacy_denominator {
            hydrate_legacy_fields!(scalar: hydrate_legacy_scalar {
                total_bytes <- wire.total_bytes,
                used_bytes <- wire.used_bytes,
                available_bytes <- wire.available_bytes,
                swap_total_bytes <- wire.swap_total_bytes,
                swap_used_bytes <- wire.swap_used_bytes,
                used_rate_mib_per_sec <- wire.mem_used_rate_mbps,
            });
        }
        let trustworthy_optional_identity = scalar
            .total_bytes
            .current_value()
            .is_some_and(|total| *total > 0);
        let mut optional = wire.optional_observations;
        if trustworthy_optional_identity {
            hydrate_legacy_fields!(optional: hydrate_legacy_optional {
                composition.cached_bytes <- wire.cached_bytes,
                composition.buffers_bytes <- wire.buffers_bytes,
                composition.active_bytes <- wire.composition.active_bytes,
                composition.inactive_bytes <- wire.composition.inactive_bytes,
                composition.free_bytes <- wire.composition.free_bytes,
                composition.reclaimable_bytes <- wire.composition.reclaimable_bytes,
                hardware_reserved_bytes <- wire.hardware_reserved_bytes,
                modules.speed_mhz <- wire.speed_mhz,
                modules.slots_used <- wire.slots_used,
                modules.slots_total <- wire.slots_total,
                modules.module_type <- nonempty(wire.module_type),
                modules.manufacturer <- nonempty(wire.module_manufacturer),
                modules.form_factor <- nonempty(wire.module_form_factor),
                modules.part_number <- nonempty(wire.module_part_number),
                modules.serial_number <- nonempty(wire.module_serial_number),
                virtual_memory_commit.committed_bytes
                    <- wire.virtual_memory_commit.committed_bytes,
                virtual_memory_commit.limit_bytes <- wire.virtual_memory_commit.limit_bytes,
                compression.compressed_memory_used_bytes
                    <- wire.compression.compressed_memory_used_bytes,
                compression.compressed_swap_used_bytes
                    <- wire.compression.compressed_swap_used_bytes,
                compression.compressed_swap_capacity_bytes
                    <- wire.compression.compressed_swap_capacity_bytes,
                compression.compressed_swap_cache_enabled
                    <- wire.compression.compressed_swap_cache_enabled,
            });
        }
        Ok(Self {
            scalar_observations: scalar,
            optional_observations: optional,
        })
    }
}

impl MemoryMetrics {
    #[must_use]
    pub const fn scalar_observations(&self) -> &MemoryScalarObservations {
        &self.scalar_observations
    }

    #[must_use]
    pub fn current_swap_in_bytes_per_sec(&self) -> Option<u64> {
        self.scalar_observations
            .swap_in_bytes_per_sec
            .current_value()
            .copied()
    }

    #[must_use]
    pub fn current_swap_out_bytes_per_sec(&self) -> Option<u64> {
        self.scalar_observations
            .swap_out_bytes_per_sec
            .current_value()
            .copied()
    }

    #[must_use]
    pub fn current_direct_scan_pages_per_sec(&self) -> Option<u64> {
        self.scalar_observations
            .direct_scan_pages_per_sec
            .current_value()
            .copied()
    }

    #[must_use]
    pub fn current_compaction_stall_per_sec(&self) -> Option<u64> {
        self.scalar_observations
            .compaction_stall_per_sec
            .current_value()
            .copied()
    }

    #[must_use]
    pub fn current_thp_fault_alloc_per_sec(&self) -> Option<u64> {
        self.scalar_observations
            .thp_fault_alloc_per_sec
            .current_value()
            .copied()
    }

    #[must_use]
    pub const fn optional_observations(&self) -> &MemoryOptionalObservations {
        &self.optional_observations
    }

    #[must_use]
    pub fn from_observations(
        scalar_observations: MemoryScalarObservations,
        optional_observations: MemoryOptionalObservations,
    ) -> Self {
        Self {
            scalar_observations,
            optional_observations,
        }
    }

    #[must_use]
    pub const fn current_total_bytes(&self) -> Option<u64> {
        self.scalar_observations
            .total_bytes
            .current_value()
            .copied()
    }

    #[must_use]
    pub const fn current_used_bytes(&self) -> Option<u64> {
        self.scalar_observations.used_bytes.current_value().copied()
    }

    #[must_use]
    pub const fn current_available_bytes(&self) -> Option<u64> {
        self.scalar_observations
            .available_bytes
            .current_value()
            .copied()
    }

    /// Update live memory used and total byte observations.
    pub fn set_used_and_total(&mut self, used_bytes: u64, total_bytes: u64, observed_at_ms: u64) {
        self.scalar_observations.total_bytes =
            ScalarObservation::available(total_bytes, observed_at_ms);
        self.scalar_observations.used_bytes =
            ScalarObservation::available(used_bytes, observed_at_ms);
        self.scalar_observations.available_bytes =
            ScalarObservation::available(total_bytes.saturating_sub(used_bytes), observed_at_ms);
    }

    #[must_use]
    pub const fn current_swap_total_bytes(&self) -> Option<u64> {
        self.scalar_observations
            .swap_total_bytes
            .current_value()
            .copied()
    }

    #[must_use]
    pub const fn current_swap_used_bytes(&self) -> Option<u64> {
        self.scalar_observations
            .swap_used_bytes
            .current_value()
            .copied()
    }

    #[must_use]
    pub const fn current_used_rate_mib_per_sec(&self) -> Option<f32> {
        self.scalar_observations
            .used_rate_mib_per_sec
            .current_value()
            .copied()
    }

    /// Replace both canonical memory groups atomically.
    pub fn apply_observations(
        &mut self,
        scalar_observations: MemoryScalarObservations,
        optional_observations: MemoryOptionalObservations,
    ) {
        self.scalar_observations = scalar_observations;
        self.optional_observations = optional_observations;
    }

    pub fn retain_previous_observations(&mut self, previous: &Self) {
        let scalar_observations = self
            .scalar_observations
            .retain_previous(previous.scalar_observations);
        let optional_observations = self
            .optional_observations
            .clone()
            .retain_previous(previous.optional_observations.clone());
        self.scalar_observations = scalar_observations;
        self.optional_observations = optional_observations;
    }

    /// Percentage of physical memory in use when the total is known.
    #[must_use]
    pub fn used_percentage_observed(&self) -> Option<f32> {
        let total = self.current_total_bytes()?;
        let used = self.current_used_bytes()?;
        (total > 0).then_some((used as f64 / total as f64 * 100.0) as f32)
    }

    /// Percentage of swap in use when swap capacity is present.
    #[must_use]
    pub fn swap_percentage_observed(&self) -> Option<f32> {
        let total = self.current_swap_total_bytes()?;
        let used = self.current_swap_used_bytes()?;
        (total > 0).then_some((used as f64 / total as f64 * 100.0) as f32)
    }
}

const fn legacy_scalar_projection<T: Copy>(observation: &ScalarObservation<T>) -> Option<T> {
    if matches!(observation.availability(), ScalarAvailability::Available) {
        observation.current_value().copied()
    } else {
        None
    }
}

fn legacy_optional_projection<T: Clone>(observation: &OptionalObservation<T>) -> Option<T> {
    if !matches!(observation.availability(), ScalarAvailability::Available) {
        return None;
    }
    observation.current_value().cloned()
}

fn hydrate_legacy_scalar<T: Copy>(
    observation: ScalarObservation<T>,
    legacy: Option<T>,
) -> ScalarObservation<T> {
    if matches!(observation.availability(), ScalarAvailability::Unknown)
        && let Some(value) = legacy
    {
        return ScalarObservation::available(value, 0);
    }
    observation
}

fn hydrate_legacy_optional<T>(
    observation: OptionalObservation<T>,
    legacy: Option<T>,
) -> OptionalObservation<T> {
    if matches!(observation.availability(), ScalarAvailability::Unknown)
        && let Some(value) = legacy
    {
        return OptionalObservation::present(value, 0);
    }
    observation
}

fn nonempty(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}
