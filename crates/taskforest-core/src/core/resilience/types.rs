//! Typed vocabulary shared by the resilience state machines (OPS-0905).
//!
//! Identifiers are validated on construction so a malformed id cannot enter any
//! state machine. A lock generation is a monotonically increasing counter that
//! distinguishes successive ownership epochs. Recovery outcomes classify a
//! prior run without guessing; gaps and stale markers are typed and always
//! carry the reason that produced them, never a silent default. The bounded
//! audit log evicts the oldest entries beyond a fixed capacity, keeps entries in
//! a deterministic sequence order and round-trips through serde.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Maximum accepted length (in characters) of an instance identifier.
pub const MAX_INSTANCE_ID_CHARS: usize = 128;
/// Maximum accepted length (in characters) of a snapshot identifier.
pub const MAX_SNAPSHOT_ID_CHARS: usize = 128;
/// Maximum audit entries retained by [`RecoveryAuditLog`]; older entries are
/// evicted deterministically once the capacity is exceeded.
pub const MAX_RECOVERY_AUDIT_ENTRIES: usize = 64;

/// Validated identifier of one running application instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct InstanceId(String);

impl InstanceId {
    /// Construct a validated instance identifier. The text must be non-empty,
    /// already trimmed and within the shared length ceiling.
    pub fn new(text: impl Into<String>) -> Result<Self, ResilienceError> {
        let text = text.into();
        validate_identifier(
            &text,
            MAX_INSTANCE_ID_CHARS,
            ResilienceError::InstanceIdTooLong {
                max_chars: MAX_INSTANCE_ID_CHARS,
            },
        )?;
        Ok(Self(text))
    }

    /// Borrow the underlying identifier text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for InstanceId {
    type Error = ResilienceError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

/// Validated identifier of one recovery or rollback snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct SnapshotId(String);

impl SnapshotId {
    /// Construct a validated snapshot identifier.
    pub fn new(text: impl Into<String>) -> Result<Self, ResilienceError> {
        let text = text.into();
        validate_identifier(
            &text,
            MAX_SNAPSHOT_ID_CHARS,
            ResilienceError::SnapshotIdTooLong {
                max_chars: MAX_SNAPSHOT_ID_CHARS,
            },
        )?;
        Ok(Self(text))
    }

    /// Borrow the underlying snapshot identifier text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SnapshotId {
    type Error = ResilienceError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

fn validate_identifier(
    text: &str,
    max_chars: usize,
    too_long: ResilienceError,
) -> Result<(), ResilienceError> {
    if text.is_empty() {
        return Err(ResilienceError::EmptyIdentifier);
    }
    if text != text.trim() {
        return Err(ResilienceError::IdentifierNotTrimmed);
    }
    if text.chars().count() > max_chars {
        return Err(too_long);
    }
    Ok(())
}

/// Monotonically increasing ownership epoch counter. A generation of zero is
/// never a valid epoch, so a fresh generation always starts above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u64")]
pub struct LockGeneration(u64);

impl LockGeneration {
    /// Construct a lock generation. Zero is rejected because it cannot
    /// distinguish a real epoch from an unset value.
    pub fn new(value: u64) -> Result<Self, ResilienceError> {
        if value == 0 {
            return Err(ResilienceError::LockGenerationZero);
        }
        Ok(Self(value))
    }

    /// Borrow the raw epoch value.
    #[must_use]
    pub const fn value(&self) -> u64 {
        self.0
    }
}

impl TryFrom<u64> for LockGeneration {
    type Error = ResilienceError;

    fn try_from(value: u64) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

/// Validation error raised when resilience input is malformed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResilienceError {
    /// An identifier was supplied empty.
    EmptyIdentifier,
    /// An identifier carried surrounding whitespace.
    IdentifierNotTrimmed,
    /// An instance identifier exceeded the length ceiling.
    InstanceIdTooLong { max_chars: usize },
    /// A snapshot identifier exceeded the length ceiling.
    SnapshotIdTooLong { max_chars: usize },
    /// A lock generation was constructed as zero.
    LockGenerationZero,
    /// The lock generation counter would overflow on the next epoch.
    LockGenerationExhausted,
    /// A schema version was constructed as zero.
    InvalidSchemaVersion { version: u32 },
    /// A migration step did not advance exactly one version.
    NonSequentialMigrationStep { from_version: u32, to_version: u32 },
    /// Audit capacity was requested as zero.
    AuditCapacityZero,
    /// A decoded audit log retained more entries than its capacity.
    AuditCapacityExceeded { capacity: usize, entries: usize },
    /// An audit sequence number was not strictly increasing.
    AuditSequenceNotIncreasing { previous: u64, attempted: u64 },
}

impl std::fmt::Display for ResilienceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyIdentifier => formatter.write_str("identifier must not be empty"),
            Self::IdentifierNotTrimmed => formatter.write_str("identifier must be trimmed"),
            Self::InstanceIdTooLong { max_chars } => {
                write!(
                    formatter,
                    "instance identifier exceeds {max_chars} characters"
                )
            }
            Self::SnapshotIdTooLong { max_chars } => {
                write!(
                    formatter,
                    "snapshot identifier exceeds {max_chars} characters"
                )
            }
            Self::LockGenerationZero => formatter.write_str("lock generation must be non-zero"),
            Self::LockGenerationExhausted => formatter.write_str("lock generation exhausted"),
            Self::InvalidSchemaVersion { version } => {
                write!(formatter, "invalid schema version {version}")
            }
            Self::NonSequentialMigrationStep {
                from_version,
                to_version,
            } => write!(
                formatter,
                "migration step {from_version} -> {to_version} is not sequential"
            ),
            Self::AuditCapacityZero => formatter.write_str("audit capacity must be positive"),
            Self::AuditCapacityExceeded { capacity, entries } => write!(
                formatter,
                "audit log holds {entries} entries but capacity is {capacity}"
            ),
            Self::AuditSequenceNotIncreasing {
                previous,
                attempted,
            } => write!(
                formatter,
                "audit sequence {attempted} is not after {previous}"
            ),
        }
    }
}

impl std::error::Error for ResilienceError {}

/// Classification of how a prior run ended, derived from explicit evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoveryOutcome {
    /// The prior run recorded a clean shutdown receipt.
    CleanExit,
    /// The prior run left no clean receipt (a crash is inferred from evidence).
    Crashed,
    /// The evidence does not determine how the prior run ended.
    Unknown,
    /// The persisted state failed its integrity marker.
    Corrupt,
}

/// A recoverable section of persisted state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoverySection {
    /// Historical samples and retention state.
    History,
    /// Active alert state and acknowledgements.
    Alerts,
    /// Persisted configuration and its schema version.
    Config,
}

/// Typed reason an observation is incomplete during recovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoveryGapReason {
    /// The section was never persisted.
    Missing,
    /// The section bytes could not be decoded.
    Unreadable,
    /// The section was partially written.
    Truncated,
    /// The section failed its integrity marker.
    IntegrityMismatch,
}

/// A typed gap in recovered state. It is never resolved into a default value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryGap {
    pub section: RecoverySection,
    pub reason: RecoveryGapReason,
    pub detail: String,
}

/// Typed reason a previously observed value must not be treated as fresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StaleReason {
    /// The owning process was observed as no longer live.
    OwnerStale,
    /// A connection to an upstream source was lost.
    ConnectionLost,
    /// The observed revision was superseded by a newer one.
    RevisionAdvanced,
    /// The observed revision could not be obtained.
    RevisionUnavailable,
    /// The observed revision regressed behind the last known revision.
    RevisionRegressed,
    /// The same revision was re-observed after a stale period; that does not
    /// prove the projection is fresh again.
    RevisionNotAdvanced,
    /// The integrity marker failed and the value must be re-read.
    IntegrityRetry,
}

/// A typed stale marker. It preserves the last known revision and never
/// downgrades a stale value into a fresh one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaleMarker {
    pub reason: StaleReason,
    pub last_known_revision: u64,
    pub detail: String,
}

/// Bounded summary of one recovery pass. It is deliberately small and never
/// embeds the full recovered state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryReceipt {
    pub instance_id: InstanceId,
    pub outcome: RecoveryOutcome,
    pub recovered_sections: usize,
    pub gap_count: usize,
    pub stale_marker_count: usize,
    pub audit_snapshot_id: SnapshotId,
    pub at_ms: u64,
}

/// Category of one recovery audit entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoveryAuditKind {
    /// A recovery pass began.
    RecoveryStarted,
    /// A section was recovered into the current state.
    SectionRecovered,
    /// A typed gap was recorded.
    GapRecorded,
    /// A typed stale marker was recorded.
    StaleRecorded,
    /// The recovery pass completed.
    RecoveryCompleted,
    /// An integrity marker failed.
    IntegrityCheckFailed,
}

/// One ordered audit entry. `sequence` is assigned deterministically so the
/// log is reproducible across runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryAuditEntry {
    pub sequence: u64,
    pub at_ms: u64,
    pub kind: RecoveryAuditKind,
    pub detail: String,
}

/// Bounded, deterministic recovery audit log. Entries are kept in insertion
/// order with strictly increasing sequence numbers; once the capacity is
/// exceeded the oldest entry is evicted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryAuditLog {
    capacity: usize,
    next_sequence: u64,
    entries: Vec<RecoveryAuditEntry>,
}

impl RecoveryAuditLog {
    /// Construct an empty audit log with the given capacity.
    pub fn new(capacity: usize) -> Result<Self, ResilienceError> {
        if capacity == 0 {
            return Err(ResilienceError::AuditCapacityZero);
        }
        Ok(Self::fixed(capacity))
    }

    /// Construct an empty audit log for a capacity that is already known to be
    /// positive. A zero capacity is clamped to one so the log stays bounded and
    /// usable without a panic path.
    #[must_use]
    pub(crate) const fn fixed(capacity: usize) -> Self {
        Self {
            capacity: if capacity == 0 { 1 } else { capacity },
            next_sequence: 1,
            entries: Vec::new(),
        }
    }

    /// Record one entry at the supplied timestamp, evicting the oldest entry
    /// when the capacity is exceeded.
    pub fn record(
        &mut self,
        at_ms: u64,
        kind: RecoveryAuditKind,
        detail: impl Into<String>,
    ) -> Result<(), ResilienceError> {
        let Some(next_sequence) = self.next_sequence.checked_add(1) else {
            return Err(ResilienceError::AuditSequenceNotIncreasing {
                previous: self.next_sequence,
                attempted: self.next_sequence,
            });
        };
        let capacity = self.capacity.max(1);
        while self.entries.len() >= capacity && !self.entries.is_empty() {
            self.entries.remove(0);
        }
        let entry = RecoveryAuditEntry {
            sequence: self.next_sequence,
            at_ms,
            kind,
            detail: detail.into(),
        };
        self.entries.push(entry);
        self.next_sequence = next_sequence;
        Ok(())
    }

    /// Validate a log decoded from an external payload: the capacity must be
    /// positive and retained entries must be in strictly increasing sequence
    /// order within the capacity bound.
    pub fn validate(&self) -> Result<(), ResilienceError> {
        if self.capacity == 0 {
            return Err(ResilienceError::AuditCapacityZero);
        }
        if self.entries.len() > self.capacity {
            return Err(ResilienceError::AuditCapacityExceeded {
                capacity: self.capacity,
                entries: self.entries.len(),
            });
        }
        let mut previous = 0;
        for entry in &self.entries {
            if entry.sequence <= previous {
                return Err(ResilienceError::AuditSequenceNotIncreasing {
                    previous,
                    attempted: entry.sequence,
                });
            }
            previous = entry.sequence;
        }
        Ok(())
    }

    /// Borrow the retained entries in deterministic sequence order.
    #[must_use]
    pub fn entries(&self) -> &[RecoveryAuditEntry] {
        &self.entries
    }

    /// Number of retained entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no entries have been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Deterministic SHA-256 hex digest over the canonical JSON serialization of a
/// value. `BTreeMap`-backed documents and fixed-field structs serialize in a
/// stable order, so equal values always produce equal digests.
pub(crate) fn serialize_digest_hex<T: Serialize>(value: &T) -> String {
    let Ok(bytes) = serde_json::to_vec(value) else {
        return String::new();
    };
    let digest = Sha256::digest(&bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}
