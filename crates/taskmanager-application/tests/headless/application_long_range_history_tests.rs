//! Long-range history playback/query projection behavior tests (OPS-0909).

use super::*;
use taskforest_core::core::history::ApplicationHistoryIdentity;

const NOW: u64 = 10 * DAY_MS;
const BASE: u64 = 9 * DAY_MS;

fn seven_day_store() -> InMemoryLongRangeHistory {
    InMemoryLongRangeHistory::new(RetentionConfig::seven_days())
}

fn healthy_segment(store: &mut InMemoryLongRangeHistory, id: u64, from_ms: u64, to_ms: u64) {
    store
        .register_segment(RetainedSegment {
            id: SegmentId(id),
            range: TimeRange::new(from_ms, to_ms),
            integrity: SegmentIntegrity::Healthy,
        })
        .expect("healthy segment");
}

fn default_segment(store: &mut InMemoryLongRangeHistory) -> SegmentId {
    healthy_segment(store, 1, BASE - DAY_MS, NOW + DAY_MS);
    SegmentId(1)
}

fn process(pid: u32, start_token: u64) -> ResourceSubject {
    ResourceSubject::process(pid, start_token).expect("valid process identity")
}

fn app(launcher: &str) -> ResourceSubject {
    ResourceSubject::Application(
        ApplicationHistoryIdentity::verified_launcher(launcher).expect("valid application"),
    )
}

fn group(name: &str) -> ResourceSubject {
    ResourceSubject::application_group(name).expect("valid group")
}

fn append(
    store: &mut InMemoryLongRangeHistory,
    segment: SegmentId,
    subject: ResourceSubject,
    observed_at_ms: u64,
    cpu_usage_pct: Option<f64>,
    memory_bytes: Option<f64>,
) {
    store
        .append(HistoricalObservation {
            subject,
            segment,
            observed_at_ms,
            cpu_usage_pct,
            memory_bytes,
            process: None,
        })
        .expect("append observation");
}

fn append_details(
    store: &mut InMemoryLongRangeHistory,
    segment: SegmentId,
    subject: ResourceSubject,
    observed_at_ms: u64,
    cpu_usage_pct: Option<f64>,
    memory_bytes: Option<f64>,
    process: ProcessDetails,
) {
    store
        .append(HistoricalObservation {
            subject,
            segment,
            observed_at_ms,
            cpu_usage_pct,
            memory_bytes,
            process: Some(process),
        })
        .expect("append observation with details");
}

fn instant_query(metric: LongRangeMetric, at_ms: u64, limit: usize) -> AtInstantQuery {
    AtInstantQuery {
        at_ms,
        metric,
        limit,
        max_staleness_ms: 0,
        filter: SubjectFilter::default(),
        redaction: RedactionPolicy::RedactSensitive,
    }
}

fn range_query(range: TimeRange, metric: LongRangeMetric) -> RangeQuery {
    RangeQuery {
        range,
        metric,
        max_subjects: MAX_RANGE_SUBJECTS,
        max_points_per_subject: MAX_RANGE_POINTS_PER_SUBJECT,
        filter: SubjectFilter::default(),
        redaction: RedactionPolicy::RedactSensitive,
    }
}

fn aggregate_query(range: TimeRange, metric: LongRangeMetric, bucket_ms: u64) -> AggregateQuery {
    AggregateQuery {
        range,
        metric,
        bucket_ms,
        max_subjects: MAX_AGGREGATE_SUBJECTS,
        filter: SubjectFilter::default(),
        redaction: RedactionPolicy::RedactSensitive,
    }
}

#[test]
fn at_instant_top_n_by_cpu_and_memory_ranks_with_filters() {
    let mut store = seven_day_store();
    let segment = default_segment(&mut store);
    append(
        &mut store,
        segment,
        process(1, 1),
        BASE,
        Some(20.0),
        Some(100.0),
    );
    append(
        &mut store,
        segment,
        process(2, 2),
        BASE,
        Some(50.0),
        Some(300.0),
    );
    append(
        &mut store,
        segment,
        process(3, 3),
        BASE,
        Some(50.0),
        Some(200.0),
    );
    append(
        &mut store,
        segment,
        app("app.a"),
        BASE,
        Some(70.0),
        Some(150.0),
    );
    append(
        &mut store,
        segment,
        group("grp"),
        BASE,
        Some(10.0),
        Some(500.0),
    );

    let cpu = store
        .at_instant(&instant_query(LongRangeMetric::CpuUsagePct, BASE, 10), NOW)
        .expect("cpu query");
    assert!(cpu.is_historical());
    assert!(cpu.is_complete());
    assert_eq!(cpu.data.total_ranked, 5);
    let names = cpu
        .data
        .rows
        .iter()
        .map(|row| row.subject.stable_key())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        vec![
            app("app.a").stable_key(),
            process(2, 2).stable_key(),
            process(3, 3).stable_key(),
            process(1, 1).stable_key(),
            group("grp").stable_key(),
        ]
    );
    assert_eq!(cpu.data.rows[0].rank, 1);
    assert_eq!(cpu.data.rows[0].value, 70.0);

    let memory = store
        .at_instant(&instant_query(LongRangeMetric::MemoryBytes, BASE, 2), NOW)
        .expect("memory query");
    assert_eq!(memory.data.rows.len(), 2);
    assert_eq!(memory.data.total_ranked, 5);
    assert_eq!(memory.data.rows[0].subject, group("grp"));
    assert_eq!(memory.data.rows[1].subject, process(2, 2));
    assert!(memory.truncation.truncated);
    assert_eq!(memory.truncation.applied, 2);
    assert_eq!(memory.truncation.total_matches, 5);
}

#[test]
fn deterministic_ties_use_stable_identity_order() {
    let mut store = seven_day_store();
    let segment = default_segment(&mut store);
    append(&mut store, segment, process(2, 1), BASE, Some(5.0), None);
    append(&mut store, segment, process(1, 20), BASE, Some(5.0), None);
    append(&mut store, segment, process(1, 10), BASE, Some(5.0), None);
    append(&mut store, segment, group("g"), BASE, Some(5.0), None);
    append(&mut store, segment, app("z"), BASE, Some(5.0), None);
    append(&mut store, segment, app("a"), BASE, Some(5.0), None);

    let result = store
        .at_instant(&instant_query(LongRangeMetric::CpuUsagePct, BASE, 10), NOW)
        .expect("tie query");
    let keys = result
        .data
        .rows
        .iter()
        .map(|row| row.subject.stable_key())
        .collect::<Vec<_>>();
    let mut expected = vec![
        app("z"),
        app("a"),
        group("g"),
        process(1, 20),
        process(1, 10),
        process(2, 1),
    ];
    expected.sort();
    assert_eq!(
        keys,
        expected
            .into_iter()
            .map(|s| s.stable_key())
            .collect::<Vec<_>>()
    );
}

#[test]
fn range_query_preserves_gaps_and_bounds_points() {
    let mut store = seven_day_store();
    let segment = default_segment(&mut store);
    let from = BASE;
    let to = BASE + 3_000;
    append(
        &mut store,
        segment,
        process(1, 1),
        BASE + 100,
        Some(10.0),
        Some(100.0),
    );
    append(
        &mut store,
        segment,
        process(1, 1),
        BASE + 200,
        None,
        Some(110.0),
    );
    append(
        &mut store,
        segment,
        process(1, 1),
        BASE + 300,
        Some(30.0),
        Some(120.0),
    );
    append(
        &mut store,
        segment,
        process(2, 2),
        BASE + 100,
        Some(20.0),
        None,
    );
    append(
        &mut store,
        segment,
        process(2, 2),
        BASE + 300,
        Some(40.0),
        Some(200.0),
    );

    let result = store
        .range(
            &range_query(TimeRange::new(from, to), LongRangeMetric::CpuUsagePct),
            NOW,
        )
        .expect("range query");
    assert!(result.is_historical());
    assert!(result.is_complete());
    assert_eq!(result.data.series.len(), 2);
    assert_eq!(result.data.series[0].subject, process(2, 2));
    assert_eq!(result.data.series[1].subject, process(1, 1));

    let series = &result.data.series[1];
    assert_eq!(series.samples.len(), 3);
    assert_eq!(series.observed, 2);
    assert_eq!(series.gaps, 1);
    assert_eq!(series.samples[0].value, Some(10.0));
    assert_eq!(series.samples[1].value, None);
    assert!(series.samples[1].is_gap());
    assert_eq!(series.samples[2].value, Some(30.0));
    assert_eq!(series.first_observed_at_ms, Some(BASE + 100));
    assert_eq!(series.last_observed_at_ms, Some(BASE + 300));
    assert_eq!(series.peak_value, Some(30.0));

    let bounded = store
        .range(
            &RangeQuery {
                max_points_per_subject: 2,
                ..range_query(TimeRange::new(from, to), LongRangeMetric::CpuUsagePct)
            },
            NOW,
        )
        .expect("bounded range");
    assert!(bounded.data.points_truncated);
    let bounded_pid1 = bounded
        .data
        .series
        .iter()
        .find(|row| row.subject == process(1, 1))
        .expect("pid1 bounded");
    assert!(bounded_pid1.points_truncated);
    assert_eq!(bounded_pid1.samples.len(), 2);
    assert_eq!(bounded_pid1.samples[0].completed_at_ms, BASE + 200);
    assert_eq!(bounded_pid1.samples[1].completed_at_ms, BASE + 300);
    assert_eq!(bounded_pid1.observed, 2);
    assert_eq!(bounded_pid1.gaps, 1);
}

#[test]
fn pid_reuse_exit_and_restart_stay_distinct() {
    let mut store = seven_day_store();
    let segment = default_segment(&mut store);
    let old = process(42, 10);
    let restarted = process(42, 20);
    assert_ne!(old, restarted);
    assert_ne!(old.stable_key(), restarted.stable_key());

    append(
        &mut store,
        segment,
        old.clone(),
        BASE + 100,
        Some(80.0),
        Some(1_000.0),
    );
    let old_key = match &old {
        ResourceSubject::Process(key) => *key,
        _ => panic!("process subject"),
    };
    store
        .record_process_exit(old_key, BASE + 500)
        .expect("exit event");
    append(
        &mut store,
        segment,
        restarted.clone(),
        BASE + 1_000,
        Some(30.0),
        Some(500.0),
    );

    let range = store
        .range(
            &range_query(
                TimeRange::new(BASE, BASE + 2_000),
                LongRangeMetric::CpuUsagePct,
            ),
            NOW,
        )
        .expect("range");
    assert_eq!(range.data.series.len(), 2);
    let old_row = range
        .data
        .series
        .iter()
        .find(|row| row.subject == old)
        .expect("old process row");
    let new_row = range
        .data
        .series
        .iter()
        .find(|row| row.subject == restarted)
        .expect("restarted process row");
    assert_eq!(
        old_row.lifecycle,
        Some(ProcessLifecycleState::Exited { at_ms: BASE + 500 })
    );
    assert_eq!(new_row.lifecycle, Some(ProcessLifecycleState::Observed));
    assert_eq!(old_row.samples.len(), 1);
    assert_eq!(new_row.samples.len(), 1);
    assert_eq!(old_row.samples[0].completed_at_ms, BASE + 100);
    assert_eq!(new_row.samples[0].completed_at_ms, BASE + 1_000);
    assert_eq!(old_row.samples[0].value, Some(80.0));
    assert_eq!(new_row.samples[0].value, Some(30.0));

    let at_restart = store
        .at_instant(
            &AtInstantQuery {
                max_staleness_ms: 2_000,
                ..instant_query(LongRangeMetric::CpuUsagePct, BASE + 1_000, 10)
            },
            NOW,
        )
        .expect("instant at restart");
    assert_eq!(at_restart.data.rows.len(), 1);
    assert_eq!(at_restart.data.rows[0].subject, restarted);

    let before_exit = store
        .at_instant(
            &AtInstantQuery {
                max_staleness_ms: 500,
                ..instant_query(LongRangeMetric::CpuUsagePct, BASE + 300, 10)
            },
            NOW,
        )
        .expect("instant before exit");
    assert_eq!(before_exit.data.rows.len(), 1);
    assert_eq!(before_exit.data.rows[0].subject, old);
    assert_eq!(
        before_exit.data.rows[0].lifecycle,
        Some(ProcessLifecycleState::Observed)
    );
}

#[test]
fn live_observations_cannot_be_returned_as_historical() {
    let mut store = seven_day_store();
    let segment = default_segment(&mut store);
    let live = LiveObservation {
        subject: process(7, 70),
        observed_at_ms: BASE + 100,
        cpu_usage_pct: Some(99.0),
        memory_bytes: Some(4096.0),
        process: None,
    };
    assert_eq!(live.provenance(), QueryProvenance::Live);
    let live_provenance = live.provenance();

    let before = store
        .at_instant(
            &instant_query(LongRangeMetric::CpuUsagePct, BASE + 100, 10),
            NOW,
        )
        .expect("instant before archive");
    assert!(before.data.rows.is_empty());
    assert_eq!(before.provenance, QueryProvenance::RetainedHistory);
    assert_ne!(before.provenance, live_provenance);
    assert!(before.is_historical());
    assert!(!before.is_complete());
    assert!(
        before
            .missing_reasons
            .contains(&MissingReason::NoObservationsInRange)
    );

    let range_before = store
        .range(
            &range_query(
                TimeRange::new(BASE, BASE + 1_000),
                LongRangeMetric::CpuUsagePct,
            ),
            NOW,
        )
        .expect("range before archive");
    assert!(range_before.data.series.is_empty());
    assert!(range_before.partial);

    store.archive_live(live, segment).expect("explicit archive");
    let after = store
        .at_instant(
            &instant_query(LongRangeMetric::CpuUsagePct, BASE + 100, 10),
            NOW,
        )
        .expect("instant after archive");
    assert_eq!(after.data.rows.len(), 1);
    assert_eq!(after.data.rows[0].value, 99.0);
    assert_eq!(after.provenance, QueryProvenance::RetainedHistory);
    assert!(after.is_complete());
    let archived = HistoricalObservation {
        subject: process(7, 70),
        segment,
        observed_at_ms: BASE + 200,
        cpu_usage_pct: Some(1.0),
        memory_bytes: None,
        process: None,
    };
    assert_eq!(archived.provenance(), QueryProvenance::RetainedHistory);
}

#[test]
fn bounded_top_n_and_range_subject_truncation_report_limits() {
    let mut store = seven_day_store();
    let segment = default_segment(&mut store);
    let total = MAX_TOP_N_ROWS + 5;
    for index in 0..total {
        let pid = u32::try_from(index + 1).expect("pid");
        let value = f64::from(u32::try_from(index + 1).expect("value"));
        append(
            &mut store,
            segment,
            process(pid, 1),
            BASE,
            Some(value),
            Some(value * 10.0),
        );
    }

    let top = store
        .at_instant(
            &instant_query(LongRangeMetric::CpuUsagePct, BASE, MAX_TOP_N_ROWS + 50),
            NOW,
        )
        .expect("bounded top");
    assert_eq!(top.data.rows.len(), MAX_TOP_N_ROWS);
    assert_eq!(top.data.total_ranked, total);
    assert_eq!(top.truncation.requested, MAX_TOP_N_ROWS + 50);
    assert_eq!(top.truncation.applied, MAX_TOP_N_ROWS);
    assert_eq!(top.truncation.total_matches, total);
    assert!(top.truncation.truncated);
    assert_eq!(
        top.data.rows[0].value,
        f64::from(u32::try_from(total).expect("total"))
    );

    let limited = store
        .range(
            &RangeQuery {
                max_subjects: 3,
                ..range_query(
                    TimeRange::new(BASE, BASE + 1_000),
                    LongRangeMetric::CpuUsagePct,
                )
            },
            NOW,
        )
        .expect("limited range");
    assert_eq!(limited.data.series.len(), 3);
    assert_eq!(limited.data.total_subjects, total);
    assert_eq!(limited.truncation.applied, 3);
    assert_eq!(limited.truncation.total_matches, total);
    assert!(limited.truncation.truncated);

    let clamped = store
        .range(
            &RangeQuery {
                max_subjects: 10_000,
                ..range_query(
                    TimeRange::new(BASE, BASE + 1_000),
                    LongRangeMetric::CpuUsagePct,
                )
            },
            NOW,
        )
        .expect("clamped range");
    assert_eq!(clamped.truncation.applied, MAX_RANGE_SUBJECTS);
    assert!(clamped.truncation.truncated);
    assert_eq!(clamped.data.series.len(), total);
}

#[test]
fn aggregation_preserves_empty_and_gap_buckets() {
    let mut store = seven_day_store();
    let segment = default_segment(&mut store);
    let subject = process(1, 1);
    append(
        &mut store,
        segment,
        subject.clone(),
        BASE + 100,
        Some(10.0),
        None,
    );
    append(
        &mut store,
        segment,
        subject.clone(),
        BASE + 200,
        Some(30.0),
        None,
    );
    append(
        &mut store,
        segment,
        subject.clone(),
        BASE + 1_500,
        None,
        None,
    );
    append(
        &mut store,
        segment,
        subject.clone(),
        BASE + 2_500,
        Some(50.0),
        None,
    );

    let result = store
        .aggregate(
            &aggregate_query(
                TimeRange::new(BASE, BASE + 4_000),
                LongRangeMetric::CpuUsagePct,
                1_000,
            ),
            NOW,
        )
        .expect("aggregate");
    assert!(result.is_historical());
    assert!(result.is_complete());
    assert_eq!(result.data.series.len(), 1);
    let buckets = &result.data.series[0].buckets;
    assert_eq!(buckets.len(), 4);
    assert_eq!(buckets[0].range, TimeRange::new(BASE, BASE + 1_000));
    assert_eq!(
        buckets[0].value,
        Some(IntervalAggregate {
            min: 10.0,
            max: 30.0,
            mean: 20.0,
            count: 2,
        })
    );
    assert_eq!(buckets[0].observed_samples, 2);
    assert_eq!(buckets[0].gap_samples, 0);
    assert_eq!(buckets[1].value, None);
    assert_eq!(buckets[1].observed_samples, 0);
    assert_eq!(buckets[1].gap_samples, 1);
    assert_eq!(
        buckets[2].value,
        Some(IntervalAggregate {
            min: 50.0,
            max: 50.0,
            mean: 50.0,
            count: 1,
        })
    );
    assert_eq!(buckets[3].value, None);
    assert_eq!(buckets[3].observed_samples, 0);
    assert_eq!(buckets[3].gap_samples, 0);

    assert_eq!(
        store.aggregate(
            &aggregate_query(
                TimeRange::new(BASE, BASE + 1_000),
                LongRangeMetric::CpuUsagePct,
                0,
            ),
            NOW,
        ),
        Err(QueryError::InvalidBucket)
    );
    let too_many = store
        .aggregate(
            &aggregate_query(
                TimeRange::new(NOW - 7 * DAY_MS, NOW),
                LongRangeMetric::CpuUsagePct,
                1,
            ),
            NOW,
        )
        .expect_err("bucket budget");
    assert!(matches!(too_many, QueryError::TooManyBuckets { .. }));
}

#[test]
fn redaction_removes_sensitive_process_fields_and_flags_results() {
    let mut store = seven_day_store();
    let segment = default_segment(&mut store);
    let subject = process(5, 50);
    append_details(
        &mut store,
        segment,
        subject.clone(),
        BASE,
        Some(42.0),
        Some(1024.0),
        ProcessDetails::new("secret-app").with_sensitive(
            "--token=abc",
            "alice",
            "/home/<user>/secret-app",
        ),
    );

    let include = AtInstantQuery {
        redaction: RedactionPolicy::IncludeSensitive,
        ..instant_query(LongRangeMetric::CpuUsagePct, BASE, 10)
    };
    let included = store.at_instant(&include, NOW).expect("include query");
    let included_process = included.data.rows[0].process.as_ref().expect("details");
    assert_eq!(included_process.cmdline.as_deref(), Some("--token=abc"));
    assert_eq!(included_process.user.as_deref(), Some("alice"));
    assert_eq!(
        included_process.executable_path.as_deref(),
        Some("/home/<user>/secret-app")
    );
    assert!(!included_process.redacted);
    assert_eq!(included.redaction, RedactionPolicy::IncludeSensitive);

    let redacted = store
        .at_instant(&instant_query(LongRangeMetric::CpuUsagePct, BASE, 10), NOW)
        .expect("redacted query");
    let redacted_process = redacted.data.rows[0].process.as_ref().expect("details");
    assert_eq!(redacted_process.name, "secret-app");
    assert_eq!(redacted_process.cmdline, None);
    assert_eq!(redacted_process.user, None);
    assert_eq!(redacted_process.executable_path, None);
    assert!(redacted_process.redacted);
    assert_eq!(redacted.redaction, RedactionPolicy::RedactSensitive);
}

#[test]
fn missing_and_corrupt_segments_are_typed_gaps() {
    let mut store = seven_day_store();
    let healthy = SegmentId(1);
    let missing = SegmentId(2);
    let corrupt = SegmentId(3);
    store
        .register_segment(RetainedSegment {
            id: healthy,
            range: TimeRange::new(BASE, BASE + 1_000),
            integrity: SegmentIntegrity::Healthy,
        })
        .expect("healthy");
    store
        .register_segment(RetainedSegment {
            id: missing,
            range: TimeRange::new(BASE + 1_000, BASE + 2_000),
            integrity: SegmentIntegrity::Missing,
        })
        .expect("missing");
    store
        .register_segment(RetainedSegment {
            id: corrupt,
            range: TimeRange::new(BASE + 2_000, BASE + 3_000),
            integrity: SegmentIntegrity::Healthy,
        })
        .expect("corrupt candidate");
    append(
        &mut store,
        healthy,
        process(1, 1),
        BASE + 100,
        Some(10.0),
        None,
    );
    append(
        &mut store,
        corrupt,
        process(2, 2),
        BASE + 2_100,
        Some(20.0),
        None,
    );
    assert_eq!(
        store.append(HistoricalObservation {
            subject: process(3, 3),
            segment: missing,
            observed_at_ms: BASE + 1_100,
            cpu_usage_pct: Some(1.0),
            memory_bytes: None,
            process: None,
        }),
        Err(StoreError::SegmentUnavailable(missing))
    );
    store
        .set_segment_integrity(
            corrupt,
            SegmentIntegrity::Corrupt {
                reason: "bad jsonl record".to_owned(),
            },
        )
        .expect("mark corrupt");
    assert_eq!(
        store.append(HistoricalObservation {
            subject: process(4, 4),
            segment: corrupt,
            observed_at_ms: BASE + 2_200,
            cpu_usage_pct: Some(2.0),
            memory_bytes: None,
            process: None,
        }),
        Err(StoreError::SegmentUnavailable(corrupt))
    );

    let range = store
        .range(
            &range_query(
                TimeRange::new(BASE, BASE + 3_000),
                LongRangeMetric::CpuUsagePct,
            ),
            NOW,
        )
        .expect("gapped range");
    assert!(range.partial);
    assert!(!range.coverage.is_complete());
    assert_eq!(
        range.coverage.covered,
        vec![TimeRange::new(BASE, BASE + 1_000)]
    );
    assert_eq!(
        range.coverage.gaps,
        vec![
            QueryGap {
                range: TimeRange::new(BASE + 1_000, BASE + 2_000),
                reason: MissingReason::MissingSegment {
                    segment_id: missing,
                },
            },
            QueryGap {
                range: TimeRange::new(BASE + 2_000, BASE + 3_000),
                reason: MissingReason::CorruptSegment {
                    segment_id: corrupt,
                },
            },
        ]
    );
    assert_eq!(
        range.missing_reasons,
        vec![
            MissingReason::MissingSegment {
                segment_id: missing,
            },
            MissingReason::CorruptSegment {
                segment_id: corrupt,
            },
        ]
    );
    assert_eq!(range.missing_reasons[0].stable_code(), "missing_segment");
    assert_eq!(range.missing_reasons[1].stable_code(), "corrupt_segment");
    assert_eq!(range.data.series.len(), 1);
    assert_eq!(range.data.series[0].subject, process(1, 1));

    let instant = store
        .at_instant(
            &instant_query(LongRangeMetric::CpuUsagePct, BASE + 2_500, 10),
            NOW,
        )
        .expect("corrupt instant");
    assert!(instant.partial);
    assert!(instant.data.rows.is_empty());
    assert_eq!(
        instant.missing_reasons,
        vec![MissingReason::CorruptSegment {
            segment_id: corrupt,
        }]
    );
}

#[test]
fn retention_validates_7_to_30_day_bounds_and_checks_queries() {
    assert_eq!(
        RetentionConfig::new(6),
        Err(RetentionError::BelowMinimum { days: 6 })
    );
    assert_eq!(
        RetentionConfig::new(31),
        Err(RetentionError::AboveMaximum { days: 31 })
    );
    assert_eq!(
        RetentionError::BelowMinimum { days: 6 }.stable_code(),
        "below_minimum"
    );
    assert_eq!(
        RetentionError::AboveMaximum { days: 31 }.stable_code(),
        "above_maximum"
    );
    let seven = RetentionConfig::new(7).expect("7 days");
    let thirty = RetentionConfig::new(30).expect("30 days");
    assert_eq!(seven, RetentionConfig::seven_days());
    assert_eq!(thirty, RetentionConfig::thirty_days());
    assert_eq!(seven.window_ms(), 7 * DAY_MS);
    assert_eq!(thirty.window_ms(), 30 * DAY_MS);
    let window = seven.resolve_window(NOW);
    assert_eq!(window.floor_ms, NOW - 7 * DAY_MS);
    assert_eq!(window.ceiling_ms, NOW);
    assert_eq!(window.window_ms, 7 * DAY_MS);

    let mut store = seven_day_store();
    healthy_segment(&mut store, 1, 0, NOW + DAY_MS);
    assert_eq!(
        store.range(
            &range_query(
                TimeRange::new(DAY_MS, 2 * DAY_MS),
                LongRangeMetric::CpuUsagePct,
            ),
            NOW,
        ),
        Err(QueryError::RetentionUnavailable(
            RetentionUnavailable::RangeOutsideRetention {
                requested_from_ms: DAY_MS,
                retention_floor_ms: NOW - 7 * DAY_MS,
            }
        ))
    );
    assert_eq!(
        store
            .range(
                &range_query(TimeRange::new(0, 8 * DAY_MS), LongRangeMetric::CpuUsagePct,),
                NOW,
            )
            .expect_err("exceeds retention")
            .stable_code(),
        "range_exceeds_retention"
    );
    assert_eq!(
        store.at_instant(
            &instant_query(LongRangeMetric::CpuUsagePct, DAY_MS, 10),
            NOW
        ),
        Err(QueryError::RetentionUnavailable(
            RetentionUnavailable::InstantOutsideRetention {
                at_ms: DAY_MS,
                retention_floor_ms: NOW - 7 * DAY_MS,
            }
        ))
    );
    assert_eq!(
        store
            .range(
                &range_query(TimeRange::new(NOW, NOW), LongRangeMetric::CpuUsagePct,),
                NOW,
            )
            .expect_err("invalid range"),
        QueryError::InvalidRange
    );
    assert_eq!(
        store.at_instant(&instant_query(LongRangeMetric::CpuUsagePct, NOW, 0), NOW),
        Err(QueryError::InvalidLimit)
    );

    let mut thirty_day_store = InMemoryLongRangeHistory::new(thirty);
    healthy_segment(&mut thirty_day_store, 1, 0, 31 * DAY_MS);
    append(
        &mut thirty_day_store,
        SegmentId(1),
        process(9, 9),
        DAY_MS + 100,
        Some(12.0),
        None,
    );
    let old = thirty_day_store
        .range(
            &range_query(
                TimeRange::new(DAY_MS, 2 * DAY_MS),
                LongRangeMetric::CpuUsagePct,
            ),
            30 * DAY_MS,
        )
        .expect("30 day retention allows old range");
    assert_eq!(old.data.series.len(), 1);
    assert_eq!(old.data.series[0].subject, process(9, 9));
}

#[test]
fn store_rejects_invalid_and_duplicate_inputs_typed() {
    let mut store = seven_day_store();
    let segment = default_segment(&mut store);
    assert_eq!(
        store.register_segment(RetainedSegment {
            id: segment,
            range: TimeRange::new(BASE, BASE + 10),
            integrity: SegmentIntegrity::Healthy,
        }),
        Err(StoreError::DuplicateSegment(segment))
    );
    assert_eq!(
        store.register_segment(RetainedSegment {
            id: SegmentId(9),
            range: TimeRange::new(BASE + 10, BASE + 20),
            integrity: SegmentIntegrity::Healthy,
        }),
        Err(StoreError::OverlappingSegment(SegmentId(9)))
    );
    assert_eq!(
        store.append(HistoricalObservation {
            subject: process(1, 1),
            segment: SegmentId(99),
            observed_at_ms: BASE,
            cpu_usage_pct: Some(1.0),
            memory_bytes: None,
            process: None,
        }),
        Err(StoreError::UnknownSegment(SegmentId(99)))
    );
    assert_eq!(
        store.append(HistoricalObservation {
            subject: process(1, 1),
            segment,
            observed_at_ms: 0,
            cpu_usage_pct: Some(1.0),
            memory_bytes: None,
            process: None,
        }),
        Err(StoreError::InvalidTimestamp)
    );
    assert_eq!(
        store.append(HistoricalObservation {
            subject: process(1, 1),
            segment,
            observed_at_ms: BASE,
            cpu_usage_pct: Some(f64::NAN),
            memory_bytes: None,
            process: None,
        }),
        Err(StoreError::InvalidValue)
    );
    assert_eq!(
        store.append(HistoricalObservation {
            subject: ResourceSubject::ApplicationGroup(String::new()),
            segment,
            observed_at_ms: BASE,
            cpu_usage_pct: Some(1.0),
            memory_bytes: None,
            process: None,
        }),
        Err(StoreError::InvalidSubject)
    );
    let observation = HistoricalObservation {
        subject: process(1, 1),
        segment,
        observed_at_ms: BASE,
        cpu_usage_pct: Some(1.0),
        memory_bytes: None,
        process: None,
    };
    store.append(observation.clone()).expect("first append");
    assert_eq!(
        store.append(observation),
        Err(StoreError::DuplicateObservation {
            subject: process(1, 1),
            observed_at_ms: BASE,
        })
    );
    assert_eq!(
        store.record_process_exit(
            match process(1, 1) {
                ResourceSubject::Process(key) => key,
                _ => panic!("process"),
            },
            0,
        ),
        Err(StoreError::InvalidTimestamp)
    );
}
