//! Pure in-memory retained observation store/index and query execution
//! (OPS-0909).

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use taskforest_core::core::history::HistoricalSample;
use taskforest_core::core::process::ProcessLiveKey;

use super::model::*;
use super::query::*;

/// Pure in-memory retained observation store/index for fixtures and query
/// projection tests.
#[derive(Clone, Debug)]
pub struct InMemoryLongRangeHistory {
    retention: RetentionConfig,
    segments: BTreeMap<SegmentId, RetainedSegment>,
    observations: Vec<StoredObservation>,
    exits: BTreeMap<ProcessLiveKey, u64>,
    next_revision: u64,
}

impl InMemoryLongRangeHistory {
    /// Create an empty store with a validated retention configuration.
    #[must_use]
    pub fn new(retention: RetentionConfig) -> Self {
        Self {
            retention,
            segments: BTreeMap::new(),
            observations: Vec::new(),
            exits: BTreeMap::new(),
            next_revision: 1,
        }
    }

    /// Configured retention window.
    #[must_use]
    pub const fn retention(&self) -> RetentionConfig {
        self.retention
    }

    /// Register one disjoint retained segment.
    pub fn register_segment(&mut self, segment: RetainedSegment) -> Result<(), StoreError> {
        if !segment.range.is_valid() {
            return Err(StoreError::InvalidTimestamp);
        }
        if self.segments.contains_key(&segment.id) {
            return Err(StoreError::DuplicateSegment(segment.id));
        }
        if self
            .segments
            .values()
            .any(|existing| existing.range.intersects(segment.range))
        {
            return Err(StoreError::OverlappingSegment(segment.id));
        }
        self.segments.insert(segment.id, segment);
        Ok(())
    }

    /// Change one registered segment's integrity (for example after detecting
    /// a corrupt on-disk segment). Corrupt/missing data is excluded from
    /// queries and reported as a typed gap.
    pub fn set_segment_integrity(
        &mut self,
        id: SegmentId,
        integrity: SegmentIntegrity,
    ) -> Result<(), StoreError> {
        let Some(segment) = self.segments.get_mut(&id) else {
            return Err(StoreError::UnknownSegment(id));
        };
        segment.integrity = integrity;
        Ok(())
    }

    /// Append one archived observation into a healthy segment.
    pub fn append(&mut self, observation: HistoricalObservation) -> Result<(), StoreError> {
        if observation.observed_at_ms == 0 {
            return Err(StoreError::InvalidTimestamp);
        }
        if !observation.subject.is_valid() {
            return Err(StoreError::InvalidSubject);
        }
        if !valid_measurement(observation.cpu_usage_pct)
            || !valid_measurement(observation.memory_bytes)
        {
            return Err(StoreError::InvalidValue);
        }
        let Some(segment) = self.segments.get(&observation.segment) else {
            return Err(StoreError::UnknownSegment(observation.segment));
        };
        if !matches!(segment.integrity, SegmentIntegrity::Healthy)
            || !segment.range.contains(observation.observed_at_ms)
        {
            return Err(StoreError::SegmentUnavailable(observation.segment));
        }
        if self.observations.iter().any(|stored| {
            stored.observation.subject == observation.subject
                && stored.observation.observed_at_ms == observation.observed_at_ms
        }) {
            return Err(StoreError::DuplicateObservation {
                subject: observation.subject,
                observed_at_ms: observation.observed_at_ms,
            });
        }
        let revision = self.next_revision;
        self.next_revision = self.next_revision.saturating_add(1);
        self.observations.push(StoredObservation {
            revision,
            observation,
        });
        Ok(())
    }

    /// Explicitly archive a live observation into a retained segment.
    pub fn archive_live(
        &mut self,
        live: LiveObservation,
        segment: SegmentId,
    ) -> Result<(), StoreError> {
        self.append(live.archive(segment))
    }

    /// Record an explicit process exit event. Absence of samples is never
    /// inferred as an exit.
    pub fn record_process_exit(
        &mut self,
        key: ProcessLiveKey,
        at_ms: u64,
    ) -> Result<(), StoreError> {
        if at_ms == 0 {
            return Err(StoreError::InvalidTimestamp);
        }
        self.exits.insert(key, at_ms);
        Ok(())
    }

    /// "Who was busiest at that moment": latest observation per subject at or
    /// before `at_ms` within `max_staleness_ms`, ranked by the chosen metric.
    pub fn at_instant(
        &self,
        query: &AtInstantQuery,
        now_ms: u64,
    ) -> Result<QueryResult<AtInstantData>, QueryError> {
        if query.limit == 0 {
            return Err(QueryError::InvalidLimit);
        }
        if query.at_ms == u64::MAX {
            return Err(QueryError::InvalidRange);
        }
        self.validate_instant(query.at_ms, now_ms)?;
        let coverage = self.compute_coverage(TimeRange::point(query.at_ms));
        let mut missing_reasons = missing_reasons_from_coverage(&coverage);
        let floor = query.at_ms.saturating_sub(query.max_staleness_ms);
        let mut latest: BTreeMap<ResourceSubject, &StoredObservation> = BTreeMap::new();
        let mut latest_details: BTreeMap<ResourceSubject, (u64, u64, &ProcessDetails)> =
            BTreeMap::new();
        for stored in &self.observations {
            let observation = &stored.observation;
            if observation.observed_at_ms > query.at_ms
                || !self.observation_in_healthy_segment(stored)
                || !query.filter.matches(&observation.subject)
            {
                continue;
            }
            if let Some(details) = &observation.process {
                let candidate = (observation.observed_at_ms, stored.revision);
                let replace = latest_details
                    .get(&observation.subject)
                    .is_none_or(|(at, revision, _)| candidate > (*at, *revision));
                if replace {
                    latest_details.insert(
                        observation.subject.clone(),
                        (observation.observed_at_ms, stored.revision, details),
                    );
                }
            }
            if observation.observed_at_ms < floor {
                continue;
            }
            match latest.entry(observation.subject.clone()) {
                Entry::Vacant(entry) => {
                    entry.insert(stored);
                }
                Entry::Occupied(mut entry) => {
                    let existing = *entry.get();
                    if (observation.observed_at_ms, stored.revision)
                        >= (existing.observation.observed_at_ms, existing.revision)
                    {
                        entry.insert(stored);
                    }
                }
            }
        }
        let mut gap_subjects = 0usize;
        let mut ranked = Vec::new();
        for (subject, stored) in latest {
            let observation = &stored.observation;
            if let ResourceSubject::Process(key) = &subject
                && self
                    .exits
                    .get(key)
                    .is_some_and(|exit_at| *exit_at <= query.at_ms)
            {
                continue;
            }
            let Some(value) = observation.metric_value(query.metric) else {
                gap_subjects = gap_subjects.saturating_add(1);
                continue;
            };
            let process = latest_details
                .get(&subject)
                .map(|(_, _, details)| ProjectedProcessDetails::project(details, query.redaction));
            ranked.push((value, subject, observation.observed_at_ms, process));
        }
        ranked.sort_by(|left, right| {
            right
                .0
                .total_cmp(&left.0)
                .then_with(|| left.1.cmp(&right.1))
        });
        let total_ranked = ranked.len();
        let truncation = QueryTruncation::bounded(query.limit, MAX_TOP_N_ROWS, total_ranked);
        let rows = ranked
            .into_iter()
            .take(truncation.applied)
            .enumerate()
            .map(|(index, (value, subject, observed_at_ms, process))| {
                let lifecycle = (subject.kind() == SubjectKind::Process)
                    .then_some(ProcessLifecycleState::Observed);
                AtInstantRow {
                    rank: u32::try_from(index + 1).unwrap_or(u32::MAX),
                    subject,
                    value,
                    observed_at_ms,
                    process,
                    lifecycle,
                }
            })
            .collect();
        if coverage.is_complete() && total_ranked == 0 {
            missing_reasons.push(MissingReason::NoObservationsInRange);
        }
        Ok(QueryResult {
            data: AtInstantData {
                at_ms: query.at_ms,
                metric: query.metric,
                rows,
                total_ranked,
                gap_subjects,
            },
            partial: !missing_reasons.is_empty() || !coverage.gaps.is_empty(),
            coverage,
            missing_reasons,
            truncation,
            provenance: QueryProvenance::RetainedHistory,
            redaction: query.redaction,
        })
    }

    /// Range query returning per-subject samples in chronological order, with
    /// explicit gap samples and bounded points/subjects.
    pub fn range(
        &self,
        query: &RangeQuery,
        now_ms: u64,
    ) -> Result<QueryResult<RangeData>, QueryError> {
        if query.max_subjects == 0 || query.max_points_per_subject == 0 {
            return Err(QueryError::InvalidLimit);
        }
        self.validate_range(query.range, now_ms)?;
        let coverage = self.compute_coverage(query.range);
        let mut missing_reasons = missing_reasons_from_coverage(&coverage);
        let mut grouped: BTreeMap<ResourceSubject, Vec<&StoredObservation>> = BTreeMap::new();
        let mut latest_details: BTreeMap<ResourceSubject, (u64, u64, &ProcessDetails)> =
            BTreeMap::new();
        for stored in &self.observations {
            let observation = &stored.observation;
            if !query.range.contains(observation.observed_at_ms)
                || !self.observation_in_healthy_segment(stored)
                || !query.filter.matches(&observation.subject)
            {
                continue;
            }
            grouped
                .entry(observation.subject.clone())
                .or_default()
                .push(stored);
            if let Some(details) = &observation.process {
                let candidate = (observation.observed_at_ms, stored.revision);
                let replace = latest_details
                    .get(&observation.subject)
                    .is_none_or(|(at, revision, _)| candidate > (*at, *revision));
                if replace {
                    latest_details.insert(
                        observation.subject.clone(),
                        (observation.observed_at_ms, stored.revision, details),
                    );
                }
            }
        }
        let points_limit = query
            .max_points_per_subject
            .min(MAX_RANGE_POINTS_PER_SUBJECT);
        let mut points_truncated = false;
        let mut series = Vec::with_capacity(grouped.len());
        for (subject, mut entries) in grouped {
            entries.sort_by_key(|stored| (stored.observation.observed_at_ms, stored.revision));
            let mut samples: Vec<HistoricalSample> = entries
                .iter()
                .map(|stored| sample_for(stored, query.metric))
                .collect();
            let observed = samples
                .iter()
                .filter(|sample| sample.value.is_some())
                .count();
            let gaps = samples.len().saturating_sub(observed);
            let first_observed_at_ms = samples.first().map(|sample| sample.completed_at_ms);
            let last_observed_at_ms = samples.last().map(|sample| sample.completed_at_ms);
            let peak_value = samples
                .iter()
                .filter_map(|sample| sample.value)
                .fold(None, |peak: Option<f64>, value| {
                    Some(peak.map_or(value, |current| current.max(value)))
                });
            let truncated = samples.len() > points_limit;
            if truncated {
                let keep_from = samples.len() - points_limit;
                samples.drain(..keep_from);
                points_truncated = true;
            }
            let process = latest_details
                .get(&subject)
                .map(|(_, _, details)| ProjectedProcessDetails::project(details, query.redaction));
            let lifecycle = match &subject {
                ResourceSubject::Process(key) => Some(
                    self.exits
                        .get(key)
                        .map_or(ProcessLifecycleState::Observed, |at_ms| {
                            ProcessLifecycleState::Exited { at_ms: *at_ms }
                        }),
                ),
                _ => None,
            };
            series.push(SubjectRangeSeries {
                subject,
                process,
                samples,
                observed,
                gaps,
                first_observed_at_ms,
                last_observed_at_ms,
                peak_value,
                lifecycle,
                points_truncated: truncated,
            });
        }
        series.sort_by(|left, right| {
            compare_optional_desc(left.peak_value, right.peak_value)
                .then_with(|| left.subject.cmp(&right.subject))
        });
        let total_subjects = series.len();
        let any_observed = series.iter().any(|row| row.observed > 0);
        let truncation =
            QueryTruncation::bounded(query.max_subjects, MAX_RANGE_SUBJECTS, total_subjects);
        series.truncate(truncation.applied);
        if coverage.is_complete() && !any_observed {
            missing_reasons.push(MissingReason::NoObservationsInRange);
        }
        Ok(QueryResult {
            data: RangeData {
                range: query.range,
                metric: query.metric,
                series,
                total_subjects,
                points_truncated,
            },
            partial: !missing_reasons.is_empty() || !coverage.gaps.is_empty(),
            coverage,
            missing_reasons,
            truncation,
            provenance: QueryProvenance::RetainedHistory,
            redaction: query.redaction,
        })
    }

    /// Interval aggregation query preserving empty/gap buckets as `None`.
    pub fn aggregate(
        &self,
        query: &AggregateQuery,
        now_ms: u64,
    ) -> Result<QueryResult<AggregateData>, QueryError> {
        if query.max_subjects == 0 {
            return Err(QueryError::InvalidLimit);
        }
        if query.bucket_ms == 0 {
            return Err(QueryError::InvalidBucket);
        }
        self.validate_range(query.range, now_ms)?;
        let bucket_count_u64 = query.range.duration_ms().div_ceil(query.bucket_ms);
        if bucket_count_u64 > MAX_AGGREGATE_BUCKETS as u64 {
            return Err(QueryError::TooManyBuckets {
                requested: usize::try_from(bucket_count_u64).unwrap_or(usize::MAX),
                limit: MAX_AGGREGATE_BUCKETS,
            });
        }
        let bucket_count = usize::try_from(bucket_count_u64).unwrap_or(MAX_AGGREGATE_BUCKETS);
        let coverage = self.compute_coverage(query.range);
        let mut missing_reasons = missing_reasons_from_coverage(&coverage);
        let mut grouped: BTreeMap<ResourceSubject, Vec<&StoredObservation>> = BTreeMap::new();
        let mut latest_details: BTreeMap<ResourceSubject, (u64, u64, &ProcessDetails)> =
            BTreeMap::new();
        for stored in &self.observations {
            let observation = &stored.observation;
            if !query.range.contains(observation.observed_at_ms)
                || !self.observation_in_healthy_segment(stored)
                || !query.filter.matches(&observation.subject)
            {
                continue;
            }
            grouped
                .entry(observation.subject.clone())
                .or_default()
                .push(stored);
            if let Some(details) = &observation.process {
                let candidate = (observation.observed_at_ms, stored.revision);
                let replace = latest_details
                    .get(&observation.subject)
                    .is_none_or(|(at, revision, _)| candidate > (*at, *revision));
                if replace {
                    latest_details.insert(
                        observation.subject.clone(),
                        (observation.observed_at_ms, stored.revision, details),
                    );
                }
            }
        }
        let mut series = Vec::with_capacity(grouped.len());
        for (subject, entries) in grouped {
            let mut accumulators = vec![BucketAccumulator::default(); bucket_count];
            let mut peak_value: Option<f64> = None;
            for stored in entries {
                let observation = &stored.observation;
                let offset = observation.observed_at_ms - query.range.from_ms;
                let index_u64 = offset / query.bucket_ms;
                let Some(index) = usize::try_from(index_u64).ok() else {
                    continue;
                };
                let Some(accumulator) = accumulators.get_mut(index) else {
                    continue;
                };
                match observation.metric_value(query.metric) {
                    Some(value) => {
                        accumulator.observe(value);
                        peak_value = Some(peak_value.map_or(value, |current| current.max(value)));
                    }
                    None => accumulator.gap_samples = accumulator.gap_samples.saturating_add(1),
                }
            }
            let buckets = accumulators
                .into_iter()
                .enumerate()
                .map(|(index, accumulator)| {
                    let from_ms = query.range.from_ms.saturating_add(
                        u64::try_from(index)
                            .unwrap_or(u64::MAX)
                            .saturating_mul(query.bucket_ms),
                    );
                    let to_ms = from_ms
                        .saturating_add(query.bucket_ms)
                        .min(query.range.to_ms);
                    AggregateBucket {
                        range: TimeRange::new(from_ms, to_ms),
                        value: accumulator.aggregate(),
                        observed_samples: accumulator.observed_samples,
                        gap_samples: accumulator.gap_samples,
                    }
                })
                .collect();
            let process = latest_details
                .get(&subject)
                .map(|(_, _, details)| ProjectedProcessDetails::project(details, query.redaction));
            let lifecycle = match &subject {
                ResourceSubject::Process(key) => Some(
                    self.exits
                        .get(key)
                        .map_or(ProcessLifecycleState::Observed, |at_ms| {
                            ProcessLifecycleState::Exited { at_ms: *at_ms }
                        }),
                ),
                _ => None,
            };
            series.push(SubjectAggregateSeries {
                subject,
                process,
                buckets,
                peak_value,
                lifecycle,
            });
        }
        series.sort_by(|left, right| {
            compare_optional_desc(left.peak_value, right.peak_value)
                .then_with(|| left.subject.cmp(&right.subject))
        });
        let total_subjects = series.len();
        let any_observed = series.iter().any(|row| row.peak_value.is_some());
        let truncation =
            QueryTruncation::bounded(query.max_subjects, MAX_AGGREGATE_SUBJECTS, total_subjects);
        series.truncate(truncation.applied);
        if coverage.is_complete() && !any_observed {
            missing_reasons.push(MissingReason::NoObservationsInRange);
        }
        Ok(QueryResult {
            data: AggregateData {
                range: query.range,
                bucket_ms: query.bucket_ms,
                metric: query.metric,
                series,
                total_subjects,
            },
            partial: !missing_reasons.is_empty() || !coverage.gaps.is_empty(),
            coverage,
            missing_reasons,
            truncation,
            provenance: QueryProvenance::RetainedHistory,
            redaction: query.redaction,
        })
    }

    fn validate_range(&self, range: TimeRange, now_ms: u64) -> Result<(), QueryError> {
        if !range.is_valid() {
            return Err(QueryError::InvalidRange);
        }
        let window = self.retention.resolve_window(now_ms);
        let duration = range.duration_ms();
        if duration > window.window_ms {
            return Err(QueryError::RetentionUnavailable(
                RetentionUnavailable::RangeExceedsRetention {
                    requested_ms: duration,
                    retention_ms: window.window_ms,
                },
            ));
        }
        if range.from_ms < window.floor_ms {
            return Err(QueryError::RetentionUnavailable(
                RetentionUnavailable::RangeOutsideRetention {
                    requested_from_ms: range.from_ms,
                    retention_floor_ms: window.floor_ms,
                },
            ));
        }
        Ok(())
    }

    fn validate_instant(&self, at_ms: u64, now_ms: u64) -> Result<(), QueryError> {
        let window = self.retention.resolve_window(now_ms);
        if at_ms < window.floor_ms {
            return Err(QueryError::RetentionUnavailable(
                RetentionUnavailable::InstantOutsideRetention {
                    at_ms,
                    retention_floor_ms: window.floor_ms,
                },
            ));
        }
        Ok(())
    }

    fn observation_in_healthy_segment(&self, stored: &StoredObservation) -> bool {
        let observation = &stored.observation;
        self.segments
            .get(&observation.segment)
            .is_some_and(|segment| {
                matches!(segment.integrity, SegmentIntegrity::Healthy)
                    && segment.range.contains(observation.observed_at_ms)
            })
    }

    fn compute_coverage(&self, requested: TimeRange) -> QueryCoverage {
        let mut covered = Vec::new();
        let mut gaps = Vec::new();
        if !requested.is_valid() {
            return QueryCoverage {
                requested,
                covered,
                gaps,
            };
        }
        let mut intersecting = self
            .segments
            .values()
            .filter(|segment| segment.range.intersects(requested))
            .collect::<Vec<_>>();
        intersecting.sort_by_key(|segment| (segment.range.from_ms, segment.id));
        if intersecting.is_empty() {
            gaps.push(QueryGap {
                range: requested,
                reason: MissingReason::NoRetainedSegments,
            });
            return QueryCoverage {
                requested,
                covered,
                gaps,
            };
        }
        let mut cursor = requested.from_ms;
        for segment in intersecting {
            let start = segment.range.from_ms.max(requested.from_ms);
            let end = segment.range.to_ms.min(requested.to_ms);
            if start > cursor {
                gaps.push(QueryGap {
                    range: TimeRange::new(cursor, start),
                    reason: MissingReason::NoRetainedSegments,
                });
            }
            let range = TimeRange::new(start, end);
            match &segment.integrity {
                SegmentIntegrity::Healthy => push_covered(&mut covered, range),
                SegmentIntegrity::Missing => gaps.push(QueryGap {
                    range,
                    reason: MissingReason::MissingSegment {
                        segment_id: segment.id,
                    },
                }),
                SegmentIntegrity::Corrupt { .. } => gaps.push(QueryGap {
                    range,
                    reason: MissingReason::CorruptSegment {
                        segment_id: segment.id,
                    },
                }),
            }
            cursor = cursor.max(end);
        }
        if cursor < requested.to_ms {
            gaps.push(QueryGap {
                range: TimeRange::new(cursor, requested.to_ms),
                reason: MissingReason::NoRetainedSegments,
            });
        }
        QueryCoverage {
            requested,
            covered,
            gaps,
        }
    }
}

impl LongRangeHistoryIndex for InMemoryLongRangeHistory {
    fn at_instant(
        &self,
        query: &AtInstantQuery,
        now_ms: u64,
    ) -> Result<QueryResult<AtInstantData>, QueryError> {
        InMemoryLongRangeHistory::at_instant(self, query, now_ms)
    }

    fn range(&self, query: &RangeQuery, now_ms: u64) -> Result<QueryResult<RangeData>, QueryError> {
        InMemoryLongRangeHistory::range(self, query, now_ms)
    }

    fn aggregate(
        &self,
        query: &AggregateQuery,
        now_ms: u64,
    ) -> Result<QueryResult<AggregateData>, QueryError> {
        InMemoryLongRangeHistory::aggregate(self, query, now_ms)
    }
}

fn valid_measurement(value: Option<f64>) -> bool {
    value.is_none_or(|value| value.is_finite() && value >= 0.0)
}
