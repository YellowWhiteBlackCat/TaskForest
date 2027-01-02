//! test-intent: behavior
//!
//! Container/sandbox inventory and alert integration behavior tests
//! (OPS-0916): observed-empty vs unavailable source outcomes, partial source
//! failures, composite identity distinctness, typed per-field availability,
//! threshold alert evaluation without false triggers on missing data,
//! deterministic bounded ordering, serde round-trips and structured export
//! encoding with typed missing cells.

use super::*;
use crate::core::alerts::{AlertRuleId, AlertSeverity};
use crate::core::process::ContainerRuntime;
use crate::core::structured_export::{encode_csv, encode_jsonl};

fn identity(
    runtime: ContainerRuntime,
    host: &str,
    id: &str,
    name: Option<&str>,
) -> ContainerInventoryIdentity {
    let mut identity = ContainerInventoryIdentity::new(ContainerHostScope::new(host), runtime, id);
    if let Some(name) = name {
        identity = identity.with_name(name);
    }
    identity
}

fn entry(
    runtime: ContainerRuntime,
    host: &str,
    id: &str,
    name: Option<&str>,
) -> ContainerInventoryEntry {
    ContainerInventoryEntry::new(identity(runtime, host, id, name))
}

#[test]
fn observed_empty_is_distinct_from_each_unavailable_source_outcome() {
    let observed_empty = ContainerInventorySnapshot::from_sources(
        1_000,
        vec![ContainerSourceSnapshot::observed(
            ContainerRuntime::Docker,
            Vec::new(),
        )],
    );
    assert_eq!(
        observed_empty.outcome(),
        ContainerInventoryOutcome::ObservedEmpty
    );
    assert!(!observed_empty.has_rows());
    assert_eq!(
        observed_empty.sources[0].outcome,
        ContainerSourceOutcome::ObservedEmpty
    );

    let cases = [
        (
            ContainerSourceSnapshot::daemon_unavailable(ContainerRuntime::Docker),
            ContainerInventoryOutcome::DaemonUnavailable,
            ContainerSourceOutcome::DaemonUnavailable,
        ),
        (
            ContainerSourceSnapshot::permission_denied(ContainerRuntime::Podman),
            ContainerInventoryOutcome::PermissionDenied,
            ContainerSourceOutcome::PermissionDenied,
        ),
        (
            ContainerSourceSnapshot::runtime_absent(ContainerRuntime::Flatpak),
            ContainerInventoryOutcome::RuntimeAbsent,
            ContainerSourceOutcome::RuntimeAbsent,
        ),
        (
            ContainerSourceSnapshot::unsupported(ContainerRuntime::Snap),
            ContainerInventoryOutcome::Unsupported,
            ContainerSourceOutcome::Unsupported,
        ),
        (
            ContainerSourceSnapshot::malformed(ContainerRuntime::Docker),
            ContainerInventoryOutcome::Malformed,
            ContainerSourceOutcome::Malformed,
        ),
    ];
    for (source, expected_outcome, expected_source) in cases {
        let snapshot = ContainerInventorySnapshot::from_sources(1_000, vec![source]);
        assert_eq!(snapshot.outcome(), expected_outcome);
        assert!(!snapshot.has_rows());
        assert_eq!(snapshot.sources[0].outcome, expected_source);
        assert_ne!(snapshot.outcome(), ContainerInventoryOutcome::ObservedEmpty);
    }

    // No source consulted is not the same as an observed empty list either.
    let no_sources = ContainerInventorySnapshot::from_sources(1_000, Vec::new());
    assert_eq!(no_sources.outcome(), ContainerInventoryOutcome::Unsupported);

    let codes = [
        ContainerSourceOutcome::ObservedEmpty,
        ContainerSourceOutcome::DaemonUnavailable,
        ContainerSourceOutcome::PermissionDenied,
        ContainerSourceOutcome::RuntimeAbsent,
        ContainerSourceOutcome::Unsupported,
        ContainerSourceOutcome::Malformed,
    ];
    for (index, left) in codes.iter().enumerate() {
        for right in codes.iter().skip(index + 1) {
            assert_ne!(left.stable_code(), right.stable_code());
        }
    }
}

#[test]
fn partial_sources_keep_observed_rows_and_report_failed_sources() {
    let docker = ContainerSourceSnapshot::observed(
        ContainerRuntime::Docker,
        vec![entry(
            ContainerRuntime::Docker,
            "local",
            "abc123",
            Some("web"),
        )],
    );
    let podman = ContainerSourceSnapshot::daemon_unavailable(ContainerRuntime::Podman);
    // Pass sources out of order to prove the deterministic source sort.
    let snapshot = ContainerInventorySnapshot::from_sources(2_000, vec![podman, docker]);
    assert_eq!(
        snapshot.outcome(),
        ContainerInventoryOutcome::Partial {
            container_count: 1,
            failed_sources: 1,
        }
    );
    assert_eq!(snapshot.containers.len(), 1);
    assert_eq!(snapshot.sources.len(), 2);
    assert_eq!(snapshot.sources[0].runtime, ContainerRuntime::Docker);
    assert_eq!(snapshot.sources[1].runtime, ContainerRuntime::Podman);
    assert_eq!(
        snapshot.sources[1].outcome,
        ContainerSourceOutcome::DaemonUnavailable
    );
    assert_eq!(
        snapshot
            .source(ContainerRuntime::Docker)
            .map(|source| source.outcome),
        Some(ContainerSourceOutcome::Observed)
    );

    // Observed-empty source plus a failed source is still partial, never a
    // confirmed empty list.
    let mixed = ContainerInventorySnapshot::from_sources(
        2_000,
        vec![
            ContainerSourceSnapshot::observed(ContainerRuntime::Docker, Vec::new()),
            ContainerSourceSnapshot::permission_denied(ContainerRuntime::Podman),
        ],
    );
    assert_eq!(
        mixed.outcome(),
        ContainerInventoryOutcome::Partial {
            container_count: 0,
            failed_sources: 1,
        }
    );
}

#[test]
fn identity_is_stable_and_distinct_across_runtimes_hosts_and_same_names() {
    let first = identity(ContainerRuntime::Docker, "host-a", "aaa111", Some("web"));
    let same = identity(ContainerRuntime::Docker, "host-a", "aaa111", Some("web"));
    let renamed = identity(
        ContainerRuntime::Docker,
        "host-a",
        "aaa111",
        Some("renamed"),
    );
    assert_eq!(first, same);
    assert_eq!(first.stable_key(), same.stable_key());
    assert_eq!(
        first.stable_key(),
        renamed.stable_key(),
        "display name is not an identity authority"
    );

    let podman_same_name = identity(ContainerRuntime::Podman, "host-a", "bbb222", Some("web"));
    let same_runtime_other_id = identity(ContainerRuntime::Docker, "host-a", "ccc333", Some("web"));
    let other_host_same_id = identity(ContainerRuntime::Docker, "host-b", "aaa111", Some("web"));
    let other_runtime_same_id = identity(ContainerRuntime::Podman, "host-a", "aaa111", Some("web"));
    assert_ne!(first.stable_key(), podman_same_name.stable_key());
    assert_ne!(first.stable_key(), same_runtime_other_id.stable_key());
    assert_ne!(first.stable_key(), other_host_same_id.stable_key());
    assert_ne!(first.stable_key(), other_runtime_same_id.stable_key());

    let snapshot = ContainerInventorySnapshot::from_sources(
        3_000,
        vec![ContainerSourceSnapshot::observed(
            ContainerRuntime::Docker,
            vec![
                ContainerInventoryEntry::new(podman_same_name),
                ContainerInventoryEntry::new(first),
                ContainerInventoryEntry::new(other_host_same_id),
                ContainerInventoryEntry::new(other_runtime_same_id),
            ],
        )],
    );
    assert_eq!(snapshot.containers.len(), 4);
    // Deterministic order: host scope, then runtime rank, then container id.
    assert_eq!(
        snapshot.containers[0].identity.host_scope.as_str(),
        "host-a"
    );
    assert_eq!(
        snapshot.containers[0].identity.runtime,
        ContainerRuntime::Docker
    );
    assert_eq!(snapshot.containers[0].identity.container_id, "aaa111");
    assert_eq!(snapshot.containers[1].identity.container_id, "aaa111");
    assert_eq!(
        snapshot.containers[1].identity.runtime,
        ContainerRuntime::Podman
    );
    assert_eq!(snapshot.containers[2].identity.container_id, "bbb222");
    assert_eq!(
        snapshot.containers[2].identity.runtime,
        ContainerRuntime::Podman
    );
    assert_eq!(
        snapshot.containers[3].identity.host_scope.as_str(),
        "host-b"
    );
}

#[test]
fn missing_resource_facts_stay_missing_and_are_never_zero() {
    let mut row = entry(ContainerRuntime::Docker, "local", "abc", Some("web"));
    assert_eq!(
        row.facts.cpu_percent.availability(),
        ContainerFieldAvailability::Missing
    );
    assert_eq!(
        row.facts.memory_usage_bytes.availability(),
        ContainerFieldAvailability::Missing
    );
    assert_eq!(row.facts.cpu_percent.value(), None);
    assert_eq!(row.facts.memory_usage_bytes.value(), None);
    assert_eq!(row.facts.memory_usage_percent(), None);
    assert!(!row.facts.has_observed_value());
    assert_eq!(row.state, ContainerField::missing());
    assert_eq!(row.restart_policy, ContainerField::missing());
    assert_eq!(row.owning_app, ContainerField::missing());

    // An explicit observed zero is distinguishable from a missing field.
    row.facts.cpu_percent = ContainerField::observed(0.0);
    row.facts.memory_usage_bytes = ContainerField::observed(0);
    row.facts.memory_limit_bytes = ContainerField::observed(0);
    assert_eq!(row.facts.cpu_percent.value(), Some(&0.0));
    assert_eq!(
        row.facts.cpu_percent.availability(),
        ContainerFieldAvailability::Observed
    );
    assert!(row.facts.has_observed_value());
    assert_eq!(
        row.facts.memory_usage_percent(),
        None,
        "a zero limit cannot fabricate a percentage"
    );

    // Every unavailable reason keeps its own typed code and export state.
    let fields = [
        (
            ContainerField::<u64>::missing().availability(),
            ContainerFieldAvailability::Missing,
        ),
        (
            ContainerField::<u64>::permission_denied().availability(),
            ContainerFieldAvailability::PermissionDenied,
        ),
        (
            ContainerField::<u64>::daemon_unavailable().availability(),
            ContainerFieldAvailability::DaemonUnavailable,
        ),
        (
            ContainerField::<u64>::runtime_absent().availability(),
            ContainerFieldAvailability::RuntimeAbsent,
        ),
        (
            ContainerField::<u64>::unsupported().availability(),
            ContainerFieldAvailability::Unsupported,
        ),
    ];
    for (availability, expected) in fields {
        assert_eq!(availability, expected);
        assert!(!availability.is_observed());
        assert_eq!(availability.stable_code(), expected.stable_code());
    }
    assert_ne!(
        ContainerField::<u64>::missing()
            .availability()
            .to_export_missing(),
        ContainerField::<u64>::permission_denied()
            .availability()
            .to_export_missing()
    );
    assert_eq!(
        ContainerField::<u64>::daemon_unavailable()
            .availability()
            .to_export_missing()
            .code(),
        "external_blocked"
    );
    assert_eq!(
        ContainerField::<u64>::runtime_absent()
            .availability()
            .to_export_missing()
            .code(),
        "unsupported"
    );
}

#[test]
fn alert_thresholds_emit_typed_facts_only_for_observed_values() {
    let mut row = entry(ContainerRuntime::Docker, "local", "abc", Some("web"));
    row.state = ContainerField::observed(ContainerRunState::Exited);
    row.facts.cpu_percent = ContainerField::observed(91.5);
    row.facts.memory_usage_bytes = ContainerField::observed(900);
    row.facts.memory_limit_bytes = ContainerField::observed(1_000);
    row.facts.restart_count = ContainerField::observed(4);

    let rules = vec![
        ContainerAlertRule::new(
            "cpu-high",
            AlertSeverity::Warning,
            ContainerAlertCondition::CpuUsagePercent {
                threshold_percent: 90.0,
            },
        ),
        ContainerAlertRule::new(
            "memory-high",
            AlertSeverity::Critical,
            ContainerAlertCondition::MemoryUsagePercent {
                threshold_percent: 80.0,
            },
        ),
        ContainerAlertRule::new(
            "restarts",
            AlertSeverity::Warning,
            ContainerAlertCondition::RestartCount { threshold: 3 },
        ),
        ContainerAlertRule::new(
            "not-running",
            AlertSeverity::Critical,
            ContainerAlertCondition::StateNotRunning,
        ),
    ];
    let snapshot = ContainerInventorySnapshot::from_sources(
        5_000,
        vec![ContainerSourceSnapshot::observed(
            ContainerRuntime::Docker,
            vec![row],
        )],
    );
    let facts = evaluate_container_alerts(&rules, &snapshot);
    assert_eq!(facts.len(), 4);
    assert_eq!(facts[0].rule_id, AlertRuleId::new("cpu-high"));
    assert_eq!(facts[0].severity, AlertSeverity::Warning);
    assert_eq!(
        facts[0].observation,
        ContainerAlertObservation::CpuUsagePercent {
            observed_percent: 91.5,
            threshold_percent: 90.0,
        }
    );
    assert_eq!(facts[0].metric(), ContainerAlertMetric::CpuUsagePercent);
    assert_eq!(facts[0].observed_at_ms, 5_000);
    assert_eq!(facts[1].rule_id, AlertRuleId::new("memory-high"));
    assert_eq!(facts[1].severity, AlertSeverity::Critical);
    assert_eq!(
        facts[1].observation,
        ContainerAlertObservation::MemoryUsagePercent {
            observed_percent: 90.0,
            threshold_percent: 80.0,
        }
    );
    assert_eq!(facts[2].rule_id, AlertRuleId::new("not-running"));
    assert_eq!(
        facts[2].observation,
        ContainerAlertObservation::NotRunning {
            observed_state: ContainerRunState::Exited,
        }
    );
    assert_eq!(facts[3].rule_id, AlertRuleId::new("restarts"));
    assert_eq!(
        facts[3].observation,
        ContainerAlertObservation::RestartCount {
            observed_count: 4,
            threshold: 3,
        }
    );
    assert_eq!(facts[3].identity.container_id, "abc");

    // A running container does not produce a not-running fact.
    let mut running = entry(ContainerRuntime::Docker, "local", "run1", Some("web"));
    running.state = ContainerField::observed(ContainerRunState::Running);
    let running_snapshot = ContainerInventorySnapshot::from_sources(
        5_000,
        vec![ContainerSourceSnapshot::observed(
            ContainerRuntime::Docker,
            vec![running],
        )],
    );
    let only_not_running = vec![ContainerAlertRule::new(
        "not-running",
        AlertSeverity::Critical,
        ContainerAlertCondition::StateNotRunning,
    )];
    assert!(evaluate_container_alerts(&only_not_running, &running_snapshot).is_empty());
}

#[test]
fn missing_observations_do_not_trigger_container_alerts() {
    // Threshold 0 would be satisfied by a fabricated zero; missing fields must
    // produce no signal at all instead.
    let row = entry(ContainerRuntime::Docker, "local", "abc", Some("web"));
    let rules = vec![
        ContainerAlertRule::new(
            "cpu-zero",
            AlertSeverity::Warning,
            ContainerAlertCondition::CpuUsagePercent {
                threshold_percent: 0.0,
            },
        ),
        ContainerAlertRule::new(
            "memory-zero",
            AlertSeverity::Warning,
            ContainerAlertCondition::MemoryUsagePercent {
                threshold_percent: 0.0,
            },
        ),
        ContainerAlertRule::new(
            "restart-zero",
            AlertSeverity::Warning,
            ContainerAlertCondition::RestartCount { threshold: 0 },
        ),
        ContainerAlertRule::new(
            "state-missing",
            AlertSeverity::Critical,
            ContainerAlertCondition::StateNotRunning,
        ),
    ];
    let snapshot = ContainerInventorySnapshot::from_sources(
        6_000,
        vec![ContainerSourceSnapshot::observed(
            ContainerRuntime::Docker,
            vec![row],
        )],
    );
    assert!(evaluate_container_alerts(&rules, &snapshot).is_empty());

    // Memory usage observed without a limit cannot yield a percentage alert.
    let mut usage_only = entry(ContainerRuntime::Docker, "local", "usage", Some("web"));
    usage_only.facts.memory_usage_bytes = ContainerField::observed(4_096);
    let usage_snapshot = ContainerInventorySnapshot::from_sources(
        6_000,
        vec![ContainerSourceSnapshot::observed(
            ContainerRuntime::Docker,
            vec![usage_only],
        )],
    );
    assert!(evaluate_container_alerts(&rules[1..2], &usage_snapshot).is_empty());

    // A denied CPU field never satisfies a threshold even at zero.
    let mut denied = entry(ContainerRuntime::Docker, "local", "denied", Some("web"));
    denied.facts.cpu_percent = ContainerField::permission_denied();
    let denied_snapshot = ContainerInventorySnapshot::from_sources(
        6_000,
        vec![ContainerSourceSnapshot::observed(
            ContainerRuntime::Docker,
            vec![denied],
        )],
    );
    assert!(evaluate_container_alerts(&rules[..1], &denied_snapshot).is_empty());
}

#[test]
fn alert_target_filters_and_invalid_thresholds_are_honored() {
    let mut docker_row = entry(ContainerRuntime::Docker, "local", "d1", Some("web"));
    docker_row.facts.cpu_percent = ContainerField::observed(95.0);
    let mut podman_row = entry(ContainerRuntime::Podman, "local", "p1", Some("web"));
    podman_row.facts.cpu_percent = ContainerField::observed(95.0);
    let snapshot = ContainerInventorySnapshot::from_sources(
        7_000,
        vec![
            ContainerSourceSnapshot::observed(ContainerRuntime::Docker, vec![docker_row]),
            ContainerSourceSnapshot::observed(ContainerRuntime::Podman, vec![podman_row]),
        ],
    );
    let docker_only = ContainerAlertRule::new(
        "docker-cpu",
        AlertSeverity::Warning,
        ContainerAlertCondition::CpuUsagePercent {
            threshold_percent: 90.0,
        },
    )
    .for_target(ContainerAlertTarget::for_runtime(ContainerRuntime::Docker));
    let facts = evaluate_container_alerts(&[docker_only], &snapshot);
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].identity.runtime, ContainerRuntime::Docker);
    assert_eq!(facts[0].identity.container_id, "d1");

    let invalid_rules = vec![
        ContainerAlertRule::new(
            "nan-cpu",
            AlertSeverity::Warning,
            ContainerAlertCondition::CpuUsagePercent {
                threshold_percent: f32::NAN,
            },
        ),
        ContainerAlertRule::new(
            "negative-memory",
            AlertSeverity::Warning,
            ContainerAlertCondition::MemoryUsagePercent {
                threshold_percent: -1.0,
            },
        ),
    ];
    assert!(evaluate_container_alerts(&invalid_rules, &snapshot).is_empty());
}

#[test]
fn snapshot_ordering_is_deterministic_and_rows_are_bounded() {
    let mut rows = Vec::new();
    for index in (0..300u32).rev() {
        rows.push(entry(
            ContainerRuntime::Docker,
            "local",
            &format!("c{index:04}"),
            Some("web"),
        ));
    }
    let snapshot = ContainerInventorySnapshot::from_sources(
        8_000,
        vec![ContainerSourceSnapshot::observed(
            ContainerRuntime::Docker,
            rows.clone(),
        )],
    );
    assert_eq!(snapshot.total_containers, 300);
    assert_eq!(snapshot.containers.len(), MAX_CONTAINER_INVENTORY_ROWS);
    assert!(snapshot.rows_truncated);
    assert!(
        snapshot
            .containers
            .windows(2)
            .all(|pair| pair[0].identity <= pair[1].identity)
    );
    assert_eq!(snapshot.containers[0].identity.container_id, "c0000");
    assert_eq!(
        snapshot
            .containers
            .last()
            .map(|row| row.identity.container_id.as_str()),
        Some("c0255")
    );

    // Rebuilding from reversed input yields byte-for-byte identical rows.
    rows.reverse();
    let rebuilt = ContainerInventorySnapshot::from_sources(
        8_000,
        vec![ContainerSourceSnapshot::observed(
            ContainerRuntime::Docker,
            rows,
        )],
    );
    assert_eq!(snapshot.containers, rebuilt.containers);

    // Unbounded input under the ceiling is not marked truncated.
    let small = ContainerInventorySnapshot::from_sources(
        8_000,
        vec![ContainerSourceSnapshot::observed(
            ContainerRuntime::Docker,
            vec![entry(ContainerRuntime::Docker, "local", "only", None)],
        )],
    );
    assert!(!small.rows_truncated);
    assert_eq!(small.total_containers, 1);
}

#[test]
fn inventory_and_alert_models_round_trip_through_serde_json() {
    let mut row = entry(ContainerRuntime::Podman, "local", "abc", Some("web"));
    row.state = ContainerField::observed(ContainerRunState::Running);
    row.restart_policy = ContainerField::observed(ContainerRestartPolicy::OnFailure {
        max_retries: Some(3),
    });
    row.owning_app = ContainerField::observed(ContainerOwningApp {
        id: "com.example.web".to_owned(),
        name: Some("Web".to_owned()),
    });
    row.facts.cpu_percent = ContainerField::permission_denied();
    row.facts.memory_usage_bytes = ContainerField::observed(2_048);
    row.facts.memory_limit_bytes = ContainerField::observed(4_096);
    row.facts.network_tx_bytes = ContainerField::daemon_unavailable();

    let snapshot = ContainerInventorySnapshot::from_sources(
        9_000,
        vec![
            ContainerSourceSnapshot::observed(ContainerRuntime::Podman, vec![row]),
            ContainerSourceSnapshot::daemon_unavailable(ContainerRuntime::Docker),
        ],
    );
    let encoded = serde_json::to_string(&snapshot).expect("serialize snapshot");
    let decoded: ContainerInventorySnapshot =
        serde_json::from_str(&encoded).expect("deserialize snapshot");
    assert_eq!(decoded, snapshot);
    assert_eq!(
        decoded.containers[0].facts.cpu_percent,
        ContainerField::permission_denied()
    );
    assert_eq!(
        decoded.containers[0].facts.memory_usage_percent(),
        Some(50.0)
    );

    let rule = ContainerAlertRule::new(
        "cpu-high",
        AlertSeverity::Critical,
        ContainerAlertCondition::CpuUsagePercent {
            threshold_percent: 90.0,
        },
    );
    let rule_json = serde_json::to_string(&rule).expect("serialize rule");
    assert!(rule_json.contains("\"severity\":\"critical\""));
    let decoded_rule: ContainerAlertRule =
        serde_json::from_str(&rule_json).expect("deserialize rule");
    assert_eq!(decoded_rule, rule);

    let condition_json =
        serde_json::to_string(&ContainerAlertCondition::StateNotRunning).expect("condition json");
    let decoded_condition: ContainerAlertCondition =
        serde_json::from_str(&condition_json).expect("deserialize condition");
    assert_eq!(decoded_condition, ContainerAlertCondition::StateNotRunning);

    let facts = evaluate_container_alerts(
        &[ContainerAlertRule::new(
            "not-running",
            AlertSeverity::Warning,
            ContainerAlertCondition::StateNotRunning,
        )],
        &ContainerInventorySnapshot::from_sources(
            9_000,
            vec![ContainerSourceSnapshot::observed(
                ContainerRuntime::Docker,
                vec![{
                    let mut exited = entry(ContainerRuntime::Docker, "local", "x1", None);
                    exited.state = ContainerField::observed(ContainerRunState::Exited);
                    exited
                }],
            )],
        ),
    );
    let fact_json = serde_json::to_string(&facts[0]).expect("serialize fact");
    let decoded_fact: ContainerAlertFact =
        serde_json::from_str(&fact_json).expect("deserialize fact");
    assert_eq!(decoded_fact, facts[0]);
}

#[test]
fn structured_export_tables_encode_typed_missing_and_round_trip() {
    let mut observed = entry(ContainerRuntime::Docker, "local", "abc123", Some("web"));
    observed.state = ContainerField::observed(ContainerRunState::Running);
    observed.restart_policy = ContainerField::observed(ContainerRestartPolicy::Always);
    observed.owning_app = ContainerField::observed(ContainerOwningApp {
        id: "com.example.web".to_owned(),
        name: Some("Web".to_owned()),
    });
    observed.facts.cpu_percent = ContainerField::observed(12.5);
    observed.facts.memory_usage_bytes = ContainerField::observed(1_024);
    observed.facts.memory_limit_bytes = ContainerField::permission_denied();
    observed.facts.network_rx_bytes = ContainerField::daemon_unavailable();
    observed.facts.network_tx_bytes = ContainerField::runtime_absent();
    observed.facts.block_read_bytes = ContainerField::unsupported();
    // restart_count is deliberately left missing.

    let missing = entry(ContainerRuntime::Flatpak, "local", "org.example.App", None);
    let snapshot = ContainerInventorySnapshot::from_sources(
        10_000,
        vec![
            ContainerSourceSnapshot::observed(ContainerRuntime::Docker, vec![observed]),
            ContainerSourceSnapshot::observed(ContainerRuntime::Flatpak, vec![missing]),
        ],
    );
    assert_eq!(CONTAINER_INVENTORY_SCHEMA.id, CONTAINER_INVENTORY_SCHEMA_ID);
    assert_eq!(
        CONTAINER_INVENTORY_SCHEMA.version,
        CONTAINER_INVENTORY_SCHEMA_VERSION
    );

    let table = container_inventory_table(&snapshot).expect("build inventory table");
    assert_eq!(table.len(), 2);
    assert_eq!(table.columns().len(), 16);
    let csv = encode_csv(&table).expect("encode inventory csv");
    assert!(csv.contains("container_id"));
    assert!(csv.contains("abc123"));
    let jsonl = encode_jsonl(&table).expect("encode inventory jsonl");
    let lines: Vec<&str> = jsonl.lines().collect();
    assert_eq!(lines.len(), 3);
    let schema: serde_json::Value = serde_json::from_str(lines[0]).expect("schema line");
    assert_eq!(schema["schema"], "taskforest.jsonl.v1");

    let first: serde_json::Value = serde_json::from_str(lines[1]).expect("docker row");
    assert_eq!(first["values"]["container_id"], "abc123");
    assert_eq!(first["values"]["runtime"], "docker");
    assert_eq!(first["values"]["cpu_percent"], 12.5);
    assert_eq!(first["values"]["memory_usage_bytes"], 1_024);
    assert_eq!(
        first["values"]["memory_limit_bytes"],
        serde_json::Value::Null
    );
    assert_eq!(first["missing"]["memory_limit_bytes"], "permission_denied");
    assert_eq!(first["missing"]["network_rx_bytes"], "external_blocked");
    assert_eq!(first["missing"]["network_tx_bytes"], "unsupported");
    assert_eq!(first["missing"]["block_read_bytes"], "unsupported");
    assert_eq!(first["missing"]["restart_count"], "missing_observation");

    let second: serde_json::Value = serde_json::from_str(lines[2]).expect("flatpak row");
    assert_eq!(second["values"]["container_id"], "org.example.App");
    assert_eq!(second["values"]["runtime"], "flatpak");
    assert_eq!(second["values"]["cpu_percent"], serde_json::Value::Null);
    assert_eq!(second["missing"]["cpu_percent"], "missing_observation");
    assert_eq!(second["values"]["name"], serde_json::Value::Null);
    assert_eq!(second["missing"]["name"], "missing_observation");
}

#[test]
fn alert_fact_export_table_and_history_refs_are_typed_and_stable() {
    let mut row = entry(ContainerRuntime::Docker, "local", "abc", Some("web"));
    row.state = ContainerField::observed(ContainerRunState::Exited);
    row.facts.restart_count = ContainerField::observed(3);
    let snapshot = ContainerInventorySnapshot::from_sources(
        11_000,
        vec![ContainerSourceSnapshot::observed(
            ContainerRuntime::Docker,
            vec![row],
        )],
    );
    let rules = vec![
        ContainerAlertRule::new(
            "restarts",
            AlertSeverity::Warning,
            ContainerAlertCondition::RestartCount { threshold: 3 },
        ),
        ContainerAlertRule::new(
            "down",
            AlertSeverity::Critical,
            ContainerAlertCondition::StateNotRunning,
        ),
    ];
    let facts = evaluate_container_alerts(&rules, &snapshot);
    assert_eq!(facts.len(), 2);

    let table = container_alert_facts_table(&facts).expect("build alert facts table");
    assert_eq!(table.len(), 2);
    assert_eq!(
        CONTAINER_ALERT_FACTS_SCHEMA.id,
        CONTAINER_ALERT_FACTS_SCHEMA_ID
    );
    let jsonl = encode_jsonl(&table).expect("encode alert facts jsonl");
    let lines: Vec<&str> = jsonl.lines().collect();
    assert_eq!(lines.len(), 3);
    let first: serde_json::Value = serde_json::from_str(lines[1]).expect("first alert row");
    assert_eq!(first["values"]["rule_id"], "down");
    assert_eq!(first["values"]["severity"], "critical");
    assert_eq!(first["values"]["metric"], "not_running");
    assert_eq!(first["values"]["observed_state"], "exited");
    assert_eq!(first["values"]["observed_percent"], serde_json::Value::Null);
    let second: serde_json::Value = serde_json::from_str(lines[2]).expect("second alert row");
    assert_eq!(second["values"]["rule_id"], "restarts");
    assert_eq!(second["values"]["observed_count"], 3);
    assert_eq!(second["values"]["threshold_count"], 3);
    assert_eq!(second["values"]["observed_state"], serde_json::Value::Null);
    let csv = encode_csv(&table).expect("encode alert facts csv");
    assert!(csv.contains("observed_state"));
    assert!(csv.contains("exited"));

    let refs = container_history_refs(snapshot.observed_at_ms, &snapshot.containers);
    assert_eq!(refs.len(), ContainerHistoryMetric::ALL.len());
    assert!(refs.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!(
        refs[0].stable_key(),
        container_history_refs(snapshot.observed_at_ms, &snapshot.containers)[0].stable_key()
    );
    assert_eq!(refs[0].observed_at_ms, 11_000);
    let ref_json = serde_json::to_string(&refs[0]).expect("serialize history ref");
    let decoded_ref: ContainerHistoryRecordRef =
        serde_json::from_str(&ref_json).expect("deserialize history ref");
    assert_eq!(decoded_ref, refs[0]);

    // History references are bounded for large inputs.
    let mut many = Vec::new();
    for index in 0..2_000u32 {
        many.push(entry(
            ContainerRuntime::Docker,
            "local",
            &format!("h{index:04}"),
            None,
        ));
    }
    let bounded_refs = container_history_refs(11_000, &many);
    assert_eq!(bounded_refs.len(), MAX_CONTAINER_HISTORY_REFS);
}
