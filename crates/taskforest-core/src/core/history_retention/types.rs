//! Typed vocabulary for layered history retention and honest compaction (OPS-0904).
//!
//! Retention never invents a measurement: an explicit `None` value is an
//! unavailable observation, and a missing timestamp range is either an
//! ingest-time gap or an isolated corrupt-segment report, never a zero. The
//! configuration model is fully deterministic and serializes with serde so a
//! persisted plan, query, audit record or schedule reloads byte-for-byte.

use serde::{Deserialize, Serialize};

/// Maximum number of tiers the retention model understands: hot, warm, cold.
pub const HISTORY_RETENTION_TIER_COUNT: usize = 3;
/// Encoded-byte envelope cost of one retained sample record. It is a stable
/// budget used for byte caps, so a count/byte limit never depends on an
/// unpredictable on-disk serializer.
pub const RETAINED_SAMPLE_ENCODED_BYTES: u64 = 24;
/// Hard safety ceiling for raw ingestion before an explicit maintenance plan
/// must be applied. Retention policies enforce smaller limits; this ceiling
/// keeps a runaway ingestor bounded without pretending to delete silently.
pub const MAX_RETENTION_BUFFER_SAMPLES: usize = 65_536;
/// Maximum corrupt-segment reports isolated in one series.
pub const MAX_CORRUPT_SEGMENT_REPORTS: usize = 64;
/// Maximum maintenance audit records retained; older records are dropped so
/// the audit trail cannot grow without bound.
pub const MAX_MAINTENANCE_AUDIT_RECORDS: usize = 64;

/// Layered history tier, oldest to newest after validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryTier {
    /// Recent samples kept at the finest sampling interval.
    Hot,
    /// Older samples kept after decimation.
    Warm,
    /// Oldest retained samples kept at the coarsest interval.
    Cold,
}

impl HistoryTier {
    /// Every tier, in age-retention order.
    pub const ALL: [Self; HISTORY_RETENTION_TIER_COUNT] = [Self::Hot, Self::Warm, Self::Cold];

    /// Numeric age rank (`Hot` = 0, `Warm` = 1, `Cold` = 2).
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Hot => 0,
            Self::Warm => 1,
            Self::Cold => 2,
        }
    }

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Hot => "hot",
            Self::Warm => "warm",
            Self::Cold => "cold",
        }
    }
}

/// Which real source sample represents a compacted bucket. Every variant
/// picks an actual observed sample, so a compacted timestamp is never
/// fabricated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryCompactionAggregation {
    Maximum,
    Minimum,
    Latest,
    Earliest,
}

impl HistoryCompactionAggregation {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Maximum => "maximum",
            Self::Minimum => "minimum",
            Self::Latest => "latest",
            Self::Earliest => "earliest",
        }
    }
}

/// One tier policy: age boundary, decimation interval and caps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryTierPolicy {
    pub tier: HistoryTier,
    /// Cumulative age boundary: a sample at or below this age belongs here.
    /// Tier boundaries must be strictly increasing.
    pub max_age_ms: u64,
    /// Target sampling interval for this tier; coarser tiers use a larger
    /// interval and a wider compaction bucket.
    pub sampling_interval_ms: u64,
    /// Maximum sample records retained for this tier; newest wins.
    pub max_samples: usize,
    /// Maximum encoded-byte budget for this tier; newest wins.
    pub max_bytes: u64,
    pub aggregation: HistoryCompactionAggregation,
}

/// Hot/warm/cold retention configuration with deterministic validation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryRetentionConfig {
    pub tiers: Vec<HistoryTierPolicy>,
}

impl HistoryRetentionConfig {
    /// Construct a standard three-tier config in canonical order.
    #[must_use]
    pub fn new(hot: HistoryTierPolicy, warm: HistoryTierPolicy, cold: HistoryTierPolicy) -> Self {
        Self {
            tiers: vec![hot, warm, cold],
        }
    }

    /// Validate tier count, order, overlapping age boundaries, decimation
    /// monotonicity and all bounds.
    pub fn validate(&self) -> Result<(), HistoryRetentionError> {
        if self.tiers.len() != HISTORY_RETENTION_TIER_COUNT {
            return Err(HistoryRetentionError::WrongTierCount {
                expected: HISTORY_RETENTION_TIER_COUNT,
                actual: self.tiers.len(),
            });
        }
        for (index, policy) in self.tiers.iter().enumerate() {
            let expected = HistoryTier::ALL[index];
            if policy.tier != expected {
                return Err(HistoryRetentionError::TierOrderMismatch {
                    expected,
                    actual: policy.tier,
                });
            }
            if policy.max_age_ms == 0 {
                return Err(HistoryRetentionError::ZeroTierAgeLimit(policy.tier));
            }
            if policy.sampling_interval_ms == 0 {
                return Err(HistoryRetentionError::ZeroSamplingInterval(policy.tier));
            }
            if policy.max_samples == 0 {
                return Err(HistoryRetentionError::ZeroTierSampleCap(policy.tier));
            }
            if policy.max_bytes == 0 {
                return Err(HistoryRetentionError::ZeroTierByteCap(policy.tier));
            }
            if let Some(previous) = index
                .checked_sub(1)
                .and_then(|position| self.tiers.get(position))
            {
                if policy.max_age_ms <= previous.max_age_ms {
                    return Err(HistoryRetentionError::OverlappingTierAgeRange {
                        tier: policy.tier,
                        previous_max_age_ms: previous.max_age_ms,
                        max_age_ms: policy.max_age_ms,
                    });
                }
                if policy.sampling_interval_ms < previous.sampling_interval_ms {
                    return Err(HistoryRetentionError::DecreasingSamplingInterval {
                        tier: policy.tier,
                        previous_ms: previous.sampling_interval_ms,
                        current_ms: policy.sampling_interval_ms,
                    });
                }
            }
        }
        Ok(())
    }

    /// The policy owning one tier, or `None` for an unconfigured tier.
    #[must_use]
    pub fn tier_policy(&self, tier: HistoryTier) -> Option<&HistoryTierPolicy> {
        self.tiers.iter().find(|policy| policy.tier == tier)
    }

    /// Assign a timestamp to a tier from `now_ms`. A timestamp older than the
    /// cold age boundary is expired (`None`); a future timestamp is treated
    /// with a saturating zero age and lands in hot.
    #[must_use]
    pub fn tier_for_timestamp(&self, now_ms: u64, timestamp_ms: u64) -> Option<HistoryTier> {
        let age = now_ms.saturating_sub(timestamp_ms);
        self.tiers
            .iter()
            .find(|policy| age <= policy.max_age_ms)
            .map(|policy| policy.tier)
    }
}

/// One retained sample. `value: None` is an explicit gap and is never a zero;
/// `source_count > 1` marks a deterministic compaction result that still carries
/// a real observed timestamp and value.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RetainedSample {
    pub timestamp_ms: u64,
    pub value: Option<f64>,
    /// Number of raw sample records represented by this record (one for an
    /// ingested record or an explicit gap).
    pub source_count: u32,
}

impl RetainedSample {
    /// An observed finite sample. Non-finite values are rejected rather than
    /// collapsed into a gap or zero.
    pub fn observed(timestamp_ms: u64, value: f64) -> Result<Self, HistoryRetentionError> {
        if !value.is_finite() {
            return Err(HistoryRetentionError::InvalidSampleValue { timestamp_ms });
        }
        Ok(Self {
            timestamp_ms,
            value: Some(value),
            source_count: 1,
        })
    }

    /// An explicit gap marker; timestamps are preserved exactly.
    #[must_use]
    pub const fn gap(timestamp_ms: u64) -> Self {
        Self {
            timestamp_ms,
            value: None,
            source_count: 1,
        }
    }

    /// Whether this record is an unavailable observation.
    #[must_use]
    pub const fn is_gap(self) -> bool {
        self.value.is_none()
    }

    /// Whether this record is a compaction output covering more than one raw
    /// record.
    #[must_use]
    pub const fn is_aggregated(self) -> bool {
        self.source_count > 1
    }

    /// Encoded-byte budget for this record.
    #[must_use]
    pub const fn encoded_bytes(self) -> u64 {
        RETAINED_SAMPLE_ENCODED_BYTES
    }
}

/// Why an isolated storage segment could not be read as data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorruptSegmentReason {
    Truncated,
    ChecksumMismatch,
    DecodeError,
    UnknownFormat,
}

impl CorruptSegmentReason {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Truncated => "truncated",
            Self::ChecksumMismatch => "checksum_mismatch",
            Self::DecodeError => "decode_error",
            Self::UnknownFormat => "unknown_format",
        }
    }
}

/// Typed report of an unreadable segment. The report is a marker only; no
/// sample is fabricated for the segment and readable samples around it stay
/// intact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorruptSegmentReport {
    pub segment_id: u64,
    pub start_ms: u64,
    pub end_ms: u64,
    pub reason: CorruptSegmentReason,
    pub unreadable_bytes: Option<u64>,
}

impl CorruptSegmentReport {
    /// Build and validate a report; inverted ranges are rejected.
    pub fn new(
        segment_id: u64,
        start_ms: u64,
        end_ms: u64,
        reason: CorruptSegmentReason,
        unreadable_bytes: Option<u64>,
    ) -> Result<Self, HistoryRetentionError> {
        if end_ms < start_ms {
            return Err(HistoryRetentionError::InvalidTimestampRange { start_ms, end_ms });
        }
        Ok(Self {
            segment_id,
            start_ms,
            end_ms,
            reason,
            unreadable_bytes,
        })
    }

    /// Whether this segment intersects an inclusive range.
    #[must_use]
    pub const fn overlaps(&self, start_ms: u64, end_ms: u64) -> bool {
        self.end_ms >= start_ms && self.start_ms <= end_ms
    }
}

/// Inclusive time range for a query or deletion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryTimeRange {
    pub start_ms: u64,
    pub end_ms: u64,
}

impl HistoryTimeRange {
    /// Build a range; inverted ranges are rejected instead of silently
    /// returning an empty result.
    pub fn new(start_ms: u64, end_ms: u64) -> Result<Self, HistoryRetentionError> {
        if end_ms < start_ms {
            return Err(HistoryRetentionError::InvalidTimestampRange { start_ms, end_ms });
        }
        Ok(Self { start_ms, end_ms })
    }
}

/// Deterministic query ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryOrdering {
    Ascending,
    Descending,
}

impl HistoryOrdering {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Ascending => "ascending",
            Self::Descending => "descending",
        }
    }
}

/// Read model over a range. Gaps remain explicit samples and corrupt
/// coverage remains an isolated typed marker; neither is rewritten into data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryRangeQuery {
    pub range: HistoryTimeRange,
    pub ordering: HistoryOrdering,
    pub samples: Vec<RetainedSample>,
    pub corrupt_segments: Vec<CorruptSegmentReport>,
    pub gap_samples: usize,
    pub observed_samples: usize,
}

impl HistoryRangeQuery {
    /// Whether any overlapping segment is typed as unreadable.
    #[must_use]
    pub const fn has_unreadable_segments(&self) -> bool {
        !self.corrupt_segments.is_empty()
    }
}

/// Maintenance action type in the bounded audit trail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryMaintenanceAction {
    Compaction,
    Deletion,
}

/// Why an audit record was created.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryMaintenanceReason {
    Downsampling,
    AgeExpired,
    TierSampleCap,
    TierByteCap,
}

/// One bounded maintenance audit record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryMaintenanceAudit {
    pub at_ms: u64,
    pub action: HistoryMaintenanceAction,
    pub tier: HistoryTier,
    pub reason: HistoryMaintenanceReason,
    /// Input records processed by the action.
    pub input_samples: u32,
    /// Records remaining after the action (`0` for deletions).
    pub output_samples: u32,
    pub freed_bytes: u64,
    pub first_timestamp_ms: Option<u64>,
    pub last_timestamp_ms: Option<u64>,
}

/// Every structured failure raised by retention ingest, validation, query,
/// compaction and maintenance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryRetentionError {
    InvalidSeriesKey,
    WrongTierCount {
        expected: usize,
        actual: usize,
    },
    TierOrderMismatch {
        expected: HistoryTier,
        actual: HistoryTier,
    },
    ZeroTierAgeLimit(HistoryTier),
    OverlappingTierAgeRange {
        tier: HistoryTier,
        previous_max_age_ms: u64,
        max_age_ms: u64,
    },
    ZeroSamplingInterval(HistoryTier),
    DecreasingSamplingInterval {
        tier: HistoryTier,
        previous_ms: u64,
        current_ms: u64,
    },
    ZeroTierSampleCap(HistoryTier),
    ZeroTierByteCap(HistoryTier),
    ZeroCompactionInterval,
    InvalidSampleValue {
        timestamp_ms: u64,
    },
    InvalidSourceCount {
        timestamp_ms: u64,
    },
    BufferFull {
        max_samples: usize,
    },
    TooManyCorruptSegments {
        max_segments: usize,
    },
    DuplicateCorruptSegment {
        segment_id: u64,
    },
    InvalidTimestampRange {
        start_ms: u64,
        end_ms: u64,
    },
}
