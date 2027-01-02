//! Behavior tests for layered history retention and honest compaction (OPS-0904).

use super::*;
use crate::core::history::{HistoryMetric, HistorySeriesKey};

fn tier(
    tier: HistoryTier,
    max_age_ms: u64,
    sampling_interval_ms: u64,
    max_samples: usize,
    max_bytes: u64,
    aggregation: HistoryCompactionAggregation,
) -> HistoryTierPolicy {
    HistoryTierPolicy {
        tier,
        max_age_ms,
        sampling_interval_ms,
        max_samples,
        max_bytes,
        aggregation,
    }
}

fn config() -> HistoryRetentionConfig {
    let large_bytes = RETAINED_SAMPLE_ENCODED_BYTES * 1_000;
    HistoryRetentionConfig::new(
        tier(
            HistoryTier::Hot,
            1_000,
            100,
            10,
            large_bytes,
            HistoryCompactionAggregation::Maximum,
        ),
        tier(
            HistoryTier::Warm,
            10_000,
            1_000,
            10,
            large_bytes,
            HistoryCompactionAggregation::Maximum,
        ),
        tier(
            HistoryTier::Cold,
            100_000,
            10_000,
            10,
            large_bytes,
            HistoryCompactionAggregation::Maximum,
        ),
    )
}

fn key() -> HistorySeriesKey {
    HistorySeriesKey::system(HistoryMetric::CpuUsagePct)
}

fn store_with(config: HistoryRetentionConfig) -> HistoryRetentionStore {
    HistoryRetentionStore::new(key(), config).expect("valid fixture store")
}

#[test]
fn tier_assignment_and_decimation_choose_real_samples() {
    let config = config();
    config.validate().expect("fixture config validates");
    assert_eq!(
        config.tier_for_timestamp(1_000_000, 999_500),
        Some(HistoryTier::Hot)
    );
    assert_eq!(
        config.tier_for_timestamp(1_000_000, 995_000),
        Some(HistoryTier::Warm)
    );
    assert_eq!(
        config.tier_for_timestamp(1_000_000, 950_000),
        Some(HistoryTier::Cold)
    );
    assert_eq!(config.tier_for_timestamp(1_000_000, 800_000), None);
    assert_eq!(
        config.tier_for_timestamp(1_000_000, 1_000_500),
        Some(HistoryTier::Hot)
    );

    let samples = vec![
        RetainedSample::observed(1_010, 1.0).expect("finite"),
        RetainedSample::observed(1_020, 9.0).expect("finite"),
        RetainedSample::observed(1_040, 3.0).expect("finite"),
        RetainedSample::observed(1_150, 4.0).expect("finite"),
    ];
    let maximum = compact_history_samples(&samples, 100, HistoryCompactionAggregation::Maximum)
        .expect("compact");
    assert_eq!(maximum.len(), 2);
    assert_eq!(maximum[0].timestamp_ms, 1_020);
    assert_eq!(maximum[0].value, Some(9.0));
    assert_eq!(maximum[0].source_count, 3);
    assert!(maximum[0].is_aggregated());
    assert_eq!(maximum[1].timestamp_ms, 1_150);
    assert_eq!(maximum[1].source_count, 1);
    assert!(!maximum[1].is_aggregated());

    let earliest = compact_history_samples(&samples, 100, HistoryCompactionAggregation::Earliest)
        .expect("compact");
    assert_eq!(
        (earliest[0].timestamp_ms, earliest[0].value),
        (1_010, Some(1.0))
    );
    let latest = compact_history_samples(&samples, 100, HistoryCompactionAggregation::Latest)
        .expect("compact");
    assert_eq!(
        (latest[0].timestamp_ms, latest[0].value),
        (1_040, Some(3.0))
    );
    let minimum = compact_history_samples(&samples, 100, HistoryCompactionAggregation::Minimum)
        .expect("compact");
    assert_eq!(
        (minimum[0].timestamp_ms, minimum[0].value),
        (1_010, Some(1.0))
    );
    assert_eq!(minimum[0].source_count, 3);
}

#[test]
fn gaps_survive_compaction_without_zero_fill_or_cross_gap_aggregation() {
    let samples = vec![
        RetainedSample::observed(110, 5.0).expect("finite"),
        RetainedSample::observed(120, 7.0).expect("finite"),
        RetainedSample::gap(130),
        RetainedSample::observed(140, 9.0).expect("finite"),
        RetainedSample::observed(160, 11.0).expect("finite"),
        RetainedSample::gap(170),
    ];
    let compacted = compact_history_samples(&samples, 100, HistoryCompactionAggregation::Maximum)
        .expect("compact");
    assert_eq!(compacted.len(), 4);
    assert_eq!(compacted[0].value, Some(7.0));
    assert_eq!(compacted[0].source_count, 2);
    assert_eq!(compacted[1], RetainedSample::gap(130));
    assert_eq!(compacted[2].value, Some(11.0));
    assert_eq!(compacted[2].timestamp_ms, 160);
    assert_eq!(compacted[2].source_count, 2);
    assert_eq!(compacted[3], RetainedSample::gap(170));
    assert!(
        compacted
            .iter()
            .all(|sample| { sample.is_gap() || sample.value.is_some_and(f64::is_finite) })
    );
    assert_eq!(
        compact_history_samples(
            &[RetainedSample::gap(50)],
            100,
            HistoryCompactionAggregation::Maximum
        )
        .expect("gap only"),
        vec![RetainedSample::gap(50)]
    );
}

#[test]
fn corrupt_segment_isolation_preserves_readable_samples_and_marks_query() {
    let mut store = store_with(config());
    store.ingest_observed(100, 1.0).expect("ingest");
    store.ingest_gap(200).expect("ingest gap");
    store.ingest_observed(1_500, 2.0).expect("ingest");
    let report = CorruptSegmentReport::new(
        7,
        300,
        1_400,
        CorruptSegmentReason::ChecksumMismatch,
        Some(512),
    )
    .expect("valid report");
    store
        .isolate_corrupt_segment(report.clone())
        .expect("isolate");
    assert_eq!(store.samples().len(), 3);

    let query = store
        .query(
            HistoryTimeRange::new(0, 2_000).expect("range"),
            HistoryOrdering::Ascending,
        )
        .expect("query");
    assert_eq!(query.samples.len(), 3);
    assert_eq!(query.gap_samples, 1);
    assert_eq!(query.observed_samples, 2);
    assert_eq!(query.corrupt_segments, vec![report.clone()]);
    assert!(query.has_unreadable_segments());

    let only_corrupt = store
        .query(
            HistoryTimeRange::new(300, 1_400).expect("range"),
            HistoryOrdering::Ascending,
        )
        .expect("query");
    assert!(only_corrupt.samples.is_empty());
    assert_eq!(only_corrupt.corrupt_segments.len(), 1);
    assert!(only_corrupt.has_unreadable_segments());

    let before = store
        .query(
            HistoryTimeRange::new(0, 299).expect("range"),
            HistoryOrdering::Ascending,
        )
        .expect("query");
    assert!(before.corrupt_segments.is_empty());
    assert_eq!(before.samples.len(), 2);

    assert_eq!(
        store.isolate_corrupt_segment(report),
        Err(HistoryRetentionError::DuplicateCorruptSegment { segment_id: 7 })
    );
    assert_eq!(
        CorruptSegmentReport::new(8, 20, 10, CorruptSegmentReason::Truncated, None),
        Err(HistoryRetentionError::InvalidTimestampRange {
            start_ms: 20,
            end_ms: 10
        })
    );
}

#[test]
fn count_cap_is_explicit_audited_and_keeps_newest() {
    let large_bytes = RETAINED_SAMPLE_ENCODED_BYTES * 100;
    let c = HistoryRetentionConfig::new(
        tier(
            HistoryTier::Hot,
            100_000,
            1,
            2,
            large_bytes,
            HistoryCompactionAggregation::Maximum,
        ),
        tier(
            HistoryTier::Warm,
            200_000,
            1,
            10,
            large_bytes,
            HistoryCompactionAggregation::Maximum,
        ),
        tier(
            HistoryTier::Cold,
            300_000,
            1,
            10,
            large_bytes,
            HistoryCompactionAggregation::Maximum,
        ),
    );
    let mut store = store_with(c);
    for timestamp in [1_000u64, 2_000, 3_000, 4_000, 5_000] {
        store.ingest_observed(timestamp, 1.0).expect("ingest");
    }
    assert_eq!(store.samples().len(), 5, "ingest must not delete hiddenly");
    let plan = store.plan_maintenance(10_000).expect("plan");
    assert_eq!(plan.retained_samples.len(), 2);
    assert_eq!(store.samples().len(), 5, "planning must be pure");
    let outcome = store.maintain(10_000).expect("maintain");
    assert_eq!(outcome.retained_samples, 2);
    assert_eq!(outcome.deleted_records, 3);
    assert_eq!(outcome.compacted_records, 0);
    assert_eq!(
        store.samples(),
        &[
            RetainedSample::observed(4_000, 1.0).expect("finite"),
            RetainedSample::observed(5_000, 1.0).expect("finite"),
        ]
    );
    assert_eq!(outcome.audit.len(), 1);
    assert_eq!(
        outcome.audit[0],
        HistoryMaintenanceAudit {
            at_ms: 10_000,
            action: HistoryMaintenanceAction::Deletion,
            tier: HistoryTier::Hot,
            reason: HistoryMaintenanceReason::TierSampleCap,
            input_samples: 3,
            output_samples: 0,
            freed_bytes: RETAINED_SAMPLE_ENCODED_BYTES * 3,
            first_timestamp_ms: Some(1_000),
            last_timestamp_ms: Some(3_000),
        }
    );
    assert_eq!(store.audit(), outcome.audit.as_slice());
}

#[test]
fn byte_cap_enforces_disk_budget_with_explicit_deletion_audit() {
    let bytes_cap = RETAINED_SAMPLE_ENCODED_BYTES * 2;
    let c = HistoryRetentionConfig::new(
        tier(
            HistoryTier::Hot,
            100_000,
            1,
            10,
            bytes_cap,
            HistoryCompactionAggregation::Maximum,
        ),
        tier(
            HistoryTier::Warm,
            200_000,
            1,
            10,
            bytes_cap * 10,
            HistoryCompactionAggregation::Maximum,
        ),
        tier(
            HistoryTier::Cold,
            300_000,
            1,
            10,
            bytes_cap * 10,
            HistoryCompactionAggregation::Maximum,
        ),
    );
    let mut store = store_with(c);
    for timestamp in [1_000u64, 2_000, 3_000, 4_000] {
        store.ingest_observed(timestamp, 2.0).expect("ingest");
    }
    let outcome = store.maintain(10_000).expect("maintain");
    assert_eq!(store.samples().len(), 2);
    assert_eq!(
        store
            .samples()
            .iter()
            .map(|sample| sample.timestamp_ms)
            .collect::<Vec<_>>(),
        [3_000, 4_000]
    );
    let stored_bytes: u64 = store
        .samples()
        .iter()
        .map(|sample| sample.encoded_bytes())
        .sum();
    assert!(stored_bytes <= bytes_cap);
    assert!(outcome.audit.iter().any(|record| {
        record.action == HistoryMaintenanceAction::Deletion
            && record.reason == HistoryMaintenanceReason::TierByteCap
            && record.input_samples == 2
            && record.freed_bytes == bytes_cap
    }));
    assert_eq!(outcome.deleted_records, 2);
}

#[test]
fn age_expiry_and_compaction_emit_structured_audit() {
    let c = HistoryRetentionConfig::new(
        tier(
            HistoryTier::Hot,
            100,
            100,
            10,
            RETAINED_SAMPLE_ENCODED_BYTES * 100,
            HistoryCompactionAggregation::Maximum,
        ),
        tier(
            HistoryTier::Warm,
            10_000,
            1_000,
            10,
            RETAINED_SAMPLE_ENCODED_BYTES * 100,
            HistoryCompactionAggregation::Maximum,
        ),
        tier(
            HistoryTier::Cold,
            50_000,
            10_000,
            10,
            RETAINED_SAMPLE_ENCODED_BYTES * 100,
            HistoryCompactionAggregation::Maximum,
        ),
    );
    let mut store = store_with(c);
    store.ingest_observed(100, 1.0).expect("ingest");
    store.ingest_observed(99_900, 4.0).expect("ingest");
    store.ingest_observed(99_910, 8.0).expect("ingest");
    store.ingest_observed(99_920, 6.0).expect("ingest");
    let outcome = store.maintain(100_000).expect("maintain");
    assert_eq!(store.samples().len(), 1);
    assert_eq!(store.samples()[0].timestamp_ms, 99_910);
    assert_eq!(store.samples()[0].value, Some(8.0));
    assert_eq!(store.samples()[0].source_count, 3);
    assert_eq!(outcome.retained_samples, 1);
    assert_eq!(outcome.deleted_records, 1);
    assert_eq!(outcome.compacted_records, 2);
    assert!(outcome.audit.iter().any(|record| {
        record.action == HistoryMaintenanceAction::Deletion
            && record.reason == HistoryMaintenanceReason::AgeExpired
            && record.tier == HistoryTier::Cold
            && record.input_samples == 1
            && record.first_timestamp_ms == Some(100)
    }));
    assert!(outcome.audit.iter().any(|record| {
        record.action == HistoryMaintenanceAction::Compaction
            && record.reason == HistoryMaintenanceReason::Downsampling
            && record.tier == HistoryTier::Hot
            && record.input_samples == 3
            && record.output_samples == 1
            && record.freed_bytes == RETAINED_SAMPLE_ENCODED_BYTES * 2
    }));
}

#[test]
fn query_over_range_preserves_gaps_and_ordering_semantics() {
    let mut store = store_with(config());
    store.ingest_observed(100, 1.0).expect("ingest");
    store.ingest_gap(200).expect("gap");
    store.ingest_observed(300, 3.0).expect("ingest");
    store.ingest_gap(400).expect("gap");
    store.ingest_observed(500, 5.0).expect("ingest");
    let range = HistoryTimeRange::new(150, 450).expect("range");
    let ascending = store
        .query(range, HistoryOrdering::Ascending)
        .expect("query");
    assert_eq!(
        ascending
            .samples
            .iter()
            .map(|s| (s.timestamp_ms, s.value))
            .collect::<Vec<_>>(),
        [(200, None), (300, Some(3.0)), (400, None)]
    );
    assert_eq!(ascending.gap_samples, 2);
    assert_eq!(ascending.observed_samples, 1);
    assert!(ascending.corrupt_segments.is_empty());
    let descending = store
        .query(range, HistoryOrdering::Descending)
        .expect("query");
    assert_eq!(
        descending
            .samples
            .iter()
            .map(|s| s.timestamp_ms)
            .collect::<Vec<_>>(),
        [400, 300, 200]
    );
    let empty = store
        .query(
            HistoryTimeRange::new(600, 700).expect("range"),
            HistoryOrdering::Ascending,
        )
        .expect("query");
    assert!(empty.samples.is_empty());
    assert_eq!((empty.gap_samples, empty.observed_samples), (0, 0));
    assert_eq!(
        HistoryTimeRange::new(500, 400),
        Err(HistoryRetentionError::InvalidTimestampRange {
            start_ms: 500,
            end_ms: 400
        })
    );
    assert_eq!(
        store.query(
            HistoryTimeRange {
                start_ms: 500,
                end_ms: 400
            },
            HistoryOrdering::Ascending
        ),
        Err(HistoryRetentionError::InvalidTimestampRange {
            start_ms: 500,
            end_ms: 400
        })
    );
}

#[test]
fn empty_input_is_stable_for_query_plan_and_compaction() {
    let mut store = store_with(config());
    let query = store
        .query(
            HistoryTimeRange::new(0, 100).expect("range"),
            HistoryOrdering::Ascending,
        )
        .expect("query");
    assert!(query.samples.is_empty());
    assert!(query.corrupt_segments.is_empty());
    let outcome = store.maintain(50_000).expect("maintain");
    assert_eq!(
        outcome,
        HistoryMaintenanceOutcome {
            at_ms: 50_000,
            retained_samples: 0,
            compacted_records: 0,
            deleted_records: 0,
            audit: Vec::new(),
        }
    );
    assert!(store.audit().is_empty());
    assert_eq!(
        compact_history_samples(&[], 100, HistoryCompactionAggregation::Maximum),
        Ok(Vec::new())
    );
}

#[test]
fn deterministic_order_across_ingest_query_corruption_and_planning() {
    let mut store = store_with(config());
    for (timestamp, value) in [
        (300u64, Some(3.0)),
        (100, Some(1.0)),
        (200, None),
        (200, Some(2.0)),
    ] {
        match value {
            Some(value) => store.ingest_observed(timestamp, value).expect("ingest"),
            None => store.ingest_gap(timestamp).expect("gap"),
        }
    }
    assert_eq!(
        store
            .samples()
            .iter()
            .map(|s| (s.timestamp_ms, s.value))
            .collect::<Vec<_>>(),
        [
            (100, Some(1.0)),
            (200, None),
            (200, Some(2.0)),
            (300, Some(3.0))
        ]
    );
    for segment in [
        CorruptSegmentReport::new(2, 500, 600, CorruptSegmentReason::DecodeError, None)
            .expect("report"),
        CorruptSegmentReport::new(1, 100, 200, CorruptSegmentReason::Truncated, None)
            .expect("report"),
    ] {
        store.isolate_corrupt_segment(segment).expect("isolate");
    }
    let range = HistoryTimeRange::new(0, 1_000).expect("range");
    let ascending = store
        .query(range, HistoryOrdering::Ascending)
        .expect("query");
    assert_eq!(
        ascending
            .corrupt_segments
            .iter()
            .map(|s| s.segment_id)
            .collect::<Vec<_>>(),
        [1, 2]
    );
    let descending = store
        .query(range, HistoryOrdering::Descending)
        .expect("query");
    assert_eq!(
        descending
            .samples
            .iter()
            .map(|s| s.timestamp_ms)
            .collect::<Vec<_>>(),
        [300, 200, 200, 100]
    );
    assert_eq!(
        ascending,
        store
            .query(range, HistoryOrdering::Ascending)
            .expect("repeat")
    );
    assert_eq!(
        store.plan_maintenance(10_000).expect("plan"),
        store.plan_maintenance(10_000).expect("plan repeat")
    );
}

#[test]
fn invalid_configuration_and_inputs_are_rejected_typed() {
    let mut wrong_count = config();
    wrong_count.tiers.pop();
    assert_eq!(
        wrong_count.validate(),
        Err(HistoryRetentionError::WrongTierCount {
            expected: 3,
            actual: 2
        })
    );
    let mut wrong_order = config();
    wrong_order.tiers[0].tier = HistoryTier::Warm;
    assert_eq!(
        wrong_order.validate(),
        Err(HistoryRetentionError::TierOrderMismatch {
            expected: HistoryTier::Hot,
            actual: HistoryTier::Warm
        })
    );
    let mut overlapping = config();
    overlapping.tiers[1].max_age_ms = overlapping.tiers[0].max_age_ms;
    assert_eq!(
        overlapping.validate(),
        Err(HistoryRetentionError::OverlappingTierAgeRange {
            tier: HistoryTier::Warm,
            previous_max_age_ms: 1_000,
            max_age_ms: 1_000
        })
    );
    let mut zero_age = config();
    zero_age.tiers[0].max_age_ms = 0;
    assert_eq!(
        zero_age.validate(),
        Err(HistoryRetentionError::ZeroTierAgeLimit(HistoryTier::Hot))
    );
    let mut zero_interval = config();
    zero_interval.tiers[0].sampling_interval_ms = 0;
    assert_eq!(
        zero_interval.validate(),
        Err(HistoryRetentionError::ZeroSamplingInterval(
            HistoryTier::Hot
        ))
    );
    let mut decreasing = config();
    decreasing.tiers[1].sampling_interval_ms = 50;
    assert_eq!(
        decreasing.validate(),
        Err(HistoryRetentionError::DecreasingSamplingInterval {
            tier: HistoryTier::Warm,
            previous_ms: 100,
            current_ms: 50
        })
    );
    let mut zero_samples = config();
    zero_samples.tiers[0].max_samples = 0;
    assert_eq!(
        zero_samples.validate(),
        Err(HistoryRetentionError::ZeroTierSampleCap(HistoryTier::Hot))
    );
    let mut zero_bytes = config();
    zero_bytes.tiers[0].max_bytes = 0;
    assert_eq!(
        zero_bytes.validate(),
        Err(HistoryRetentionError::ZeroTierByteCap(HistoryTier::Hot))
    );
    assert_eq!(
        compact_history_samples(&[], 0, HistoryCompactionAggregation::Maximum),
        Err(HistoryRetentionError::ZeroCompactionInterval)
    );
    assert_eq!(
        RetainedSample::observed(5, f64::NAN),
        Err(HistoryRetentionError::InvalidSampleValue { timestamp_ms: 5 })
    );
    let mut invalid_store = store_with(config());
    assert_eq!(
        invalid_store.ingest(RetainedSample {
            timestamp_ms: 5,
            value: Some(1.0),
            source_count: 0
        }),
        Err(HistoryRetentionError::InvalidSourceCount { timestamp_ms: 5 })
    );
    assert_eq!(
        HistoryRetentionStore::new(
            HistorySeriesKey::system(HistoryMetric::ApplicationCpuUsagePct),
            config()
        ),
        Err(HistoryRetentionError::InvalidSeriesKey)
    );
}

#[test]
fn serde_round_trips_store_query_plan_and_audit() {
    let mut store = store_with(config());
    for (timestamp, value) in [(100u64, Some(1.0)), (200, None), (1_500, Some(5.0))] {
        match value {
            Some(value) => store.ingest_observed(timestamp, value).expect("ingest"),
            None => store.ingest_gap(timestamp).expect("gap"),
        }
    }
    store
        .isolate_corrupt_segment(
            CorruptSegmentReport::new(9, 300, 400, CorruptSegmentReason::UnknownFormat, Some(64))
                .expect("report"),
        )
        .expect("isolate");
    store.maintain(10_000).expect("maintain");
    let json = serde_json::to_string(&store).expect("serialize store");
    let restored: HistoryRetentionStore = serde_json::from_str(&json).expect("deserialize store");
    assert_eq!(restored, store);

    let config = config();
    let config_json = serde_json::to_string(&config).expect("serialize config");
    assert_eq!(
        serde_json::from_str::<HistoryRetentionConfig>(&config_json).expect("config"),
        config
    );
    let query = store
        .query(
            HistoryTimeRange::new(0, 2_000).expect("range"),
            HistoryOrdering::Ascending,
        )
        .expect("query");
    let query_json = serde_json::to_string(&query).expect("serialize query");
    assert_eq!(
        serde_json::from_str::<HistoryRangeQuery>(&query_json).expect("query"),
        query
    );
    let plan = store.plan_maintenance(20_000).expect("plan");
    let plan_json = serde_json::to_string(&plan).expect("serialize plan");
    assert_eq!(
        serde_json::from_str::<HistoryMaintenancePlan>(&plan_json).expect("plan"),
        plan
    );
    let sample = RetainedSample::observed(12, 2.5).expect("sample");
    let sample_json = serde_json::to_string(&sample).expect("serialize sample");
    assert_eq!(
        serde_json::from_str::<RetainedSample>(&sample_json).expect("sample"),
        sample
    );
}

#[test]
fn maintenance_audit_is_bounded_and_keeps_newest_actions() {
    let c = HistoryRetentionConfig::new(
        tier(
            HistoryTier::Hot,
            10,
            1,
            10,
            RETAINED_SAMPLE_ENCODED_BYTES * 100,
            HistoryCompactionAggregation::Maximum,
        ),
        tier(
            HistoryTier::Warm,
            20,
            1,
            10,
            RETAINED_SAMPLE_ENCODED_BYTES * 100,
            HistoryCompactionAggregation::Maximum,
        ),
        tier(
            HistoryTier::Cold,
            30,
            1,
            10,
            RETAINED_SAMPLE_ENCODED_BYTES * 100,
            HistoryCompactionAggregation::Maximum,
        ),
    );
    let mut store = store_with(c);
    let base = 1_000_000u64;
    for index in 0..(MAX_MAINTENANCE_AUDIT_RECORDS as u64 + 5) {
        store.ingest_observed(index, 1.0).expect("ingest");
        let outcome = store.maintain(base + index).expect("maintain");
        assert_eq!(outcome.audit.len(), 1);
    }
    assert_eq!(store.audit().len(), MAX_MAINTENANCE_AUDIT_RECORDS);
    assert_eq!(
        store.audit().first().map(|record| record.at_ms),
        Some(base + 5)
    );
    assert_eq!(
        store.audit().last().map(|record| record.at_ms),
        Some(base + MAX_MAINTENANCE_AUDIT_RECORDS as u64 + 4)
    );
}
