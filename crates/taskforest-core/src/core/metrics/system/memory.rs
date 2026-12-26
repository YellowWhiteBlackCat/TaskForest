//! Memory domain observation: memory values plus the SysV
//! shared-memory inventory collected alongside them.

use serde::{Deserialize, Serialize};

use super::domain::{SystemDomainValue, SystemObservationState};
use crate::core::metrics::{
    FdPoolReadout, FileLockReadout, MessageQueueInventory, PosixShmSegment, SemaphoreInventory,
    SharedMemoryCrossAudit, SysvShmSegment,
};
use crate::core::{FailureKind, MemoryMetrics, SourceStatus};

/// Memory facts and source truth on the memory sampler's own cadence.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryTelemetryObservation {
    value: SystemDomainValue<MemoryMetrics>,
    /// System V shared-memory inventory collected alongside the
    /// memory values. `#[serde(default)]` keeps older payloads
    /// decoding as an empty (uncollected) inventory.
    #[serde(default)]
    sysv_shm_segments: Vec<SysvShmSegment>,
    /// POSIX shared-memory inventory collected alongside the memory values.
    /// `#[serde(default)]` keeps older payloads decoding as uncollected.
    #[serde(default)]
    posix_shm_segments: Vec<PosixShmSegment>,
    /// System-wide file-descriptor pool occupancy collected
    /// alongside the memory values. `#[serde(default)]` keeps older
    /// payloads decoding as uncollected.
    #[serde(default)]
    fd_pool: Option<FdPoolReadout>,
    /// Message-queue inventory collected alongside the memory
    /// values. `#[serde(default)]` keeps older payloads decoding
    /// as an empty (uncollected) inventory.
    #[serde(default)]
    msg_queues: MessageQueueInventory,
    /// Named-semaphore inventory collected alongside the memory
    /// values. `#[serde(default)]` keeps older payloads decoding
    /// as an empty (uncollected) inventory.
    #[serde(default)]
    semaphores: SemaphoreInventory,
    /// Active kernel file locks collected alongside the memory
    /// values. `#[serde(default)]` keeps older payloads decoding
    /// as an empty (uncollected) inventory.
    #[serde(default)]
    file_locks: Vec<FileLockReadout>,
    /// Shared-memory segment references correlated across observed
    /// process boundaries. `#[serde(default)]` keeps older payloads
    /// decoding as uncollected.
    #[serde(default)]
    shared_memory_cross_audit: SharedMemoryCrossAudit,
}

impl MemoryTelemetryObservation {
    #[must_use]
    pub fn current(value: MemoryMetrics, observed_at_ms: u64, sources: Vec<SourceStatus>) -> Self {
        Self {
            value: SystemDomainValue::current(value, observed_at_ms, sources),
            sysv_shm_segments: Vec::new(),
            posix_shm_segments: Vec::new(),
            fd_pool: None,
            msg_queues: MessageQueueInventory::default(),
            semaphores: SemaphoreInventory::default(),
            file_locks: Vec::new(),
            shared_memory_cross_audit: SharedMemoryCrossAudit::default(),
        }
    }

    #[must_use]
    pub fn partial(
        value: MemoryMetrics,
        observed_at_ms: u64,
        failure: FailureKind,
        sources: Vec<SourceStatus>,
    ) -> Self {
        Self {
            value: SystemDomainValue::partial(value, observed_at_ms, failure, sources),
            sysv_shm_segments: Vec::new(),
            posix_shm_segments: Vec::new(),
            fd_pool: None,
            msg_queues: MessageQueueInventory::default(),
            semaphores: SemaphoreInventory::default(),
            file_locks: Vec::new(),
            shared_memory_cross_audit: SharedMemoryCrossAudit::default(),
        }
    }

    #[must_use]
    pub fn stale(
        last_value: MemoryMetrics,
        last_success_ms: u64,
        failure: FailureKind,
        sources: Vec<SourceStatus>,
    ) -> Self {
        Self {
            value: SystemDomainValue::stale(last_value, last_success_ms, failure, sources),
            sysv_shm_segments: Vec::new(),
            posix_shm_segments: Vec::new(),
            fd_pool: None,
            msg_queues: MessageQueueInventory::default(),
            semaphores: SemaphoreInventory::default(),
            file_locks: Vec::new(),
            shared_memory_cross_audit: SharedMemoryCrossAudit::default(),
        }
    }

    #[must_use]
    pub fn unavailable(failure: FailureKind, sources: Vec<SourceStatus>) -> Self {
        Self {
            value: SystemDomainValue::unavailable(failure, sources),
            sysv_shm_segments: Vec::new(),
            posix_shm_segments: Vec::new(),
            fd_pool: None,
            msg_queues: MessageQueueInventory::default(),
            semaphores: SemaphoreInventory::default(),
            file_locks: Vec::new(),
            shared_memory_cross_audit: SharedMemoryCrossAudit::default(),
        }
    }

    /// Attach the SysV shared-memory inventory collected with this
    /// observation. Providers without an IPC lane keep the empty
    /// default.
    #[must_use]
    pub fn with_sysv_shm_segments(mut self, segments: Vec<SysvShmSegment>) -> Self {
        self.sysv_shm_segments = segments;
        self
    }

    /// The SysV shared-memory inventory carried by this observation
    /// (empty when uncollected).
    #[must_use]
    pub fn sysv_shm_segments(&self) -> &[SysvShmSegment] {
        &self.sysv_shm_segments
    }

    /// Attach the POSIX shared-memory inventory collected with this
    /// observation.
    #[must_use]
    pub fn with_posix_shm_segments(mut self, segments: Vec<PosixShmSegment>) -> Self {
        self.posix_shm_segments = segments;
        self
    }

    /// The POSIX shared-memory inventory carried by this observation
    /// (empty when uncollected).
    #[must_use]
    pub fn posix_shm_segments(&self) -> &[PosixShmSegment] {
        &self.posix_shm_segments
    }

    /// Attach the file-descriptor pool readout collected with this
    /// observation.
    #[must_use]
    pub fn with_fd_pool(mut self, fd_pool: Option<FdPoolReadout>) -> Self {
        self.fd_pool = fd_pool;
        self
    }

    /// The file-descriptor pool readout carried by this observation
    /// (`None` when uncollected).
    #[must_use]
    pub const fn fd_pool(&self) -> Option<FdPoolReadout> {
        self.fd_pool
    }

    /// Attach the message-queue inventory collected with this
    /// observation.
    #[must_use]
    pub fn with_msg_queues(mut self, queues: MessageQueueInventory) -> Self {
        self.msg_queues = queues;
        self
    }

    /// The message-queue inventory carried by this observation
    /// (empty when uncollected).
    #[must_use]
    pub fn msg_queues(&self) -> &MessageQueueInventory {
        &self.msg_queues
    }

    /// Attach the named-semaphore inventory collected with this
    /// observation.
    #[must_use]
    pub fn with_semaphores(mut self, semaphores: SemaphoreInventory) -> Self {
        self.semaphores = semaphores;
        self
    }

    /// The named-semaphore inventory carried by this observation
    /// (empty when uncollected).
    #[must_use]
    pub fn semaphores(&self) -> &SemaphoreInventory {
        &self.semaphores
    }

    /// Attach the active file-lock inventory collected with this
    /// observation.
    #[must_use]
    pub fn with_file_locks(mut self, locks: Vec<FileLockReadout>) -> Self {
        self.file_locks = locks;
        self
    }

    /// The active file locks carried by this observation (empty
    /// when uncollected).
    #[must_use]
    pub fn file_locks(&self) -> &[FileLockReadout] {
        &self.file_locks
    }

    /// Attach the shared-memory cross-process audit collected with
    /// this observation.
    #[must_use]
    pub fn with_shared_memory_cross_audit(mut self, audit: SharedMemoryCrossAudit) -> Self {
        self.shared_memory_cross_audit = audit;
        self
    }

    /// The shared-memory cross-process audit carried by this
    /// observation (empty when uncollected).
    #[must_use]
    pub const fn shared_memory_cross_audit(&self) -> &SharedMemoryCrossAudit {
        &self.shared_memory_cross_audit
    }

    #[must_use]
    pub const fn state(&self) -> SystemObservationState {
        self.value.state()
    }

    #[must_use]
    pub const fn current_value(&self) -> Option<&MemoryMetrics> {
        self.value.current_value()
    }

    #[must_use]
    pub const fn last_known_value(&self) -> Option<&MemoryMetrics> {
        self.value.last_known_value()
    }

    #[must_use]
    pub fn sources(&self) -> &[SourceStatus] {
        self.value.sources()
    }
}
