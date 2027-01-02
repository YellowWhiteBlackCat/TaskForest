//! Layered history retention, deterministic compaction and corrupt-segment
//! isolation (OPS-0904).
//!
//! The model is a bounded per-series planner over three age tiers (hot, warm,
//! cold). Each tier owns a cumulative age boundary, a decimation interval and
//! explicit sample/byte caps. Missing observations are typed gaps (never zero)
//! that compaction preserves with their timestamps; unreadable segments become
//! isolated [`CorruptSegmentReport`] markers while readable samples survive.
//! Compaction and deletion happen only through an explicit maintenance call
//! over a supplied `now_ms`, and every action yields bounded typed audit
//! records. No clock, OS or filesystem access is performed here.

mod store;
mod types;

pub use store::{
    HistoryMaintenanceOutcome, HistoryMaintenancePlan, HistoryRetentionStore,
    compact_history_samples,
};
pub use types::{
    CorruptSegmentReason, CorruptSegmentReport, HISTORY_RETENTION_TIER_COUNT,
    HistoryCompactionAggregation, HistoryMaintenanceAction, HistoryMaintenanceAudit,
    HistoryMaintenanceReason, HistoryOrdering, HistoryRangeQuery, HistoryRetentionConfig,
    HistoryRetentionError, HistoryTier, HistoryTierPolicy, HistoryTimeRange,
    MAX_CORRUPT_SEGMENT_REPORTS, MAX_MAINTENANCE_AUDIT_RECORDS, MAX_RETENTION_BUFFER_SAMPLES,
    RETAINED_SAMPLE_ENCODED_BYTES, RetainedSample,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_history_retention_tests.rs"]
mod tests;
