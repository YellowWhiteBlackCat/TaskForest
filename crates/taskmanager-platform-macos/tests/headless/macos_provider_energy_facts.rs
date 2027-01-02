//! test-intent: behavior
//!
//! Behavior tests for the macOS energy facts fixture seam (PLAT-0903).

use super::*;
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::energy_facts::{
    AppNapState, ContentCachingState, EnergyFactsSnapshot, EnergyImpactBasis, EnergyImpactUnit,
    EnergyPlatform, MAX_ENERGY_PROCESS_ROWS, MAX_GPU_HISTORY_SAMPLES, TWELVE_HOUR_POWER_WINDOW_MS,
    TwelveHourPowerInsufficiency,
};
use taskforest_core::core::metrics::ScalarAvailability;

const OBSERVED_AT_MS: u64 = TWELVE_HOUR_POWER_WINDOW_MS * 2;

fn valid_table_fixture() -> String {
    [
        "pid | start_token | name | energy_impact | energy_unit | wakeups_per_second | wakeup_count | app_nap | preventing_sleep",
        "102 | 9002 | Terminal | 12.0 | score | 5.0 | 150 | active | true",
        "101 | 9001 | Safari | 42.5 | score | 120.0 | 3600 | app_nap | false",
    ]
    .join("\n")
}

fn valid_history_fixture() -> String {
    [
        "pid | start_token | measured_at_ms | power_w",
        &format!(
            "101 | 9001 | {} | 10.0",
            OBSERVED_AT_MS - TWELVE_HOUR_POWER_WINDOW_MS
        ),
        &format!(
            "101 | 9001 | {} | -",
            OBSERVED_AT_MS - TWELVE_HOUR_POWER_WINDOW_MS / 2
        ),
        &format!("101 | 9001 | {OBSERVED_AT_MS} | 30.0"),
        &format!("102 | 9002 | {} | 5.0", OBSERVED_AT_MS - 400_000),
        &format!("102 | 9002 | {OBSERVED_AT_MS} | 7.0"),
    ]
    .join("\n")
}

fn valid_gpu_fixture() -> String {
    [
        "*** Sampled system activity (1000.00ms elapsed) ***",
        "timestamp_ms: 2000",
        "gpu_utilization_pct: 40.0",
        "*** Sampled system activity (1000.00ms elapsed) ***",
        "timestamp_ms: 1000",
        "gpu_utilization_pct: -",
        "*** Sampled system activity (1000.00ms elapsed) ***",
        "timestamp_ms: 3000",
        "gpu_utilization_pct: 25.0",
    ]
    .join("\n")
}

fn valid_sleep_fixture() -> String {
    [
        "Assertion status:",
        "pid=101 start_token=9001 preventing_sleep=true",
        "pid=102 start_token=9002 preventing_sleep=false",
    ]
    .join("\n")
}

fn valid_cache_fixture() -> String {
    [
        "# Content Caching activity snapshot",
        "content_caching: active",
        "cache_bytes = 1048576",
        "cache_hits: 42",
        "cache_misses = 3",
        "bytes_served: 8192",
        "bytes_uploaded: 2048",
    ]
    .join("\n")
}

fn valid_seam() -> MacEnergyProbeSeam {
    MacEnergyProbeSeam {
        process_table: EnergyProbeFixture::Text(valid_table_fixture()),
        process_identity: EnergyProbeFixture::ToolUnavailable,
        power_history: EnergyProbeFixture::Text(valid_history_fixture()),
        gpu_history: EnergyProbeFixture::Text(valid_gpu_fixture()),
        sleep_assertions: EnergyProbeFixture::Text(valid_sleep_fixture()),
        system_settings: EnergyProbeFixture::Text(valid_cache_fixture()),
    }
}

#[test]
fn valid_fixtures_produce_bounded_typed_snapshot() {
    let seam = valid_seam();
    let result = probe_mac_energy_facts(&seam, OBSERVED_AT_MS);
    assert_eq!(result.process_table.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(result.process_table.rows_parsed, 2);
    assert_eq!(result.power_history.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(result.power_history.rows_parsed, 5);
    assert_eq!(result.gpu_history.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(result.gpu_history.rows_parsed, 3);
    assert_eq!(result.sleep_assertions.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(result.sleep_assertions.rows_parsed, 2);
    assert_eq!(result.system_settings.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(result.system_settings.rows_parsed, 6);

    let snapshot = &result.snapshot;
    assert_eq!(snapshot.platform, EnergyPlatform::MacOs);
    assert_eq!(snapshot.observed_at_ms, OBSERVED_AT_MS);
    assert_eq!(snapshot.process_state, DiagnosticEvidenceState::Observed);
    assert_eq!(snapshot.state, DiagnosticEvidenceState::Observed);
    assert_eq!(snapshot.processes.len(), 2);
    // Deterministic identity ordering: rows arrived 102 then 101.
    let identities = snapshot
        .processes
        .iter()
        .map(|process| (process.identity.pid(), process.identity.start_token()))
        .collect::<Vec<_>>();
    assert_eq!(identities, vec![(101, 9001), (102, 9002)]);

    let safari = &snapshot.processes[0];
    assert_eq!(safari.name, "Safari");
    assert_eq!(
        safari.energy_impact.state,
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(safari.energy_impact.current_score(), Some(42.5));
    assert_eq!(safari.energy_impact.unit, EnergyImpactUnit::CompositeScore);
    assert_eq!(
        safari.energy_impact.basis,
        EnergyImpactBasis::ActivityMonitorTable
    );
    assert_eq!(safari.wakeups.current_rate(), Some(120.0));
    assert_eq!(safari.wakeups.current_count(), Some(3_600));
    assert_eq!(safari.app_nap.state, AppNapState::AppNap);
    assert_eq!(
        safari.app_nap.availability,
        DiagnosticEvidenceState::Observed
    );
    // The pmset-style assertion fixture overrides the table column.
    assert_eq!(safari.preventing_sleep.current(), Some(true));
    assert_eq!(
        safari.twelve_hour_power.state,
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(
        safari.twelve_hour_power.current_average_power_w(),
        Some(20.0)
    );
    assert_eq!(safari.twelve_hour_power.observed_samples, 2);
    assert_eq!(safari.twelve_hour_power.gap_samples, 1);

    let terminal = &snapshot.processes[1];
    assert_eq!(terminal.name, "Terminal");
    assert_eq!(terminal.app_nap.state, AppNapState::Active);
    assert_eq!(terminal.preventing_sleep.current(), Some(false));
    assert_eq!(
        terminal.twelve_hour_power.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(terminal.twelve_hour_power.current_average_power_w(), None);
    assert_eq!(
        terminal.twelve_hour_power.insufficiency,
        Some(TwelveHourPowerInsufficiency::SpanTooShort)
    );

    let gpu = &snapshot.gpu_history;
    assert_eq!(gpu.state, DiagnosticEvidenceState::Observed);
    assert_eq!(gpu.samples.len(), 3);
    assert_eq!(gpu.gap_samples, 1);
    let times = gpu
        .samples
        .iter()
        .map(|sample| sample.measured_at_ms)
        .collect::<Vec<_>>();
    assert_eq!(times, vec![1_000, 2_000, 3_000]);
    assert_eq!(gpu.samples[0].utilization_pct, None);
    assert_eq!(gpu.samples[1].utilization_pct, Some(40.0));
    assert_eq!(gpu.samples[2].utilization_pct, Some(25.0));

    let cache = &snapshot.cache;
    assert_eq!(cache.state, DiagnosticEvidenceState::Observed);
    assert_eq!(cache.content_caching, ContentCachingState::Active);
    assert_eq!(cache.cache_bytes.current_value(), Some(&1_048_576));
    assert_eq!(cache.cache_hits.current_value(), Some(&42));
    assert_eq!(cache.cache_misses.current_value(), Some(&3));
    assert_eq!(cache.bytes_served.current_value(), Some(&8_192));
    assert_eq!(cache.bytes_uploaded.current_value(), Some(&2_048));

    // Probe is deterministic and the core snapshot round-trips through serde.
    let repeat: MacEnergyProbeResult = probe_mac_energy_facts(&seam, OBSERVED_AT_MS);
    assert_eq!(repeat, result);
    let encoded = serde_json::to_string(&result.snapshot).expect("serialize snapshot");
    let decoded: EnergyFactsSnapshot =
        serde_json::from_str(&encoded).expect("deserialize snapshot");
    assert_eq!(decoded, result.snapshot);
}

#[test]
fn permission_denied_tool_unavailable_and_malformed_are_typed_distinct() {
    let denied = probe_mac_energy_facts(
        &MacEnergyProbeSeam {
            process_table: EnergyProbeFixture::PermissionDenied,
            ..Default::default()
        },
        OBSERVED_AT_MS,
    );
    assert_eq!(
        denied.process_table.kind,
        EnergySourceStatusKind::PermissionDenied
    );
    assert_eq!(
        denied.snapshot.process_state,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert!(denied.snapshot.processes.is_empty());

    let tool_missing = probe_mac_energy_facts(
        &MacEnergyProbeSeam {
            process_table: EnergyProbeFixture::ToolUnavailable,
            ..Default::default()
        },
        OBSERVED_AT_MS,
    );
    assert_eq!(
        tool_missing.process_table.kind,
        EnergySourceStatusKind::ToolUnavailable
    );
    assert_eq!(
        tool_missing.snapshot.process_state,
        DiagnosticEvidenceState::ExternalBlocked
    );

    let malformed = probe_mac_energy_facts(
        &MacEnergyProbeSeam {
            process_table: EnergyProbeFixture::Text("not an energy table".to_owned()),
            ..Default::default()
        },
        OBSERVED_AT_MS,
    );
    assert_eq!(
        malformed.process_table.kind,
        EnergySourceStatusKind::Malformed
    );
    assert_eq!(
        malformed.snapshot.process_state,
        DiagnosticEvidenceState::MissingObservation
    );

    assert_ne!(denied.process_table.kind, tool_missing.process_table.kind);
    assert_ne!(
        tool_missing.process_table.kind,
        malformed.process_table.kind
    );
    assert_ne!(
        denied.snapshot.process_state,
        tool_missing.snapshot.process_state
    );
    assert_ne!(
        tool_missing.snapshot.process_state,
        malformed.snapshot.process_state
    );

    // Per-source failures stay typed on every facet, never folded into zero.
    let partial_failures = probe_mac_energy_facts(
        &MacEnergyProbeSeam {
            process_table: EnergyProbeFixture::Text(valid_table_fixture()),
            process_identity: EnergyProbeFixture::ToolUnavailable,
            power_history: EnergyProbeFixture::PermissionDenied,
            gpu_history: EnergyProbeFixture::ToolUnavailable,
            sleep_assertions: EnergyProbeFixture::ExternalBlocked,
            system_settings: EnergyProbeFixture::PermissionDenied,
        },
        OBSERVED_AT_MS,
    );
    assert_eq!(
        partial_failures.power_history.kind,
        EnergySourceStatusKind::PermissionDenied
    );
    assert_eq!(
        partial_failures.snapshot.processes[0]
            .twelve_hour_power
            .state,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        partial_failures.snapshot.processes[0]
            .twelve_hour_power
            .current_average_power_w(),
        None
    );
    assert_eq!(
        partial_failures.gpu_history.kind,
        EnergySourceStatusKind::ToolUnavailable
    );
    assert_eq!(
        partial_failures.snapshot.gpu_history.state,
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert_eq!(
        partial_failures.system_settings.kind,
        EnergySourceStatusKind::PermissionDenied
    );
    assert_eq!(
        partial_failures.snapshot.cache.state,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        partial_failures.sleep_assertions.kind,
        EnergySourceStatusKind::ExternalBlocked
    );
    assert_eq!(
        partial_failures.snapshot.processes[0]
            .preventing_sleep
            .state,
        DiagnosticEvidenceState::Observed
    );
}

#[test]
fn missing_observations_never_become_zero() {
    let table = [
        "pid | start_token | name | energy_impact | energy_unit | wakeups_per_second | wakeup_count | app_nap | preventing_sleep",
        "5 | 500 | Ghost | - | score | - | - | unknown | -",
    ]
    .join("\n");
    let result = probe_mac_energy_facts(
        &MacEnergyProbeSeam {
            process_table: EnergyProbeFixture::Text(table),
            power_history: EnergyProbeFixture::Text(String::new()),
            gpu_history: EnergyProbeFixture::Text(
                "timestamp_ms: 1000\ngpu_utilization_pct: -".to_owned(),
            ),
            system_settings: EnergyProbeFixture::Text("content_caching: unknown".to_owned()),
            ..Default::default()
        },
        OBSERVED_AT_MS,
    );
    assert_eq!(result.snapshot.processes.len(), 1);
    let ghost = &result.snapshot.processes[0];
    assert_eq!(ghost.name, "Ghost");
    assert_eq!(
        ghost.energy_impact.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(ghost.energy_impact.current_score(), None);
    assert_eq!(ghost.wakeups.current_rate(), None);
    assert_eq!(ghost.wakeups.current_count(), None);
    assert_eq!(ghost.twelve_hour_power.current_average_power_w(), None);
    assert_eq!(ghost.app_nap.state, AppNapState::Unknown);
    assert_eq!(ghost.preventing_sleep.current(), None);
    assert_eq!(ghost.state(), DiagnosticEvidenceState::MissingObservation);

    assert_eq!(
        result.snapshot.gpu_history.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(result.snapshot.gpu_history.samples.len(), 1);
    assert_eq!(result.snapshot.gpu_history.samples[0].utilization_pct, None);
    assert_eq!(
        result.snapshot.cache.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(
        result.snapshot.cache.content_caching,
        ContentCachingState::Unknown
    );
    assert!(result.snapshot.cache.cache_bytes.current_value().is_none());
    assert_eq!(
        result.snapshot.cache.cache_bytes.availability(),
        ScalarAvailability::Unavailable(
            taskforest_core::core::failure::FailureKind::TemporarilyUnavailable
        )
    );
}

#[test]
fn app_nap_and_preventing_sleep_fixtures_parse_all_typed_states() {
    let table = [
        "pid | start_token | name | energy_impact | energy_unit | wakeups_per_second | wakeup_count | app_nap | preventing_sleep",
        "1 | 11 | One | 1.0 | score | 1.0 | 1 | active | true",
        "2 | 22 | Two | 2.0 | score | 2.0 | 2 | app_nap | false",
        "3 | 33 | Three | 3.0 | score | 3.0 | 3 | unknown | -",
        "4 | 44 | Four | 4.0 | score | 4.0 | 4 | unsupported | -",
    ]
    .join("\n");
    let parsed = parse_energy_table_fixture(&table, 1_000, &std::collections::BTreeMap::new());
    assert_eq!(parsed.status.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(parsed.rows.len(), 4);
    assert_eq!(parsed.rows[0].app_nap.state, AppNapState::Active);
    assert_eq!(
        parsed.rows[0].app_nap.availability,
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(parsed.rows[1].app_nap.state, AppNapState::AppNap);
    assert_eq!(parsed.rows[2].app_nap.state, AppNapState::Unknown);
    assert_eq!(
        parsed.rows[2].app_nap.availability,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(parsed.rows[3].app_nap.state, AppNapState::Unsupported);
    assert_eq!(
        parsed.rows[3].app_nap.availability,
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(parsed.rows[0].preventing_sleep.current(), Some(true));
    assert_eq!(parsed.rows[1].preventing_sleep.current(), Some(false));
    assert_eq!(parsed.rows[2].preventing_sleep.current(), None);
    assert_eq!(parsed.rows[3].preventing_sleep.current(), None);

    let assertions = parse_pmset_assertions_fixture(
        "Assertion status:\npid=1 start_token=11 preventing_sleep=true\npid=bad start_token=2 preventing_sleep=true\n",
    );
    assert_eq!(assertions.status.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(assertions.status.rows_skipped, 1);
    assert_eq!(assertions.assertions.len(), 1);
    assert_eq!(
        assertions
            .assertions
            .get(&taskforest_core::ProcessLiveKey::new(1, 11).expect("identity")),
        Some(&true)
    );
    let malformed = parse_pmset_assertions_fixture("not an assertion");
    assert_eq!(malformed.status.kind, EnergySourceStatusKind::Malformed);
    assert!(malformed.assertions.is_empty());
}

#[test]
fn power_history_fixture_is_gap_aware_and_insufficient_history_is_typed() {
    let parsed = parse_power_history_fixture(&valid_history_fixture(), OBSERVED_AT_MS);
    assert_eq!(parsed.status.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(parsed.status.rows_parsed, 5);
    assert_eq!(parsed.aggregates.len(), 2);
    let safari = taskforest_core::ProcessLiveKey::new(101, 9001).expect("identity");
    let terminal = taskforest_core::ProcessLiveKey::new(102, 9002).expect("identity");
    let safari_aggregate = parsed.aggregates.get(&safari).expect("safari aggregate");
    assert_eq!(safari_aggregate.state, DiagnosticEvidenceState::Observed);
    assert_eq!(safari_aggregate.current_average_power_w(), Some(20.0));
    assert_eq!(safari_aggregate.gap_samples, 1);
    let terminal_aggregate = parsed
        .aggregates
        .get(&terminal)
        .expect("terminal aggregate");
    assert_eq!(
        terminal_aggregate.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(terminal_aggregate.current_average_power_w(), None);
    assert_eq!(
        terminal_aggregate.insufficiency,
        Some(TwelveHourPowerInsufficiency::SpanTooShort)
    );

    let malformed = parse_power_history_fixture("garbage history", OBSERVED_AT_MS);
    assert_eq!(malformed.status.kind, EnergySourceStatusKind::Malformed);
    assert!(malformed.aggregates.is_empty());
    let empty = parse_power_history_fixture("", OBSERVED_AT_MS);
    assert_eq!(empty.status.kind, EnergySourceStatusKind::Empty);
}

#[test]
fn gpu_history_powermetrics_fixture_is_bounded_and_gap_aware() {
    let parsed = parse_powermetrics_fixture(&valid_gpu_fixture());
    assert_eq!(parsed.status.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(parsed.status.rows_parsed, 3);
    assert_eq!(parsed.series.state, DiagnosticEvidenceState::Observed);
    assert_eq!(parsed.series.samples.len(), 3);
    assert_eq!(parsed.series.gap_samples, 1);
    assert_eq!(parsed.series.samples[0].utilization_pct, None);

    let malformed = parse_powermetrics_fixture("garbage powermetrics");
    assert_eq!(malformed.status.kind, EnergySourceStatusKind::Malformed);
    assert!(malformed.series.samples.is_empty());
    let empty = parse_powermetrics_fixture("*** Sampled system activity ***\n");
    assert_eq!(empty.status.kind, EnergySourceStatusKind::Empty);

    let mut fixture = String::new();
    let count = MAX_GPU_HISTORY_ROWS + 5;
    for index in 0..count {
        fixture.push_str(&format!(
            "timestamp_ms: {}\ngpu_utilization_pct: {}\n",
            index + 1,
            index % 100
        ));
    }
    let bounded = parse_powermetrics_fixture(&fixture);
    assert_eq!(bounded.status.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(bounded.status.rows_truncated, 5);
    assert_eq!(bounded.status.rows_parsed, MAX_GPU_HISTORY_ROWS);
    assert_eq!(bounded.series.samples.len(), MAX_GPU_HISTORY_SAMPLES);
    assert_eq!(
        bounded.series.truncated_samples,
        MAX_GPU_HISTORY_ROWS - MAX_GPU_HISTORY_SAMPLES
    );
}

#[test]
fn cache_active_inactive_and_unavailable_fixtures_are_typed() {
    let active = parse_cache_activity_fixture(&valid_cache_fixture(), 1_000);
    assert_eq!(active.status.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(active.facts.state, DiagnosticEvidenceState::Observed);
    assert_eq!(active.facts.content_caching, ContentCachingState::Active);
    assert_eq!(active.facts.cache_bytes.current_value(), Some(&1_048_576));
    assert_eq!(active.facts.cache_hits.current_value(), Some(&42));
    assert_eq!(active.facts.cache_misses.current_value(), Some(&3));
    assert_eq!(active.facts.bytes_served.current_value(), Some(&8_192));
    assert_eq!(active.facts.bytes_uploaded.current_value(), Some(&2_048));

    let missing_metric =
        parse_cache_activity_fixture("content_caching: active\ncache_bytes: 2048\n", 1_000);
    assert_eq!(
        missing_metric.facts.state,
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(
        missing_metric.facts.cache_bytes.current_value(),
        Some(&2_048)
    );
    assert!(missing_metric.facts.cache_hits.current_value().is_none());
    assert!(missing_metric.facts.cache_misses.current_value().is_none());

    let inactive = parse_cache_activity_fixture("content_caching = inactive", 1_000);
    assert_eq!(inactive.status.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(inactive.facts.state, DiagnosticEvidenceState::Unsupported);
    assert_eq!(
        inactive.facts.content_caching,
        ContentCachingState::Inactive
    );
    assert!(inactive.facts.cache_bytes.current_value().is_none());

    let unsupported = parse_cache_activity_fixture("content_caching: unsupported", 1_000);
    assert_eq!(
        unsupported.facts.state,
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        unsupported.facts.content_caching,
        ContentCachingState::Unsupported
    );
    let unknown = parse_cache_activity_fixture("content_caching: unknown", 1_000);
    assert_eq!(
        unknown.facts.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(unknown.facts.content_caching, ContentCachingState::Unknown);

    let malformed = parse_cache_activity_fixture("garbage cache", 1_000);
    assert_eq!(malformed.status.kind, EnergySourceStatusKind::Malformed);
    assert_eq!(
        malformed.facts.state,
        DiagnosticEvidenceState::MissingObservation
    );
    let missing_key = parse_cache_activity_fixture("cache_bytes: 10", 1_000);
    assert_eq!(missing_key.status.kind, EnergySourceStatusKind::Malformed);
    assert_eq!(
        missing_key.facts.state,
        DiagnosticEvidenceState::MissingObservation
    );

    let key_values = parse_key_value_fixture("a.b = 1\nc: two\nnot a pair\n");
    assert_eq!(key_values.status.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(key_values.status.rows_skipped, 1);
    assert_eq!(key_values.entries.get("a.b").map(String::as_str), Some("1"));
    assert_eq!(key_values.entries.get("c").map(String::as_str), Some("two"));
}

#[test]
fn ps_identity_fixture_binds_missing_table_tokens_and_failures_stay_typed() {
    let ps = parse_ps_identity_fixture("pid | start_token | name\n77 | 7700 | Worker\n");
    assert_eq!(ps.status.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(ps.identities.get(&77), Some(&7_700));

    let table_without_token = [
        "pid | name | energy_impact | energy_unit | wakeups_per_second | wakeup_count | app_nap | preventing_sleep",
        "77 | Worker | 5.0 | score | 1.0 | 10 | active | false",
    ]
    .join("\n");
    let result = probe_mac_energy_facts(
        &MacEnergyProbeSeam {
            process_table: EnergyProbeFixture::Text(table_without_token.clone()),
            process_identity: EnergyProbeFixture::Text(
                "pid | start_token | name\n77 | 7700 | Worker\n".to_owned(),
            ),
            ..Default::default()
        },
        OBSERVED_AT_MS,
    );
    assert_eq!(result.process_table.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(result.snapshot.processes.len(), 1);
    assert_eq!(
        (
            result.snapshot.processes[0].identity.pid(),
            result.snapshot.processes[0].identity.start_token()
        ),
        (77, 7_700)
    );

    let denied_identity = probe_mac_energy_facts(
        &MacEnergyProbeSeam {
            process_table: EnergyProbeFixture::Text(table_without_token),
            process_identity: EnergyProbeFixture::PermissionDenied,
            ..Default::default()
        },
        OBSERVED_AT_MS,
    );
    assert_eq!(
        denied_identity.process_identity.kind,
        EnergySourceStatusKind::PermissionDenied
    );
    assert_eq!(denied_identity.process_table.rows_parsed, 0);
    assert_eq!(denied_identity.process_table.rows_skipped, 1);
    assert_eq!(
        denied_identity.snapshot.process_state,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert!(denied_identity.snapshot.processes.is_empty());
}

#[test]
fn bounded_input_and_row_bounds_are_enforced() {
    let header = "pid | start_token | name | energy_impact | energy_unit | wakeups_per_second | wakeup_count | app_nap | preventing_sleep";
    let mut table = String::from(header);
    let row_count = MAX_ENERGY_TABLE_ROWS + 5;
    for index in 1..=row_count {
        table.push_str(&format!(
            "\n{index} | {} | P{index} | 1.0 | score | 1.0 | 1 | active | false",
            index + 10_000
        ));
    }
    let parsed = parse_energy_table_fixture(&table, 1_000, &std::collections::BTreeMap::new());
    assert_eq!(parsed.status.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(parsed.rows.len(), MAX_ENERGY_TABLE_ROWS);
    assert_eq!(parsed.status.rows_parsed, MAX_ENERGY_TABLE_ROWS);
    assert_eq!(parsed.status.rows_truncated, 5);
    assert_eq!(parsed.rows.len(), MAX_ENERGY_PROCESS_ROWS);

    let mut huge = valid_table_fixture();
    huge.push('\n');
    huge.push_str(&"#".repeat(MAX_ENERGY_FIXTURE_BYTES + 128));
    let truncated = parse_energy_table_fixture(&huge, 1_000, &std::collections::BTreeMap::new());
    assert!(truncated.status.input_truncated);
    assert_eq!(truncated.status.kind, EnergySourceStatusKind::Parsed);
    assert_eq!(truncated.rows.len(), 2);

    let mut kv = String::new();
    let entries = MAX_KEY_VALUE_ENTRIES + 3;
    for index in 0..entries {
        kv.push_str(&format!("key_{index}: value_{index}\n"));
    }
    let bounded_kv = parse_key_value_fixture(&kv);
    assert_eq!(bounded_kv.entries.len(), MAX_KEY_VALUE_ENTRIES);
    assert_eq!(bounded_kv.status.rows_truncated, 3);
}
