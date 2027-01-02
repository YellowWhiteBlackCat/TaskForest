//! Bounded planner and deterministic maintenance for layered history retention.
//!
//! Ingestion is explicit and never deletes or compacts behind the caller's
//! back. [`HistoryRetentionStore::plan_maintenance`] computes a deterministic
//! plan from a supplied `now_ms`; [`HistoryRetentionStore::maintain`] applies
//! it and records bounded typed audit entries for every compaction and
//! deletion. Gaps are carried through compaction untouched, and corrupt
//! segments stay isolated typed markers while readable samples survive.

use serde::{Deserialize, Serialize};

use crate::core::history::HistorySeriesKey;

use super::types::{
    CorruptSegmentReport, HistoryCompactionAggregation, HistoryMaintenanceAction,
    HistoryMaintenanceAudit, HistoryMaintenanceReason, HistoryOrdering, HistoryRangeQuery,
    HistoryRetentionConfig, HistoryRetentionError, HistoryTier, HistoryTierPolicy,
    HistoryTimeRange, MAX_CORRUPT_SEGMENT_REPORTS, MAX_MAINTENANCE_AUDIT_RECORDS,
    MAX_RETENTION_BUFFER_SAMPLES, RETAINED_SAMPLE_ENCODED_BYTES, RetainedSample,
};

/// Compact a possibly gapped sample slice for one tier interval.
///
/// Gaps are never aggregated and never filled with zero; every gap keeps its
/// own timestamp. Finite samples are grouped only inside contiguous finite
/// runs and only when they fall in the same `timestamp / interval` bucket.
/// The selected representative is always an actual observed sample, and
/// `source_count` records how many raw records it represents.
pub fn compact_history_samples(
    samples: &[RetainedSample],
    interval_ms: u64,
    aggregation: HistoryCompactionAggregation,
) -> Result<Vec<RetainedSample>, HistoryRetentionError> {
    if interval_ms == 0 {
        return Err(HistoryRetentionError::ZeroCompactionInterval);
    }
    for sample in samples {
        validate_sample(sample)?;
    }
    let mut ordered = samples.to_vec();
    ordered.sort_by_key(|sample| sample.timestamp_ms);
    let mut output = Vec::with_capacity(ordered.len());
    let mut run = Vec::new();
    for sample in ordered {
        if sample.is_gap() {
            flush_finite_run(&mut run, interval_ms, aggregation, &mut output);
            output.push(sample);
        } else {
            run.push(sample);
        }
    }
    flush_finite_run(&mut run, interval_ms, aggregation, &mut output);
    Ok(output)
}

fn flush_finite_run(
    run: &mut Vec<RetainedSample>,
    interval_ms: u64,
    aggregation: HistoryCompactionAggregation,
    output: &mut Vec<RetainedSample>,
) {
    if run.is_empty() {
        return;
    }
    let mut start = 0usize;
    while start < run.len() {
        let bucket = run
            .get(start)
            .map(|sample| sample.timestamp_ms / interval_ms)
            .unwrap_or(0);
        let mut end = start.saturating_add(1);
        while end < run.len()
            && run
                .get(end)
                .is_some_and(|sample| sample.timestamp_ms / interval_ms == bucket)
        {
            end = end.saturating_add(1);
        }
        if let Some(group) = run.get(start..end).and_then(|group| group.split_first()) {
            if group.1.is_empty() {
                output.push(*group.0);
            } else {
                output.push(aggregate_group(*group.0, group.1, aggregation));
            }
        }
        start = end;
    }
    run.clear();
}

fn aggregate_group(
    first: RetainedSample,
    rest: &[RetainedSample],
    aggregation: HistoryCompactionAggregation,
) -> RetainedSample {
    let chosen = match aggregation {
        HistoryCompactionAggregation::Earliest => first,
        HistoryCompactionAggregation::Latest => rest.last().copied().unwrap_or(first),
        HistoryCompactionAggregation::Maximum => {
            rest.iter().copied().fold(first, |best, candidate| {
                match (candidate.value, best.value) {
                    (Some(candidate_value), Some(best_value))
                        if candidate_value.total_cmp(&best_value).is_gt() =>
                    {
                        candidate
                    }
                    _ => best,
                }
            })
        }
        HistoryCompactionAggregation::Minimum => {
            rest.iter().copied().fold(first, |best, candidate| {
                match (candidate.value, best.value) {
                    (Some(candidate_value), Some(best_value))
                        if candidate_value.total_cmp(&best_value).is_lt() =>
                    {
                        candidate
                    }
                    _ => best,
                }
            })
        }
    };
    let source_count = rest.iter().fold(first.source_count, |total, sample| {
        total.saturating_add(sample.source_count)
    });
    RetainedSample {
        timestamp_ms: chosen.timestamp_ms,
        value: chosen.value,
        source_count,
    }
}

fn validate_sample(sample: &RetainedSample) -> Result<(), HistoryRetentionError> {
    if sample.value.is_some_and(|value| !value.is_finite()) {
        return Err(HistoryRetentionError::InvalidSampleValue {
            timestamp_ms: sample.timestamp_ms,
        });
    }
    if sample.source_count == 0 {
        return Err(HistoryRetentionError::InvalidSourceCount {
            timestamp_ms: sample.timestamp_ms,
        });
    }
    Ok(())
}

/// Pure maintenance plan for one evaluation instant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryMaintenancePlan {
    pub at_ms: u64,
    pub retained_samples: Vec<RetainedSample>,
    pub audit: Vec<HistoryMaintenanceAudit>,
}

/// Summary of applied maintenance; the full action list is also returned in
/// `audit` and retained in the store's bounded audit ring.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryMaintenanceOutcome {
    pub at_ms: u64,
    pub retained_samples: usize,
    pub compacted_records: u32,
    pub deleted_records: u32,
    pub audit: Vec<HistoryMaintenanceAudit>,
}

/// Bounded per-series retention store and explicit maintenance planner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryRetentionStore {
    key: HistorySeriesKey,
    config: HistoryRetentionConfig,
    samples: Vec<RetainedSample>,
    corrupt_segments: Vec<CorruptSegmentReport>,
    audit: Vec<HistoryMaintenanceAudit>,
}

impl HistoryRetentionStore {
    /// Create an empty store after validating the series key and config.
    pub fn new(
        key: HistorySeriesKey,
        config: HistoryRetentionConfig,
    ) -> Result<Self, HistoryRetentionError> {
        if !key.is_valid() {
            return Err(HistoryRetentionError::InvalidSeriesKey);
        }
        config.validate()?;
        Ok(Self {
            key,
            config,
            samples: Vec::new(),
            corrupt_segments: Vec::new(),
            audit: Vec::new(),
        })
    }

    #[must_use]
    pub const fn key(&self) -> &HistorySeriesKey {
        &self.key
    }

    #[must_use]
    pub const fn config(&self) -> &HistoryRetentionConfig {
        &self.config
    }

    #[must_use]
    pub fn samples(&self) -> &[RetainedSample] {
        &self.samples
    }

    #[must_use]
    pub fn corrupt_segments(&self) -> &[CorruptSegmentReport] {
        &self.corrupt_segments
    }

    #[must_use]
    pub fn audit(&self) -> &[HistoryMaintenanceAudit] {
        &self.audit
    }

    /// Ingest one sample or explicit gap in timestamp order. Ingestion never
    /// deletes older data; when the hard buffer ceiling is reached it returns
    /// a typed error and asks the caller to run explicit maintenance.
    pub fn ingest(&mut self, sample: RetainedSample) -> Result<(), HistoryRetentionError> {
        validate_sample(&sample)?;
        if self.samples.len() >= MAX_RETENTION_BUFFER_SAMPLES {
            return Err(HistoryRetentionError::BufferFull {
                max_samples: MAX_RETENTION_BUFFER_SAMPLES,
            });
        }
        let index = self
            .samples
            .partition_point(|existing| existing.timestamp_ms <= sample.timestamp_ms);
        self.samples.insert(index, sample);
        Ok(())
    }

    /// Convenience wrapper for an observed finite sample.
    pub fn ingest_observed(
        &mut self,
        timestamp_ms: u64,
        value: f64,
    ) -> Result<(), HistoryRetentionError> {
        self.ingest(RetainedSample::observed(timestamp_ms, value)?)
    }

    /// Convenience wrapper for an explicit gap marker.
    pub fn ingest_gap(&mut self, timestamp_ms: u64) -> Result<(), HistoryRetentionError> {
        self.ingest(RetainedSample::gap(timestamp_ms))
    }

    /// Isolate one unreadable segment as a typed marker. No sample is
    /// synthesized for it and duplicate segment identities are rejected.
    pub fn isolate_corrupt_segment(
        &mut self,
        report: CorruptSegmentReport,
    ) -> Result<(), HistoryRetentionError> {
        if report.end_ms < report.start_ms {
            return Err(HistoryRetentionError::InvalidTimestampRange {
                start_ms: report.start_ms,
                end_ms: report.end_ms,
            });
        }
        if self
            .corrupt_segments
            .iter()
            .any(|existing| existing.segment_id == report.segment_id)
        {
            return Err(HistoryRetentionError::DuplicateCorruptSegment {
                segment_id: report.segment_id,
            });
        }
        if self.corrupt_segments.len() >= MAX_CORRUPT_SEGMENT_REPORTS {
            return Err(HistoryRetentionError::TooManyCorruptSegments {
                max_segments: MAX_CORRUPT_SEGMENT_REPORTS,
            });
        }
        self.corrupt_segments.push(report);
        self.corrupt_segments
            .sort_by_key(|segment| (segment.start_ms, segment.end_ms, segment.segment_id));
        Ok(())
    }

    /// Query an inclusive range with explicit gaps, deterministic ordering and
    /// isolated corrupt-segment markers.
    pub fn query(
        &self,
        range: HistoryTimeRange,
        ordering: HistoryOrdering,
    ) -> Result<HistoryRangeQuery, HistoryRetentionError> {
        if range.end_ms < range.start_ms {
            return Err(HistoryRetentionError::InvalidTimestampRange {
                start_ms: range.start_ms,
                end_ms: range.end_ms,
            });
        }
        let mut samples: Vec<RetainedSample> = self
            .samples
            .iter()
            .copied()
            .filter(|sample| {
                sample.timestamp_ms >= range.start_ms && sample.timestamp_ms <= range.end_ms
            })
            .collect();
        samples.sort_by_key(|sample| sample.timestamp_ms);
        if ordering == HistoryOrdering::Descending {
            samples.reverse();
        }
        let mut corrupt_segments: Vec<CorruptSegmentReport> = self
            .corrupt_segments
            .iter()
            .filter(|segment| segment.overlaps(range.start_ms, range.end_ms))
            .cloned()
            .collect();
        corrupt_segments
            .sort_by_key(|segment| (segment.start_ms, segment.end_ms, segment.segment_id));
        let gap_samples = samples.iter().filter(|sample| sample.is_gap()).count();
        let observed_samples = samples.len().saturating_sub(gap_samples);
        Ok(HistoryRangeQuery {
            range,
            ordering,
            samples,
            corrupt_segments,
            gap_samples,
            observed_samples,
        })
    }

    /// Compute the maintenance plan for a supplied `now_ms` without mutating
    /// the store. The plan applies age expiry, per-tier compaction, count caps
    /// and byte caps in that deterministic order.
    pub fn plan_maintenance(
        &self,
        now_ms: u64,
    ) -> Result<HistoryMaintenancePlan, HistoryRetentionError> {
        self.config.validate()?;
        for sample in &self.samples {
            validate_sample(sample)?;
        }
        let mut hot = Vec::new();
        let mut warm = Vec::new();
        let mut cold = Vec::new();
        let mut expired = Vec::new();
        for sample in &self.samples {
            match self.config.tier_for_timestamp(now_ms, sample.timestamp_ms) {
                Some(HistoryTier::Hot) => hot.push(*sample),
                Some(HistoryTier::Warm) => warm.push(*sample),
                Some(HistoryTier::Cold) => cold.push(*sample),
                None => expired.push(*sample),
            }
        }
        let mut audit = Vec::new();
        record_expired(&expired, now_ms, HistoryTier::Cold, &mut audit);
        let mut retained = Vec::new();
        let mut process = |tier: HistoryTier,
                           input: Vec<RetainedSample>|
         -> Result<Vec<RetainedSample>, HistoryRetentionError> {
            let Some(policy) = self.config.tier_policy(tier) else {
                return Ok(input);
            };
            process_tier(now_ms, policy, input, &mut audit)
        };
        let retained_cold = process(HistoryTier::Cold, cold)?;
        let retained_warm = process(HistoryTier::Warm, warm)?;
        let retained_hot = process(HistoryTier::Hot, hot)?;
        retained.extend(retained_cold);
        retained.extend(retained_warm);
        retained.extend(retained_hot);
        retained.sort_by_key(|sample| sample.timestamp_ms);
        Ok(HistoryMaintenancePlan {
            at_ms: now_ms,
            retained_samples: retained,
            audit,
        })
    }

    /// Apply the explicit maintenance plan and append bounded audit records.
    pub fn maintain(
        &mut self,
        now_ms: u64,
    ) -> Result<HistoryMaintenanceOutcome, HistoryRetentionError> {
        let plan = self.plan_maintenance(now_ms)?;
        let mut compacted_records = 0u32;
        let mut deleted_records = 0u32;
        for record in &plan.audit {
            match record.action {
                HistoryMaintenanceAction::Compaction => {
                    compacted_records = compacted_records
                        .saturating_add(record.input_samples.saturating_sub(record.output_samples));
                }
                HistoryMaintenanceAction::Deletion => {
                    deleted_records = deleted_records.saturating_add(record.input_samples);
                }
            }
        }
        self.samples = plan.retained_samples;
        self.audit.extend(plan.audit.iter().copied());
        let excess = self
            .audit
            .len()
            .saturating_sub(MAX_MAINTENANCE_AUDIT_RECORDS);
        if excess > 0 {
            self.audit.drain(0..excess);
        }
        Ok(HistoryMaintenanceOutcome {
            at_ms: now_ms,
            retained_samples: self.samples.len(),
            compacted_records,
            deleted_records,
            audit: plan.audit,
        })
    }
}

fn record_expired(
    expired: &[RetainedSample],
    now_ms: u64,
    tier: HistoryTier,
    audit: &mut Vec<HistoryMaintenanceAudit>,
) {
    if expired.is_empty() {
        return;
    }
    let (first_timestamp_ms, last_timestamp_ms) = timestamp_bounds(expired);
    audit.push(HistoryMaintenanceAudit {
        at_ms: now_ms,
        action: HistoryMaintenanceAction::Deletion,
        tier,
        reason: HistoryMaintenanceReason::AgeExpired,
        input_samples: u32::try_from(expired.len()).unwrap_or(u32::MAX),
        output_samples: 0,
        freed_bytes: encoded_bytes_for_count(expired.len()),
        first_timestamp_ms,
        last_timestamp_ms,
    });
}

fn process_tier(
    now_ms: u64,
    policy: &HistoryTierPolicy,
    input: Vec<RetainedSample>,
    audit: &mut Vec<HistoryMaintenanceAudit>,
) -> Result<Vec<RetainedSample>, HistoryRetentionError> {
    if input.is_empty() {
        return Ok(input);
    }
    let before_compaction = input.len();
    let (first_before, last_before) = timestamp_bounds(&input);
    let mut retained =
        compact_history_samples(&input, policy.sampling_interval_ms, policy.aggregation)?;
    if retained.len() < before_compaction {
        audit.push(HistoryMaintenanceAudit {
            at_ms: now_ms,
            action: HistoryMaintenanceAction::Compaction,
            tier: policy.tier,
            reason: HistoryMaintenanceReason::Downsampling,
            input_samples: u32::try_from(before_compaction).unwrap_or(u32::MAX),
            output_samples: u32::try_from(retained.len()).unwrap_or(u32::MAX),
            freed_bytes: encoded_bytes_for_count(before_compaction - retained.len()),
            first_timestamp_ms: first_before,
            last_timestamp_ms: last_before,
        });
    }
    if retained.len() > policy.max_samples {
        let excess = retained.len().saturating_sub(policy.max_samples);
        let removed: Vec<RetainedSample> = retained.drain(0..excess).collect();
        let (first, last) = timestamp_bounds(&removed);
        audit.push(HistoryMaintenanceAudit {
            at_ms: now_ms,
            action: HistoryMaintenanceAction::Deletion,
            tier: policy.tier,
            reason: HistoryMaintenanceReason::TierSampleCap,
            input_samples: u32::try_from(removed.len()).unwrap_or(u32::MAX),
            output_samples: 0,
            freed_bytes: encoded_bytes_for_count(removed.len()),
            first_timestamp_ms: first,
            last_timestamp_ms: last,
        });
    }
    let bytes_per_sample = RETAINED_SAMPLE_ENCODED_BYTES.max(1);
    let max_by_bytes = usize::try_from(policy.max_bytes / bytes_per_sample).unwrap_or(usize::MAX);
    if retained.len() > max_by_bytes {
        let excess = retained.len().saturating_sub(max_by_bytes);
        let removed: Vec<RetainedSample> = retained.drain(0..excess).collect();
        let (first, last) = timestamp_bounds(&removed);
        audit.push(HistoryMaintenanceAudit {
            at_ms: now_ms,
            action: HistoryMaintenanceAction::Deletion,
            tier: policy.tier,
            reason: HistoryMaintenanceReason::TierByteCap,
            input_samples: u32::try_from(removed.len()).unwrap_or(u32::MAX),
            output_samples: 0,
            freed_bytes: encoded_bytes_for_count(removed.len()),
            first_timestamp_ms: first,
            last_timestamp_ms: last,
        });
    }
    Ok(retained)
}

fn timestamp_bounds(samples: &[RetainedSample]) -> (Option<u64>, Option<u64>) {
    let mut first = None;
    let mut last = None;
    for sample in samples {
        first = Some(first.map_or(sample.timestamp_ms, |value: u64| {
            value.min(sample.timestamp_ms)
        }));
        last = Some(last.map_or(sample.timestamp_ms, |value: u64| {
            value.max(sample.timestamp_ms)
        }));
    }
    (first, last)
}

fn encoded_bytes_for_count(count: usize) -> u64 {
    u64::try_from(count)
        .unwrap_or(u64::MAX)
        .saturating_mul(RETAINED_SAMPLE_ENCODED_BYTES)
}
