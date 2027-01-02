//! test-intent: behavior
//!
//! Behavior tests for the core macOS energy and sensor facts model (PLAT-0903).

use super::*;
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::failure::FailureKind;
use crate::core::metrics::ScalarAvailability;
use crate::core::process::identity::ProcessLiveKey;

fn identity(pid: u32, token: u64) -> ProcessLiveKey {
    ProcessLiveKey::new(pid, token).expect("valid process identity")
}

fn row(pid: u32, token: u64, score: Option<f32>, observed_at_ms: u64) -> ProcessEnergyFacts {
    let identity = identity(pid, token);
    ProcessEnergyFacts {
        identity,
        name: format!("proc-{pid}"),
        observed_at_ms,
        energy_impact: match score {
            Some(score) => EnergyImpactFact::observed(
                score,
                EnergyImpactUnit::CompositeScore,
                EnergyImpactBasis::ActivityMonitorTable,
                observed_at_ms,
            ),
            None => EnergyImpactFact::unavailable(
                DiagnosticEvidenceState::MissingObservation,
                EnergyImpactUnit::Unspecified,
            ),
        },
        wakeups: WakeupFact::unavailable(DiagnosticEvidenceState::MissingObservation),
        twelve_hour_power: TwelveHourPowerAggregate::unavailable(
            DiagnosticEvidenceState::MissingObservation,
        ),
        app_nap: AppNapFact::unknown(),
        preventing_sleep: PreventingSleepFact::unavailable(
            DiagnosticEvidenceState::MissingObservation,
        ),
    }
}

#[test]
fn energy_impact_and_wakeups_carry_basis_unit_and_never_fabricate_zero() {
    let impact = EnergyImpactFact::observed(
        42.5,
        EnergyImpactUnit::CompositeScore,
        EnergyImpactBasis::ActivityMonitorTable,
        1_000,
    );
    assert_eq!(impact.state, DiagnosticEvidenceState::Observed);
    assert_eq!(impact.current_score(), Some(42.5));
    assert_eq!(impact.unit, EnergyImpactUnit::CompositeScore);
    assert_eq!(impact.basis, EnergyImpactBasis::ActivityMonitorTable);
    let round_trip: EnergyImpactFact =
        serde_json::from_value(serde_json::to_value(impact).expect("serialize impact"))
            .expect("deserialize impact");
    assert_eq!(round_trip, impact);

    let denied = EnergyImpactFact::unavailable(
        DiagnosticEvidenceState::PermissionDenied,
        EnergyImpactUnit::Watt,
    );
    assert_eq!(denied.state, DiagnosticEvidenceState::PermissionDenied);
    assert_eq!(denied.current_score(), None);
    assert_eq!(
        denied.score.availability(),
        ScalarAvailability::Unavailable(FailureKind::PermissionDenied)
    );

    let invalid = EnergyImpactFact::observed(
        f32::NAN,
        EnergyImpactUnit::CompositeScore,
        EnergyImpactBasis::ActivityMonitorTable,
        1,
    );
    assert_eq!(invalid.state, DiagnosticEvidenceState::MissingObservation);
    assert_eq!(invalid.current_score(), None);

    let unspecified = EnergyImpactFact::observed(
        10.0,
        EnergyImpactUnit::Unspecified,
        EnergyImpactBasis::ActivityMonitorTable,
        1,
    );
    assert_eq!(
        unspecified.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(unspecified.current_score(), None);

    let wakeups = WakeupFact::observed(Some(120.0), Some(3_600), 1_000);
    assert_eq!(wakeups.state, DiagnosticEvidenceState::Observed);
    assert_eq!(wakeups.current_rate(), Some(120.0));
    assert_eq!(wakeups.current_count(), Some(3_600));

    // A genuinely observed zero rate stays observed; a missing count stays
    // typed-unavailable and is never fabricated as zero.
    let zero_rate = WakeupFact::observed(Some(0.0), None, 1_000);
    assert_eq!(zero_rate.state, DiagnosticEvidenceState::Observed);
    assert_eq!(zero_rate.current_rate(), Some(0.0));
    assert_eq!(zero_rate.current_count(), None);

    let missing = WakeupFact::observed(None, None, 1_000);
    assert_eq!(missing.state, DiagnosticEvidenceState::MissingObservation);
    assert_eq!(missing.current_rate(), None);
    assert_eq!(missing.current_count(), None);

    let blocked = WakeupFact::unavailable(DiagnosticEvidenceState::ExternalBlocked);
    assert_eq!(blocked.state, DiagnosticEvidenceState::ExternalBlocked);
    assert_eq!(blocked.current_rate(), None);
    assert_eq!(blocked.current_count(), None);
}

#[test]
fn app_nap_and_preventing_sleep_states_are_typed_distinct() {
    assert_eq!(
        AppNapFact::active().availability,
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(AppNapFact::active().state, AppNapState::Active);
    assert_eq!(
        AppNapFact::app_nap().availability,
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(AppNapFact::app_nap().state, AppNapState::AppNap);
    assert_eq!(AppNapFact::unknown().state, AppNapState::Unknown);
    assert_eq!(
        AppNapFact::unknown().availability,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(AppNapFact::unsupported().state, AppNapState::Unsupported);
    assert_eq!(
        AppNapFact::unsupported().availability,
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        AppNapFact::from_state(AppNapState::AppNap),
        AppNapFact::app_nap()
    );
    assert_eq!(
        AppNapFact::from_state(AppNapState::Unsupported),
        AppNapFact::unsupported()
    );
    let denied = AppNapFact::unavailable(DiagnosticEvidenceState::PermissionDenied);
    assert_eq!(
        denied.availability,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(denied.state, AppNapState::Unknown);
    let observed_request = AppNapFact::unavailable(DiagnosticEvidenceState::Observed);
    assert_eq!(
        observed_request.availability,
        DiagnosticEvidenceState::MissingObservation
    );

    let yes = PreventingSleepFact::observed(true);
    assert_eq!(yes.state, DiagnosticEvidenceState::Observed);
    assert_eq!(yes.current(), Some(true));
    let no = PreventingSleepFact::observed(false);
    assert_eq!(no.current(), Some(false));
    let missing = PreventingSleepFact::unavailable(DiagnosticEvidenceState::MissingObservation);
    assert_eq!(missing.state, DiagnosticEvidenceState::MissingObservation);
    assert_eq!(missing.preventing_sleep, None);
    assert_eq!(missing.current(), None);
    for state in [
        DiagnosticEvidenceState::PermissionDenied,
        DiagnosticEvidenceState::Unsupported,
        DiagnosticEvidenceState::ExternalBlocked,
    ] {
        let fact = PreventingSleepFact::unavailable(state);
        assert_eq!(fact.state, state);
        assert_eq!(fact.preventing_sleep, None);
        assert_eq!(fact.current(), None);
    }
}

#[test]
fn twelve_hour_power_requires_history_window_and_is_gap_aware() {
    let window_end = TWELVE_HOUR_POWER_WINDOW_MS * 2;
    let samples = [
        EnergyPowerSample {
            measured_at_ms: window_end - TWELVE_HOUR_POWER_WINDOW_MS,
            power_w: Some(10.0),
        },
        EnergyPowerSample {
            measured_at_ms: window_end - TWELVE_HOUR_POWER_WINDOW_MS / 2,
            power_w: None,
        },
        EnergyPowerSample {
            measured_at_ms: window_end - 60_000,
            power_w: Some(30.0),
        },
    ];
    let aggregate = aggregate_twelve_hour_power(&samples, window_end);
    assert_eq!(aggregate.state, DiagnosticEvidenceState::Observed);
    assert_eq!(aggregate.current_average_power_w(), Some(20.0));
    assert_eq!(aggregate.observed_samples, 2);
    assert_eq!(aggregate.gap_samples, 1);
    assert_eq!(aggregate.out_of_window_samples, 0);
    assert_eq!(aggregate.truncated_samples, 0);
    assert_eq!(aggregate.insufficiency, None);
    assert_eq!(aggregate.window_start_ms, TWELVE_HOUR_POWER_WINDOW_MS);
    assert_eq!(aggregate.window_end_ms, window_end);
    let round_trip: TwelveHourPowerAggregate =
        serde_json::from_value(serde_json::to_value(&aggregate).expect("serialize aggregate"))
            .expect("deserialize aggregate");
    assert_eq!(round_trip, aggregate);

    let short_span = aggregate_twelve_hour_power(
        &[
            EnergyPowerSample {
                measured_at_ms: window_end - 3_600_000,
                power_w: Some(5.0),
            },
            EnergyPowerSample {
                measured_at_ms: window_end,
                power_w: Some(7.0),
            },
        ],
        window_end,
    );
    assert_eq!(
        short_span.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(short_span.current_average_power_w(), None);
    assert_eq!(
        short_span.insufficiency,
        Some(TwelveHourPowerInsufficiency::SpanTooShort)
    );
    assert_eq!(
        short_span.average_power_w.availability(),
        ScalarAvailability::Unavailable(FailureKind::TemporarilyUnavailable)
    );

    let too_few = aggregate_twelve_hour_power(
        &[EnergyPowerSample {
            measured_at_ms: window_end,
            power_w: Some(12.0),
        }],
        window_end,
    );
    assert_eq!(too_few.state, DiagnosticEvidenceState::MissingObservation);
    assert_eq!(
        too_few.insufficiency,
        Some(TwelveHourPowerInsufficiency::TooFewSamples)
    );
    assert_eq!(too_few.current_average_power_w(), None);

    let all_gaps = aggregate_twelve_hour_power(
        &[
            EnergyPowerSample {
                measured_at_ms: window_end - TWELVE_HOUR_POWER_WINDOW_MS,
                power_w: None,
            },
            EnergyPowerSample {
                measured_at_ms: window_end,
                power_w: Some(-1.0),
            },
        ],
        window_end,
    );
    assert_eq!(all_gaps.state, DiagnosticEvidenceState::MissingObservation);
    assert_eq!(
        all_gaps.insufficiency,
        Some(TwelveHourPowerInsufficiency::NoObservedValues)
    );
    assert_eq!(all_gaps.current_average_power_w(), None);

    let empty = aggregate_twelve_hour_power(&[], window_end);
    assert_eq!(empty.state, DiagnosticEvidenceState::MissingObservation);
    assert_eq!(
        empty.insufficiency,
        Some(TwelveHourPowerInsufficiency::NoSamples)
    );
    assert_eq!(empty.current_average_power_w(), None);

    let outside = aggregate_twelve_hour_power(
        &[EnergyPowerSample {
            measured_at_ms: window_end - TWELVE_HOUR_POWER_WINDOW_MS - 1,
            power_w: Some(99.0),
        }],
        window_end,
    );
    assert_eq!(outside.out_of_window_samples, 1);
    assert_eq!(
        outside.insufficiency,
        Some(TwelveHourPowerInsufficiency::NoSamples)
    );
    assert_eq!(outside.current_average_power_w(), None);

    let unavailable =
        TwelveHourPowerAggregate::unavailable(DiagnosticEvidenceState::PermissionDenied);
    assert_eq!(unavailable.state, DiagnosticEvidenceState::PermissionDenied);
    assert_eq!(unavailable.current_average_power_w(), None);
    assert_eq!(
        unavailable.average_power_w.availability(),
        ScalarAvailability::Unavailable(FailureKind::PermissionDenied)
    );
}

#[test]
fn twelve_hour_power_bounds_samples_keeping_most_recent() {
    let window_end = TWELVE_HOUR_POWER_WINDOW_MS * 2;
    let window_start = window_end - TWELVE_HOUR_POWER_WINDOW_MS;
    let count = MAX_TWELVE_HOUR_POWER_SAMPLES + 3;
    let samples = (0..count)
        .map(|index| EnergyPowerSample {
            measured_at_ms: window_start
                + u64::try_from(index).expect("index fits u64")
                    * (TWELVE_HOUR_POWER_WINDOW_MS / (count as u64 + 1)),
            power_w: Some(5.0),
        })
        .collect::<Vec<_>>();
    let aggregate = aggregate_twelve_hour_power(&samples, window_end);
    assert_eq!(aggregate.state, DiagnosticEvidenceState::Observed);
    assert_eq!(aggregate.truncated_samples, 3);
    assert_eq!(aggregate.observed_samples, MAX_TWELVE_HOUR_POWER_SAMPLES);
    assert_eq!(aggregate.current_average_power_w(), Some(5.0));
}

#[test]
fn gpu_history_is_bounded_gap_aware_and_deterministic() {
    let series = GpuHistorySeries::from_samples(vec![
        GpuHistorySample::new(3_000, Some(50.0)),
        GpuHistorySample::gap(1_000),
        GpuHistorySample::new(2_000, Some(f32::NAN)),
        GpuHistorySample::new(4_000, Some(25.0)),
    ]);
    assert_eq!(series.state, DiagnosticEvidenceState::Observed);
    let times = series
        .samples
        .iter()
        .map(|sample| sample.measured_at_ms)
        .collect::<Vec<_>>();
    assert_eq!(times, vec![1_000, 2_000, 3_000, 4_000]);
    assert_eq!(series.gap_samples, 2);
    assert_eq!(series.observed_sample_count(), 2);
    assert_eq!(series.samples[0].utilization_pct, None);
    assert_eq!(series.samples[1].utilization_pct, None);
    assert_eq!(
        series
            .latest_observed()
            .and_then(|sample| sample.utilization_pct),
        Some(25.0)
    );

    let all_gaps = GpuHistorySeries::from_samples(vec![
        GpuHistorySample::gap(1),
        GpuHistorySample::new(2, Some(-1.0)),
    ]);
    assert_eq!(all_gaps.state, DiagnosticEvidenceState::MissingObservation);
    assert_eq!(all_gaps.gap_samples, 2);
    assert_eq!(all_gaps.observed_sample_count(), 0);
    assert_eq!(all_gaps.latest_observed(), None);

    let unavailable = GpuHistorySeries::unavailable(DiagnosticEvidenceState::Unsupported);
    assert_eq!(unavailable.state, DiagnosticEvidenceState::Unsupported);
    assert!(unavailable.samples.is_empty());
    let preserved =
        GpuHistorySeries::unavailable(DiagnosticEvidenceState::PermissionDenied).normalized();
    assert_eq!(preserved.state, DiagnosticEvidenceState::PermissionDenied);

    let count = MAX_GPU_HISTORY_SAMPLES + 7;
    let samples = (0..count)
        .map(|index| {
            GpuHistorySample::new(u64::try_from(index).expect("index fits u64") + 1, Some(1.0))
        })
        .collect::<Vec<_>>();
    let bounded = GpuHistorySeries::from_samples(samples);
    assert_eq!(bounded.samples.len(), MAX_GPU_HISTORY_SAMPLES);
    assert_eq!(bounded.truncated_samples, 7);
    assert_eq!(
        bounded.samples.first().map(|sample| sample.measured_at_ms),
        Some(8)
    );
    assert_eq!(
        bounded.samples.last().map(|sample| sample.measured_at_ms),
        Some(u64::try_from(count).expect("count fits u64"))
    );
}

#[test]
fn cache_activity_is_meaningful_only_when_content_caching_is_active() {
    let active = CacheActivityFacts::active(1_000, Some(2_048), Some(10), None, Some(4_096), None);
    assert_eq!(active.state, DiagnosticEvidenceState::Observed);
    assert_eq!(active.content_caching, ContentCachingState::Active);
    assert_eq!(active.cache_bytes.current_value(), Some(&2_048));
    assert_eq!(active.cache_hits.current_value(), Some(&10));
    assert_eq!(active.bytes_served.current_value(), Some(&4_096));
    assert_eq!(active.cache_misses.current_value(), None);
    assert_eq!(
        active.cache_misses.availability(),
        ScalarAvailability::Unavailable(FailureKind::TemporarilyUnavailable)
    );
    assert_eq!(active.bytes_uploaded.current_value(), None);

    let inactive = CacheActivityFacts::inactive();
    assert_eq!(inactive.state, DiagnosticEvidenceState::Unsupported);
    assert_eq!(inactive.content_caching, ContentCachingState::Inactive);
    for scalar in [
        &inactive.cache_bytes,
        &inactive.cache_hits,
        &inactive.cache_misses,
        &inactive.bytes_served,
        &inactive.bytes_uploaded,
    ] {
        assert!(scalar.current_value().is_none());
        assert_eq!(
            scalar.availability(),
            ScalarAvailability::Unavailable(FailureKind::Unsupported)
        );
    }

    let unsupported = CacheActivityFacts::unsupported();
    assert_eq!(unsupported.state, DiagnosticEvidenceState::Unsupported);
    assert_eq!(
        unsupported.content_caching,
        ContentCachingState::Unsupported
    );
    let denied = CacheActivityFacts::unavailable(DiagnosticEvidenceState::PermissionDenied);
    assert_eq!(denied.state, DiagnosticEvidenceState::PermissionDenied);
    assert_eq!(denied.content_caching, ContentCachingState::Unknown);
    assert!(denied.cache_bytes.current_value().is_none());
    let blocked = CacheActivityFacts::unavailable(DiagnosticEvidenceState::ExternalBlocked);
    assert_eq!(blocked.state, DiagnosticEvidenceState::ExternalBlocked);
    assert_eq!(blocked.content_caching, ContentCachingState::Unknown);
    assert!(blocked.cache_hits.current_value().is_none());
}

#[test]
fn platform_support_matrix_is_typed_and_deterministic() {
    for fact in EnergyFactKind::ALL {
        assert_eq!(
            energy_fact_platform_support(EnergyPlatform::MacOs, fact),
            DiagnosticEvidenceState::Observed
        );
        for platform in [EnergyPlatform::Linux, EnergyPlatform::Windows] {
            assert_eq!(
                energy_fact_platform_support(platform, fact),
                DiagnosticEvidenceState::Unsupported
            );
        }
    }
    let matrix = energy_platform_support_matrix();
    assert_eq!(
        matrix.len(),
        EnergyPlatform::ALL.len() * EnergyFactKind::ALL.len()
    );
    let expected = EnergyPlatform::ALL
        .into_iter()
        .flat_map(|platform| {
            EnergyFactKind::ALL
                .into_iter()
                .map(move |fact| (platform, fact))
        })
        .collect::<Vec<_>>();
    let actual = matrix
        .iter()
        .map(|entry| (entry.platform, entry.fact))
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
    assert!(
        matrix.iter().all(|entry| {
            entry.state == energy_fact_platform_support(entry.platform, entry.fact)
        })
    );
}

#[test]
fn snapshot_bounds_rows_sorts_deterministically_and_binds_exact_identity() {
    let snapshot = EnergyFactsSnapshot::bounded(
        EnergyPlatform::MacOs,
        1_000,
        DiagnosticEvidenceState::Observed,
        vec![
            row(30, 300, Some(3.0), 1_000),
            row(10, 200, Some(2.0), 1_000),
            row(10, 100, Some(1.0), 1_000),
        ],
        GpuHistorySeries::from_samples(vec![GpuHistorySample::new(1_000, Some(15.0))]),
        CacheActivityFacts::inactive(),
    );
    assert_eq!(snapshot.platform, EnergyPlatform::MacOs);
    assert_eq!(snapshot.process_state, DiagnosticEvidenceState::Observed);
    assert_eq!(snapshot.state, DiagnosticEvidenceState::Observed);
    let identities = snapshot
        .processes
        .iter()
        .map(|process| (process.identity.pid(), process.identity.start_token()))
        .collect::<Vec<_>>();
    assert_eq!(identities, vec![(10, 100), (10, 200), (30, 300)]);
    // Same PID with a different start token remains a distinct exact identity.
    assert_ne!(
        snapshot.processes[0].identity,
        snapshot.processes[1].identity
    );
    assert_eq!(snapshot.truncated_processes, 0);

    let round_trip: EnergyFactsSnapshot =
        serde_json::from_str(&serde_json::to_string(&snapshot).expect("serialize snapshot"))
            .expect("deserialize snapshot");
    assert_eq!(round_trip, snapshot);

    let count = MAX_ENERGY_PROCESS_ROWS + 3;
    let rows = (1..=count)
        .map(|pid| {
            row(
                u32::try_from(pid).expect("pid fits u32"),
                u64::try_from(pid).expect("token fits u64"),
                Some(1.0),
                1_000,
            )
        })
        .collect::<Vec<_>>();
    let bounded = EnergyFactsSnapshot::bounded(
        EnergyPlatform::MacOs,
        1_000,
        DiagnosticEvidenceState::Observed,
        rows,
        GpuHistorySeries::default(),
        CacheActivityFacts::default(),
    );
    assert_eq!(bounded.processes.len(), MAX_ENERGY_PROCESS_ROWS);
    assert_eq!(bounded.truncated_processes, 3);
    assert_eq!(bounded.processes.first().map(|p| p.identity.pid()), Some(1));
    assert_eq!(
        bounded.processes.last().map(|p| p.identity.pid()),
        Some(u32::try_from(MAX_ENERGY_PROCESS_ROWS).expect("limit fits u32"))
    );

    let empty = EnergyFactsSnapshot::bounded(
        EnergyPlatform::MacOs,
        1_000,
        DiagnosticEvidenceState::Observed,
        Vec::new(),
        GpuHistorySeries::default(),
        CacheActivityFacts::default(),
    );
    assert_eq!(
        empty.process_state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(empty.state, DiagnosticEvidenceState::MissingObservation);
    assert!(empty.processes.is_empty());
}

#[test]
fn process_rows_merge_states_and_sanitize_display_names() {
    let unavailable = ProcessEnergyFacts::unavailable(
        identity(7, 70),
        "bad\nname\twith controls",
        500,
        DiagnosticEvidenceState::PermissionDenied,
    );
    assert_eq!(
        unavailable.state(),
        DiagnosticEvidenceState::PermissionDenied
    );
    assert!(!unavailable.name.contains('\n'));
    assert!(!unavailable.name.contains('\t'));
    assert_eq!(unavailable.energy_impact.current_score(), None);
    assert_eq!(unavailable.wakeups.current_rate(), None);
    assert_eq!(
        unavailable.twelve_hour_power.current_average_power_w(),
        None
    );
    assert_eq!(unavailable.app_nap.state, AppNapState::Unknown);
    assert_eq!(unavailable.preventing_sleep.current(), None);

    let observed = row(8, 80, Some(12.0), 500);
    assert_eq!(observed.state(), DiagnosticEvidenceState::Observed);
    assert_eq!(observed.energy_impact.current_score(), Some(12.0));

    let long_name = "x".repeat(MAX_PROCESS_NAME_CHARS + 32);
    assert_eq!(
        sanitize_process_name(&long_name).chars().count(),
        MAX_PROCESS_NAME_CHARS
    );
}
