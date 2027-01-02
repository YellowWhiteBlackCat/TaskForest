//! Behavior tests for the resource-leak heuristic vocabulary and bounded tracker.

use super::*;
use crate::core::process::ProcessLiveKey;

fn key(pid: u32, start_token: u64) -> ProcessLiveKey {
    ProcessLiveKey::new(pid, start_token).expect("fixture process identity")
}

fn threshold_with(
    min_net_growth: u64,
    min_slope_per_second: f64,
    min_rising_interval_ratio: f64,
    step_noise_floor: u64,
    max_drawdown: u64,
) -> ResourceLeakThreshold {
    ResourceLeakThreshold {
        min_net_growth,
        min_slope_per_second,
        min_rising_interval_ratio,
        step_noise_floor,
        max_drawdown,
    }
}

fn threshold() -> ResourceLeakThreshold {
    threshold_with(10, 0.1, 0.75, 1, 0)
}

fn uniform_thresholds(threshold: ResourceLeakThreshold) -> ResourceLeakThresholds {
    let mut thresholds = ResourceLeakThresholds::default();
    for kind in LeakResourceKind::ALL {
        thresholds.set(kind, threshold);
    }
    thresholds
}

fn test_config() -> LeakHeuristicConfig {
    LeakHeuristicConfig {
        min_samples: 5,
        min_span_ms: 4_000,
        max_sample_gap_ms: 10_000,
        max_samples_per_series: 16,
        max_tracked_processes: 8,
        max_findings: 16,
        thresholds: uniform_thresholds(threshold()),
    }
}

fn push_values(
    tracker: &mut ResourceLeakTracker,
    id: ProcessLiveKey,
    kind: LeakResourceKind,
    start_ms: u64,
    step_ms: u64,
    values: &[u64],
) {
    for (index, value) in values.iter().enumerate() {
        let at = start_ms + index as u64 * step_ms;
        tracker.observe(ProcessResourceSample::new(id, kind, at, Some(*value)));
    }
}

fn push_samples(
    tracker: &mut ResourceLeakTracker,
    id: ProcessLiveKey,
    kind: LeakResourceKind,
    samples: &[(u64, Option<u64>)],
) {
    for (at, value) in samples {
        tracker.observe(ProcessResourceSample::new(id, kind, *at, *value));
    }
}

fn is_suspected(assessment: &LeakSeriesAssessment) -> bool {
    matches!(&assessment.outcome, LeakOutcome::SuspectedLeak(_))
}

fn finding(assessment: &LeakSeriesAssessment) -> &ResourceLeakFinding {
    match &assessment.outcome {
        LeakOutcome::SuspectedLeak(finding) => finding,
        _ => panic!("expected suspected leak"),
    }
}

fn not_leaking_reason(assessment: &LeakSeriesAssessment) -> LeakNotLeakingReason {
    match &assessment.outcome {
        LeakOutcome::NotLeaking { reason, .. } => *reason,
        _ => panic!("expected not leaking"),
    }
}

fn not_leaking_evidence(assessment: &LeakSeriesAssessment) -> &LeakEvidence {
    match &assessment.outcome {
        LeakOutcome::NotLeaking { evidence, .. } => evidence,
        _ => panic!("expected not leaking"),
    }
}

fn insufficient_data(assessment: &LeakSeriesAssessment) -> &LeakInsufficientData {
    match &assessment.outcome {
        LeakOutcome::InsufficientData(data) => data,
        _ => panic!("expected insufficient data"),
    }
}

#[test]
fn sustained_monotonic_memory_growth_is_flagged_with_explainable_evidence() {
    let mut tracker = ResourceLeakTracker::new(test_config());
    let id = key(42, 100);
    push_values(
        &mut tracker,
        id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 120, 140, 160, 180],
    );
    let report = tracker.evaluate();
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.total_finding_count, 1);
    assert_eq!(report.truncated_finding_count, 0);
    let finding = &report.findings[0];
    assert_eq!(finding.identity, id);
    assert_eq!(finding.kind, LeakResourceKind::MemoryBytes);
    assert_eq!(finding.caveat, LeakCaveat::GcOrCacheRetention);
    assert_eq!(finding.confidence, LeakConfidenceLevel::Medium);
    let evidence = &finding.evidence;
    assert_eq!(evidence.sample_count, 5);
    assert_eq!(evidence.span_ms, 4_000);
    assert_eq!(evidence.first_observed_at_ms, 0);
    assert_eq!(evidence.first_value, 100);
    assert_eq!(evidence.last_value, 180);
    assert_eq!(evidence.net_growth, 80);
    assert_eq!(evidence.trend, LeakTrend::Rising);
    assert_eq!(evidence.slope_per_second, 20.0);
    assert_eq!(evidence.rising_intervals, 4);
    assert_eq!(evidence.max_drawdown, 0);
    assert_eq!(evidence.required_samples, 5);
    assert_eq!(evidence.required_span_ms, 4_000);
    assert_eq!(evidence.threshold, threshold());
}

#[test]
fn confidence_tiers_explain_predicate_margins() {
    let mut config = test_config();
    config.min_samples = 3;
    config.min_span_ms = 1_000;
    config.max_sample_gap_ms = 2_000;
    let mut tracker = ResourceLeakTracker::new(config);
    let low_id = key(1, 1);
    push_values(
        &mut tracker,
        low_id,
        LeakResourceKind::MemoryBytes,
        0,
        500,
        &[100, 105, 110],
    );
    let medium_id = key(2, 1);
    push_values(
        &mut tracker,
        medium_id,
        LeakResourceKind::MemoryBytes,
        0,
        500,
        &[100, 112, 126],
    );
    let high_id = key(3, 1);
    push_values(
        &mut tracker,
        high_id,
        LeakResourceKind::MemoryBytes,
        0,
        400,
        &[100, 110, 120, 130, 140, 150],
    );
    let report = tracker.evaluate();
    assert_eq!(report.findings.len(), 3);
    assert_eq!(
        report
            .findings
            .iter()
            .map(|item| item.confidence)
            .collect::<Vec<_>>(),
        vec![
            LeakConfidenceLevel::High,
            LeakConfidenceLevel::Medium,
            LeakConfidenceLevel::Low
        ]
    );
    assert_eq!(report.findings[0].identity, high_id);
    assert_eq!(report.findings[1].identity, medium_id);
    assert_eq!(report.findings[2].identity, low_id);
    assert_eq!(report.findings[2].evidence.net_growth, 10);
}

#[test]
fn plateau_decline_and_oscillation_are_not_leaks() {
    let mut tracker = ResourceLeakTracker::new(test_config());
    let plateau_id = key(10, 1);
    push_values(
        &mut tracker,
        plateau_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 100, 100, 100, 100],
    );
    let plateau = tracker
        .assess_series(plateau_id, LeakResourceKind::MemoryBytes)
        .expect("plateau series");
    assert_eq!(not_leaking_reason(&plateau), LeakNotLeakingReason::Plateau);
    let decline_id = key(11, 1);
    push_values(
        &mut tracker,
        decline_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[180, 160, 140, 120, 100],
    );
    let decline = tracker
        .assess_series(decline_id, LeakResourceKind::MemoryBytes)
        .expect("decline series");
    assert_eq!(not_leaking_reason(&decline), LeakNotLeakingReason::Decline);
    let oscillation_id = key(12, 1);
    push_values(
        &mut tracker,
        oscillation_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 150, 120, 170, 140],
    );
    let oscillation = tracker
        .assess_series(oscillation_id, LeakResourceKind::MemoryBytes)
        .expect("oscillation series");
    assert_eq!(
        not_leaking_reason(&oscillation),
        LeakNotLeakingReason::DrawdownExceeded
    );
    assert_eq!(not_leaking_evidence(&oscillation).max_drawdown, 30);
    assert!(tracker.evaluate().findings.is_empty());
}

#[test]
fn gc_drop_prevents_false_leak() {
    let mut tracker = ResourceLeakTracker::new(test_config());
    let dropped_id = key(20, 1);
    push_values(
        &mut tracker,
        dropped_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[220, 260, 300, 340, 100],
    );
    let dropped = tracker
        .assess_series(dropped_id, LeakResourceKind::MemoryBytes)
        .expect("dropped series");
    assert_eq!(not_leaking_reason(&dropped), LeakNotLeakingReason::Decline);
    let reclaim_id = key(21, 1);
    push_values(
        &mut tracker,
        reclaim_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 140, 180, 220, 120, 160],
    );
    let reclaim = tracker
        .assess_series(reclaim_id, LeakResourceKind::MemoryBytes)
        .expect("reclaim series");
    assert_eq!(
        not_leaking_reason(&reclaim),
        LeakNotLeakingReason::DrawdownExceeded
    );
    assert!(tracker.evaluate().findings.is_empty());
}

#[test]
fn new_start_identity_resets_old_pid_history() {
    let mut tracker = ResourceLeakTracker::new(test_config());
    let old = key(77, 100);
    push_values(
        &mut tracker,
        old,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 120, 140, 160, 180],
    );
    assert_eq!(tracker.evaluate().findings.len(), 1);
    let restarted = key(77, 200);
    tracker.observe(ProcessResourceSample::new(
        restarted,
        LeakResourceKind::MemoryBytes,
        10_000,
        Some(10),
    ));
    assert_eq!(tracker.sample_count(old, LeakResourceKind::MemoryBytes), 0);
    assert_eq!(
        tracker.sample_count(restarted, LeakResourceKind::MemoryBytes),
        1
    );
    assert!(tracker.evaluate().findings.is_empty());
    let restarted_assessment = tracker
        .assess_series(restarted, LeakResourceKind::MemoryBytes)
        .expect("restarted series");
    let data = insufficient_data(&restarted_assessment);
    assert_eq!(data.reason, LeakInsufficientReason::InsufficientSamples);
    assert_eq!(data.observed_samples, 1);
    push_values(
        &mut tracker,
        restarted,
        LeakResourceKind::MemoryBytes,
        11_000,
        1_000,
        &[20, 30, 40, 50],
    );
    let report = tracker.evaluate();
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings[0].identity, restarted);
    assert_eq!(report.findings[0].evidence.first_value, 10);
    assert_eq!(report.findings[0].evidence.last_value, 50);
    assert_eq!(report.findings[0].evidence.sample_count, 5);
}

#[test]
fn explicit_gap_blocks_cross_gap_leak_claim() {
    let mut tracker = ResourceLeakTracker::new(test_config());
    let id = key(60, 1);
    push_samples(
        &mut tracker,
        id,
        LeakResourceKind::MemoryBytes,
        &[
            (0, Some(100)),
            (1_000, Some(120)),
            (2_000, Some(140)),
            (3_000, Some(160)),
            (4_000, None),
            (5_000, Some(180)),
            (6_000, Some(200)),
        ],
    );
    let assessment = tracker
        .assess_series(id, LeakResourceKind::MemoryBytes)
        .expect("gapped series");
    assert!(!is_suspected(&assessment));
    let data = insufficient_data(&assessment);
    assert_eq!(data.reason, LeakInsufficientReason::GapInterrupted);
    assert_eq!(data.observed_samples, 6);
    assert_eq!(data.contiguous_samples, 2);
    assert_eq!(data.required_samples, 5);
    assert_eq!(data.observed_span_ms, 1_000);
    assert_eq!(data.required_span_ms, 4_000);
    assert_eq!(data.explicit_gap_count, 1);
    assert_eq!(data.time_gap_count, 0);
    assert!(tracker.evaluate().findings.is_empty());
}

#[test]
fn trailing_gap_blocks_leak_and_missing_value_is_never_zero() {
    let mut tracker = ResourceLeakTracker::new(test_config());
    let id = key(61, 1);
    push_samples(
        &mut tracker,
        id,
        LeakResourceKind::MemoryBytes,
        &[
            (0, Some(100)),
            (1_000, Some(120)),
            (2_000, Some(140)),
            (3_000, Some(160)),
            (4_000, Some(180)),
            (5_000, None),
        ],
    );
    let assessment = tracker
        .assess_series(id, LeakResourceKind::MemoryBytes)
        .expect("trailing gap series");
    let data = insufficient_data(&assessment);
    assert_eq!(data.reason, LeakInsufficientReason::GapInterrupted);
    assert_eq!(data.observed_samples, 5);
    assert_eq!(data.contiguous_samples, 0);
    assert_eq!(data.explicit_gap_count, 1);
    assert!(tracker.evaluate().findings.is_empty());
    let zero_id = key(62, 1);
    push_values(
        &mut tracker,
        zero_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[0, 0, 0, 0, 0],
    );
    let zero = tracker
        .assess_series(zero_id, LeakResourceKind::MemoryBytes)
        .expect("zero series");
    assert_eq!(not_leaking_reason(&zero), LeakNotLeakingReason::Plateau);
}

#[test]
fn time_gap_breaks_contiguous_trend() {
    let mut config = test_config();
    config.max_sample_gap_ms = 2_500;
    let mut tracker = ResourceLeakTracker::new(config);
    let id = key(63, 1);
    push_samples(
        &mut tracker,
        id,
        LeakResourceKind::MemoryBytes,
        &[
            (0, Some(100)),
            (1_000, Some(120)),
            (2_000, Some(140)),
            (10_000, Some(180)),
            (11_000, Some(200)),
            (12_000, Some(220)),
        ],
    );
    let assessment = tracker
        .assess_series(id, LeakResourceKind::MemoryBytes)
        .expect("time-gap series");
    let data = insufficient_data(&assessment);
    assert_eq!(data.reason, LeakInsufficientReason::GapInterrupted);
    assert_eq!(data.observed_samples, 6);
    assert_eq!(data.contiguous_samples, 3);
    assert_eq!(data.time_gap_count, 1);
    assert_eq!(data.explicit_gap_count, 0);
    assert_eq!(data.observed_span_ms, 2_000);
    assert!(tracker.evaluate().findings.is_empty());
}

#[test]
fn post_gap_sustained_growth_quantifies_gap_in_evidence() {
    let mut tracker = ResourceLeakTracker::new(test_config());
    let id = key(64, 1);
    push_samples(
        &mut tracker,
        id,
        LeakResourceKind::MemoryBytes,
        &[
            (0, Some(200)),
            (1_000, Some(220)),
            (2_000, Some(240)),
            (3_000, Some(260)),
            (4_000, None),
            (5_000, Some(100)),
            (6_000, Some(120)),
            (7_000, Some(140)),
            (8_000, Some(160)),
            (9_000, Some(180)),
        ],
    );
    let report = tracker.evaluate();
    assert_eq!(report.findings.len(), 1);
    let finding = &report.findings[0];
    assert_eq!(finding.evidence.explicit_gap_count, 1);
    assert_eq!(finding.evidence.sample_count, 5);
    assert_eq!(finding.evidence.first_observed_at_ms, 5_000);
    assert_eq!(finding.evidence.first_value, 100);
    assert_eq!(finding.evidence.last_value, 180);
    assert_eq!(finding.confidence, LeakConfidenceLevel::Low);
}

#[test]
fn insufficient_samples_span_and_gaps_return_typed_reasons() {
    let mut config = test_config();
    config.min_samples = 1;
    assert_eq!(config.clamped().min_samples, LEAK_MIN_REQUIRED_SAMPLES);
    let id = key(80, 1);
    let empty = classify_resource_series(id, LeakResourceKind::MemoryBytes, &[], &config);
    let empty_data = insufficient_data(&empty);
    assert_eq!(empty_data.reason, LeakInsufficientReason::NoMeasuredSamples);
    assert_eq!(empty_data.observed_samples, 0);
    assert_eq!(empty_data.contiguous_samples, 0);
    let mut tracker = ResourceLeakTracker::new(config);
    push_values(
        &mut tracker,
        id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 120],
    );
    let two_samples = tracker
        .assess_series(id, LeakResourceKind::MemoryBytes)
        .expect("two-sample series");
    let two_data = insufficient_data(&two_samples);
    assert_eq!(two_data.reason, LeakInsufficientReason::InsufficientSamples);
    assert_eq!(two_data.observed_samples, 2);
    assert_eq!(two_data.required_samples, LEAK_MIN_REQUIRED_SAMPLES);
    let gap_id = key(81, 1);
    push_samples(
        &mut tracker,
        gap_id,
        LeakResourceKind::MemoryBytes,
        &[(0, None), (1_000, None)],
    );
    let gap_assessment = tracker
        .assess_series(gap_id, LeakResourceKind::MemoryBytes)
        .expect("gap-only series");
    let gap_data = insufficient_data(&gap_assessment);
    assert_eq!(gap_data.reason, LeakInsufficientReason::NoMeasuredSamples);
    assert_eq!(gap_data.observed_samples, 0);
    assert_eq!(gap_data.explicit_gap_count, 2);
    let span_id = key(82, 1);
    push_values(
        &mut tracker,
        span_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 120, 140],
    );
    let span_assessment = tracker
        .assess_series(span_id, LeakResourceKind::MemoryBytes)
        .expect("span series");
    let span_data = insufficient_data(&span_assessment);
    assert_eq!(span_data.reason, LeakInsufficientReason::InsufficientSpan);
    assert_eq!(span_data.observed_span_ms, 2_000);
    assert_eq!(span_data.required_span_ms, 4_000);
    assert_eq!(span_data.observed_samples, 3);
    assert_eq!(span_data.contiguous_samples, 3);
    assert!(tracker.evaluate().findings.is_empty());
}

#[test]
fn threshold_and_drawdown_boundaries_are_explicit() {
    let mut tracker = ResourceLeakTracker::new(test_config());
    let at_growth_id = key(90, 1);
    push_values(
        &mut tracker,
        at_growth_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 102, 105, 108, 110],
    );
    let at_growth = tracker
        .assess_series(at_growth_id, LeakResourceKind::MemoryBytes)
        .expect("at-threshold series");
    assert!(is_suspected(&at_growth));
    assert_eq!(finding(&at_growth).confidence, LeakConfidenceLevel::Low);
    let below_growth_id = key(91, 1);
    push_values(
        &mut tracker,
        below_growth_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 102, 105, 107, 109],
    );
    let below_growth = tracker
        .assess_series(below_growth_id, LeakResourceKind::MemoryBytes)
        .expect("below-growth series");
    assert_eq!(
        not_leaking_reason(&below_growth),
        LeakNotLeakingReason::BelowMinimumGrowth
    );
    let mut slope_config = test_config();
    slope_config.thresholds.set(
        LeakResourceKind::MemoryBytes,
        threshold_with(10, 100.0, 0.75, 1, 0),
    );
    let mut slope_tracker = ResourceLeakTracker::new(slope_config);
    let slope_id = key(92, 1);
    push_values(
        &mut slope_tracker,
        slope_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 102, 105, 108, 110],
    );
    let slope_assessment = slope_tracker
        .assess_series(slope_id, LeakResourceKind::MemoryBytes)
        .expect("slope series");
    assert_eq!(
        not_leaking_reason(&slope_assessment),
        LeakNotLeakingReason::BelowMinimumSlope
    );
    let mut drawdown_config = test_config();
    drawdown_config.thresholds.set(
        LeakResourceKind::MemoryBytes,
        threshold_with(10, 0.1, 0.75, 1, 5),
    );
    let mut drawdown_tracker = ResourceLeakTracker::new(drawdown_config);
    let allowed_id = key(93, 1);
    push_values(
        &mut drawdown_tracker,
        allowed_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 120, 115, 130, 140],
    );
    assert!(is_suspected(
        &drawdown_tracker
            .assess_series(allowed_id, LeakResourceKind::MemoryBytes)
            .expect("allowed drawdown series")
    ));
    let exceeded_id = key(94, 1);
    push_values(
        &mut drawdown_tracker,
        exceeded_id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 120, 114, 130, 140],
    );
    let exceeded = drawdown_tracker
        .assess_series(exceeded_id, LeakResourceKind::MemoryBytes)
        .expect("exceeded drawdown series");
    assert_eq!(
        not_leaking_reason(&exceeded),
        LeakNotLeakingReason::DrawdownExceeded
    );
}

#[test]
fn step_noise_floor_rejects_jitter() {
    let mut config = test_config();
    config.thresholds.set(
        LeakResourceKind::MemoryBytes,
        threshold_with(10, 0.1, 0.75, 5, 0),
    );
    let mut tracker = ResourceLeakTracker::new(config);
    let id = key(95, 1);
    push_values(
        &mut tracker,
        id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 104, 108, 112, 116],
    );
    let assessment = tracker
        .assess_series(id, LeakResourceKind::MemoryBytes)
        .expect("jitter series");
    assert_eq!(
        not_leaking_reason(&assessment),
        LeakNotLeakingReason::InsufficientRisingIntervals
    );
    assert_eq!(not_leaking_evidence(&assessment).rising_intervals, 0);
    assert!(tracker.evaluate().findings.is_empty());
}

#[test]
fn configuration_clamps_bounds_and_sanitizes_thresholds() {
    let mut thresholds = uniform_thresholds(threshold());
    thresholds.set(
        LeakResourceKind::MemoryBytes,
        threshold_with(0, f64::NAN, f64::NAN, 0, 0),
    );
    let raw = LeakHeuristicConfig {
        min_samples: 1,
        min_span_ms: 0,
        max_sample_gap_ms: 0,
        max_samples_per_series: 1,
        max_tracked_processes: 0,
        max_findings: usize::MAX,
        thresholds,
    };
    let clamped = raw.clamped();
    assert_eq!(clamped.min_samples, LEAK_MIN_REQUIRED_SAMPLES);
    assert_eq!(clamped.max_samples_per_series, LEAK_MIN_REQUIRED_SAMPLES);
    assert_eq!(clamped.max_sample_gap_ms, 1);
    assert_eq!(clamped.max_tracked_processes, 1);
    assert_eq!(clamped.max_findings, MAX_LEAK_FINDINGS);
    let memory = clamped.thresholds.for_kind(LeakResourceKind::MemoryBytes);
    assert_eq!(memory.min_slope_per_second, 0.0);
    assert_eq!(memory.min_rising_interval_ratio, 0.75);
}

#[test]
fn multiple_resource_kinds_for_one_process_produce_separate_findings() {
    let mut tracker = ResourceLeakTracker::new(test_config());
    let id = key(123, 7);
    push_values(
        &mut tracker,
        id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[1_000, 1_100, 1_200, 1_300, 1_400],
    );
    push_values(
        &mut tracker,
        id,
        LeakResourceKind::FileDescriptors,
        0,
        1_000,
        &[10, 20, 30, 40, 50],
    );
    let report = tracker.evaluate();
    assert_eq!(report.findings.len(), 2);
    assert_eq!(report.findings[0].identity, id);
    assert_eq!(report.findings[1].identity, id);
    assert_eq!(report.findings[0].kind, LeakResourceKind::MemoryBytes);
    assert_eq!(report.findings[1].kind, LeakResourceKind::FileDescriptors);
    assert_eq!(report.findings[0].caveat, LeakCaveat::GcOrCacheRetention);
    assert_eq!(
        report.findings[1].caveat,
        LeakCaveat::PooledResourceRetention
    );
    assert_eq!(tracker.assessments().len(), 2);
}

#[test]
fn tracker_bounds_series_samples_and_processes() {
    let mut config = test_config();
    config.max_samples_per_series = 5;
    config.max_tracked_processes = 2;
    let mut tracker = ResourceLeakTracker::new(config);
    let id_a = key(1, 10);
    for index in 0..20u64 {
        tracker.observe(ProcessResourceSample::new(
            id_a,
            LeakResourceKind::MemoryBytes,
            index * 1_000,
            Some(index * 10),
        ));
    }
    assert_eq!(tracker.sample_count(id_a, LeakResourceKind::MemoryBytes), 5);
    let report = tracker.evaluate();
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings[0].evidence.first_observed_at_ms, 15_000);
    assert_eq!(report.findings[0].evidence.first_value, 150);
    assert_eq!(report.findings[0].evidence.sample_count, 5);
    let id_b = key(2, 20);
    let id_c = key(3, 30);
    let id_d = key(4, 40);
    tracker.observe(ProcessResourceSample::new(
        id_b,
        LeakResourceKind::Handles,
        20_000,
        Some(1),
    ));
    assert_eq!(tracker.sample_count(id_a, LeakResourceKind::MemoryBytes), 5);
    assert_eq!(tracker.sample_count(id_b, LeakResourceKind::Handles), 1);
    tracker.observe(ProcessResourceSample::new(
        id_c,
        LeakResourceKind::Threads,
        20_000,
        Some(1),
    ));
    assert_eq!(tracker.sample_count(id_a, LeakResourceKind::MemoryBytes), 0);
    assert_eq!(tracker.sample_count(id_b, LeakResourceKind::Handles), 1);
    assert_eq!(tracker.sample_count(id_c, LeakResourceKind::Threads), 1);
    tracker.observe(ProcessResourceSample::new(
        id_d,
        LeakResourceKind::MemoryBytes,
        20_000,
        Some(1),
    ));
    assert_eq!(tracker.sample_count(id_b, LeakResourceKind::Handles), 0);
    assert_eq!(tracker.sample_count(id_c, LeakResourceKind::Threads), 1);
    assert_eq!(tracker.sample_count(id_d, LeakResourceKind::MemoryBytes), 1);
    assert!(
        tracker
            .assess_series(id_b, LeakResourceKind::Handles)
            .is_none()
    );
}

#[test]
fn duplicate_and_out_of_order_timestamps_are_ignored() {
    let mut tracker = ResourceLeakTracker::new(test_config());
    let id = key(96, 1);
    tracker.observe(ProcessResourceSample::new(
        id,
        LeakResourceKind::MemoryBytes,
        0,
        Some(100),
    ));
    tracker.observe(ProcessResourceSample::new(
        id,
        LeakResourceKind::MemoryBytes,
        1_000,
        Some(110),
    ));
    tracker.observe(ProcessResourceSample::new(
        id,
        LeakResourceKind::MemoryBytes,
        0,
        Some(999),
    ));
    tracker.observe(ProcessResourceSample::new(
        id,
        LeakResourceKind::MemoryBytes,
        1_000,
        Some(999),
    ));
    tracker.observe(ProcessResourceSample::new(
        id,
        LeakResourceKind::MemoryBytes,
        500,
        Some(999),
    ));
    push_values(
        &mut tracker,
        id,
        LeakResourceKind::MemoryBytes,
        2_000,
        1_000,
        &[130, 140, 150],
    );
    assert_eq!(tracker.sample_count(id, LeakResourceKind::MemoryBytes), 5);
    let report = tracker.evaluate();
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings[0].evidence.first_value, 100);
    assert_eq!(report.findings[0].evidence.first_observed_at_ms, 0);
}

#[test]
fn findings_cap_truncates_deterministically_with_ledger() {
    let mut config = test_config();
    config.max_findings = 2;
    let mut tracker = ResourceLeakTracker::new(config);
    let ids = [key(10, 1), key(20, 1), key(30, 1)];
    for id in ids {
        push_values(
            &mut tracker,
            id,
            LeakResourceKind::MemoryBytes,
            0,
            1_000,
            &[100, 120, 140, 160, 180],
        );
        push_values(
            &mut tracker,
            id,
            LeakResourceKind::FileDescriptors,
            0,
            1_000,
            &[10, 20, 30, 40, 50],
        );
    }
    let report = tracker.evaluate();
    assert_eq!(report.total_finding_count, 6);
    assert_eq!(report.truncated_finding_count, 4);
    assert_eq!(report.findings.len(), 2);
    assert_eq!(report.findings[0].identity, ids[0]);
    assert_eq!(report.findings[0].kind, LeakResourceKind::MemoryBytes);
    assert_eq!(report.findings[1].identity, ids[0]);
    assert_eq!(report.findings[1].kind, LeakResourceKind::FileDescriptors);
    let mut zero_config = test_config();
    zero_config.max_findings = 0;
    let mut zero_tracker = ResourceLeakTracker::new(zero_config);
    push_values(
        &mut zero_tracker,
        ids[0],
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 120, 140, 160, 180],
    );
    let zero_report = zero_tracker.evaluate();
    assert!(zero_report.findings.is_empty());
    assert_eq!(zero_report.total_finding_count, 1);
    assert_eq!(zero_report.truncated_finding_count, 1);
}

#[test]
fn empty_tracker_reports_no_findings() {
    let tracker = ResourceLeakTracker::default();
    let report = tracker.evaluate();
    assert!(report.findings.is_empty());
    assert_eq!(report.total_finding_count, 0);
    assert_eq!(report.truncated_finding_count, 0);
    assert!(tracker.assessments().is_empty());
    assert_eq!(report, LeakHeuristicReport::default());
}

#[test]
fn evaluation_is_deterministic_regardless_of_insertion_order() {
    let config = test_config();
    let id_a = key(1, 10);
    let id_b = key(2, 20);
    let mut first = ResourceLeakTracker::new(config);
    push_values(
        &mut first,
        id_a,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 120, 140, 160, 180],
    );
    push_values(
        &mut first,
        id_b,
        LeakResourceKind::Threads,
        0,
        1_000,
        &[1, 4, 7, 10, 13],
    );
    let mut second = ResourceLeakTracker::new(config);
    push_values(
        &mut second,
        id_b,
        LeakResourceKind::Threads,
        0,
        1_000,
        &[1, 4, 7, 10, 13],
    );
    push_values(
        &mut second,
        id_a,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 120, 140, 160, 180],
    );
    let report_first = first.evaluate();
    let report_second = second.evaluate();
    assert_eq!(report_first, report_second);
    assert_eq!(report_first, first.evaluate());
    assert_eq!(first.assessments(), second.assessments());
    assert_eq!(
        serde_json::to_string(&report_first).expect("serialize first"),
        serde_json::to_string(&report_second).expect("serialize second")
    );
    assert_eq!(report_first.findings.len(), 2);
    assert_eq!(
        report_first.findings[0].confidence,
        LeakConfidenceLevel::Medium
    );
    assert_eq!(report_first.findings[0].identity, id_a);
    assert_eq!(
        report_first.findings[1].confidence,
        LeakConfidenceLevel::Low
    );
    assert_eq!(report_first.findings[1].identity, id_b);
}

#[test]
fn large_values_keep_slope_finite_and_do_not_overflow() {
    let base = u64::MAX - 1_000;
    let mut tracker = ResourceLeakTracker::new(test_config());
    let id = key(99, 1);
    push_values(
        &mut tracker,
        id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[base, base + 200, base + 400, base + 600, base + 800],
    );
    let report = tracker.evaluate();
    assert_eq!(report.findings.len(), 1);
    let finding = &report.findings[0];
    assert_eq!(finding.evidence.first_value, base);
    assert_eq!(finding.evidence.last_value, base + 800);
    assert_eq!(finding.evidence.net_growth, 800);
    assert!(finding.evidence.slope_per_second.is_finite());
    assert_eq!(finding.evidence.slope_per_second, 200.0);
    assert_eq!(finding.evidence.trend, LeakTrend::Rising);
}

#[test]
fn model_types_round_trip_through_json() {
    let id = key(42, 100);
    let sample = ProcessResourceSample::new(id, LeakResourceKind::MemoryBytes, 1_000, Some(2_048));
    let gap = ProcessResourceSample::new(id, LeakResourceKind::FileDescriptors, 2_000, None);
    let samples = vec![sample, gap];
    let samples_json = serde_json::to_string(&samples).expect("serialize samples");
    assert_eq!(
        serde_json::from_str::<Vec<ProcessResourceSample>>(&samples_json)
            .expect("deserialize samples"),
        samples
    );
    let config = test_config().clamped();
    let config_json = serde_json::to_string(&config).expect("serialize config");
    assert_eq!(
        serde_json::from_str::<LeakHeuristicConfig>(&config_json).expect("deserialize config"),
        config
    );
    let mut tracker = ResourceLeakTracker::new(test_config());
    push_values(
        &mut tracker,
        id,
        LeakResourceKind::MemoryBytes,
        0,
        1_000,
        &[100, 120, 140, 160, 180],
    );
    push_values(
        &mut tracker,
        id,
        LeakResourceKind::FileDescriptors,
        0,
        1_000,
        &[10, 20, 30, 40, 50],
    );
    let report = tracker.evaluate();
    let report_json = serde_json::to_string(&report).expect("serialize report");
    assert_eq!(
        serde_json::from_str::<LeakHeuristicReport>(&report_json).expect("deserialize report"),
        report
    );
    let assessment = tracker
        .assess_series(id, LeakResourceKind::MemoryBytes)
        .expect("assessment");
    let assessment_json = serde_json::to_string(&assessment).expect("serialize assessment");
    assert_eq!(
        serde_json::from_str::<LeakSeriesAssessment>(&assessment_json)
            .expect("deserialize assessment"),
        assessment
    );
    let empty = classify_resource_series(id, LeakResourceKind::Handles, &[], &test_config());
    let empty_json = serde_json::to_string(&empty).expect("serialize empty assessment");
    assert_eq!(
        serde_json::from_str::<LeakSeriesAssessment>(&empty_json)
            .expect("deserialize empty assessment"),
        empty
    );
}
