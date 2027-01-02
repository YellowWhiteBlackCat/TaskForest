//! Query requests, result read models and projection helpers for long-range
//! history (OPS-0909).

use std::cmp::Ordering;

use taskforest_core::core::history::HistoricalSample;

use super::model::*;

/// Read-only long-range history query surface shared by UI, CLI and MCP.
pub trait LongRangeHistoryIndex {
    fn at_instant(
        &self,
        query: &AtInstantQuery,
        now_ms: u64,
    ) -> Result<QueryResult<AtInstantData>, QueryError>;
    fn range(&self, query: &RangeQuery, now_ms: u64) -> Result<QueryResult<RangeData>, QueryError>;
    fn aggregate(
        &self,
        query: &AggregateQuery,
        now_ms: u64,
    ) -> Result<QueryResult<AggregateData>, QueryError>;
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BucketAccumulator {
    pub(super) min: f64,
    pub(super) max: f64,
    pub(super) sum: f64,
    pub(super) observed_samples: usize,
    pub(super) gap_samples: usize,
}

impl BucketAccumulator {
    pub(super) fn observe(&mut self, value: f64) {
        if self.observed_samples == 0 {
            self.min = value;
            self.max = value;
        } else {
            self.min = self.min.min(value);
            self.max = self.max.max(value);
        }
        self.sum += value;
        self.observed_samples = self.observed_samples.saturating_add(1);
    }

    pub(super) fn aggregate(&self) -> Option<IntervalAggregate> {
        if self.observed_samples == 0 {
            None
        } else {
            Some(IntervalAggregate {
                min: self.min,
                max: self.max,
                mean: self.sum / self.observed_samples as f64,
                count: self.observed_samples,
            })
        }
    }
}

pub(super) fn sample_for(stored: &StoredObservation, metric: LongRangeMetric) -> HistoricalSample {
    let value = stored.observation.metric_value(metric);
    HistoricalSample {
        revision: stored.revision,
        completed_at_ms: stored.observation.observed_at_ms,
        measured_at_ms: value.map(|_| stored.observation.observed_at_ms),
        value,
    }
}

pub(super) fn compare_optional_desc(left: Option<f64>, right: Option<f64>) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => right.total_cmp(&left),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

pub(super) fn push_covered(covered: &mut Vec<TimeRange>, range: TimeRange) {
    if let Some(last) = covered.last_mut()
        && last.to_ms == range.from_ms
    {
        last.to_ms = range.to_ms;
        return;
    }
    covered.push(range);
}

pub(super) fn missing_reasons_from_coverage(coverage: &QueryCoverage) -> Vec<MissingReason> {
    let mut reasons = Vec::new();
    for gap in &coverage.gaps {
        if !reasons.contains(&gap.reason) {
            reasons.push(gap.reason.clone());
        }
    }
    reasons
}

/// One ranked row returned by an at-instant query.
#[derive(Clone, Debug, PartialEq)]
pub struct AtInstantRow {
    pub rank: u32,
    pub subject: ResourceSubject,
    pub value: f64,
    pub observed_at_ms: u64,
    pub process: Option<ProjectedProcessDetails>,
    pub lifecycle: Option<ProcessLifecycleState>,
}

/// Payload of an at-instant query result.
#[derive(Clone, Debug, PartialEq)]
pub struct AtInstantData {
    pub at_ms: u64,
    pub metric: LongRangeMetric,
    pub rows: Vec<AtInstantRow>,
    pub total_ranked: usize,
    pub gap_subjects: usize,
}

/// Request for "who was busiest at that moment".
#[derive(Clone, Debug, PartialEq)]
pub struct AtInstantQuery {
    pub at_ms: u64,
    pub metric: LongRangeMetric,
    pub limit: usize,
    pub max_staleness_ms: u64,
    pub filter: SubjectFilter,
    pub redaction: RedactionPolicy,
}

/// Request for bounded per-subject range samples.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeQuery {
    pub range: TimeRange,
    pub metric: LongRangeMetric,
    pub max_subjects: usize,
    pub max_points_per_subject: usize,
    pub filter: SubjectFilter,
    pub redaction: RedactionPolicy,
}

/// One subject's bounded chronological range series.
#[derive(Clone, Debug, PartialEq)]
pub struct SubjectRangeSeries {
    pub subject: ResourceSubject,
    pub process: Option<ProjectedProcessDetails>,
    pub samples: Vec<HistoricalSample>,
    pub observed: usize,
    pub gaps: usize,
    pub first_observed_at_ms: Option<u64>,
    pub last_observed_at_ms: Option<u64>,
    pub peak_value: Option<f64>,
    pub lifecycle: Option<ProcessLifecycleState>,
    pub points_truncated: bool,
}

/// Payload of a range query result.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeData {
    pub range: TimeRange,
    pub metric: LongRangeMetric,
    pub series: Vec<SubjectRangeSeries>,
    pub total_subjects: usize,
    pub points_truncated: bool,
}

/// Request for interval aggregation over a range.
#[derive(Clone, Debug, PartialEq)]
pub struct AggregateQuery {
    pub range: TimeRange,
    pub metric: LongRangeMetric,
    pub bucket_ms: u64,
    pub max_subjects: usize,
    pub filter: SubjectFilter,
    pub redaction: RedactionPolicy,
}

/// Aggregated statistics for one bucket over observed (non-gap) samples only.
#[derive(Clone, Debug, PartialEq)]
pub struct IntervalAggregate {
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub count: usize,
}

/// One time bucket; `value: None` means no observed value (gap preserved).
#[derive(Clone, Debug, PartialEq)]
pub struct AggregateBucket {
    pub range: TimeRange,
    pub value: Option<IntervalAggregate>,
    pub observed_samples: usize,
    pub gap_samples: usize,
}

/// One subject's bounded interval-aggregation series.
#[derive(Clone, Debug, PartialEq)]
pub struct SubjectAggregateSeries {
    pub subject: ResourceSubject,
    pub process: Option<ProjectedProcessDetails>,
    pub buckets: Vec<AggregateBucket>,
    pub peak_value: Option<f64>,
    pub lifecycle: Option<ProcessLifecycleState>,
}

/// Payload of an interval aggregation query result.
#[derive(Clone, Debug, PartialEq)]
pub struct AggregateData {
    pub range: TimeRange,
    pub bucket_ms: u64,
    pub metric: LongRangeMetric,
    pub series: Vec<SubjectAggregateSeries>,
    pub total_subjects: usize,
}

/// Lifecycle state visible in a range/aggregate result. `Exited` is only
/// emitted from an explicit recorded exit event, never inferred from absence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessLifecycleState {
    Observed,
    Exited { at_ms: u64 },
}

impl ProcessLifecycleState {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::Exited { .. } => "exited",
        }
    }
}

/// Typed reason an interval has no retained observation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MissingReason {
    NoRetainedSegments,
    MissingSegment { segment_id: SegmentId },
    CorruptSegment { segment_id: SegmentId },
    NoObservationsInRange,
}

impl MissingReason {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(&self) -> &'static str {
        match self {
            Self::NoRetainedSegments => "no_retained_segments",
            Self::MissingSegment { .. } => "missing_segment",
            Self::CorruptSegment { .. } => "corrupt_segment",
            Self::NoObservationsInRange => "no_observations_in_range",
        }
    }
}

/// One coverage gap with its typed missing reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryGap {
    pub range: TimeRange,
    pub reason: MissingReason,
}

/// Coverage ledger for a query range or instant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryCoverage {
    pub requested: TimeRange,
    pub covered: Vec<TimeRange>,
    pub gaps: Vec<QueryGap>,
}

impl QueryCoverage {
    /// Whether every instant in the requested range has healthy segment
    /// coverage.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.gaps.is_empty()
    }
}

/// Result-bound ledger: requested vs applied limit, total matches, truncation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueryTruncation {
    pub requested: usize,
    pub applied: usize,
    pub total_matches: usize,
    pub truncated: bool,
}

impl QueryTruncation {
    pub(super) fn bounded(requested: usize, cap: usize, total_matches: usize) -> Self {
        let applied = requested.min(cap);
        Self {
            requested,
            applied,
            total_matches,
            truncated: requested > applied || total_matches > applied,
        }
    }
}

/// Explicit long-range query result with coverage, gaps, truncation,
/// provenance and redaction metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryResult<T> {
    pub data: T,
    pub coverage: QueryCoverage,
    pub missing_reasons: Vec<MissingReason>,
    pub partial: bool,
    pub truncation: QueryTruncation,
    pub provenance: QueryProvenance,
    pub redaction: RedactionPolicy,
}

impl<T> QueryResult<T> {
    /// Historical results always carry retained-history provenance.
    #[must_use]
    pub fn is_historical(&self) -> bool {
        matches!(self.provenance, QueryProvenance::RetainedHistory)
    }

    /// Whether the result has complete coverage and no missing reasons.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        !self.partial && self.missing_reasons.is_empty() && self.coverage.is_complete()
    }
}
