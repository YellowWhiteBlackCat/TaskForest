//! test-intent: behavior
//!
//! Linux read-only container/sandbox inventory fixture parser tests
//! (OPS-0916): Docker/Podman JSON and JSONL fixtures, Flatpak/Snap line facts,
//! cgroup/proc-style path fixtures, typed malformed/missing/unavailable
//! outcomes, bounded input and partial-source integration into core snapshots.
//! All inputs are in-memory fixture strings; no daemon, socket, filesystem or
//! process is touched.

use super::*;
use taskforest_core::core::container_inventory::{
    ContainerField, ContainerFieldAvailability, ContainerInventoryOutcome, ContainerRestartPolicy,
    ContainerRunState, ContainerSourceOutcome,
};

#[test]
fn docker_json_array_fixture_parses_identity_facts_and_owner() {
    let fixture = r#"[
      {
        "Id": "0123456789abcdef0123456789abcdef",
        "Names": ["/web"],
        "State": "running",
        "RestartPolicy": {"Name": "on-failure", "MaximumRetryCount": 5},
        "RestartCount": 2,
        "CpuPercent": 12.5,
        "MemoryUsageBytes": 1048576,
        "MemoryLimitBytes": 2097152,
        "NetworkRxBytes": 100,
        "NetworkTxBytes": 200,
        "BlockReadBytes": 300,
        "BlockWriteBytes": 400,
        "Labels": {
          "com.docker.compose.project": "shop",
          "com.docker.compose.service": "web"
        }
      }
    ]"#;
    let source = parse_container_list_json(ContainerRuntime::Docker, fixture);
    assert_eq!(source.runtime, ContainerRuntime::Docker);
    assert_eq!(source.outcome, ContainerSourceOutcome::Observed);
    assert_eq!(source.containers.len(), 1);
    let row = &source.containers[0];
    assert_eq!(row.identity.runtime, ContainerRuntime::Docker);
    assert_eq!(row.identity.host_scope.as_str(), "local");
    assert_eq!(
        row.identity.container_id,
        "0123456789abcdef0123456789abcdef"
    );
    assert_eq!(row.identity.name.as_deref(), Some("web"));
    assert_eq!(
        row.state,
        ContainerField::observed(ContainerRunState::Running)
    );
    assert_eq!(
        row.restart_policy,
        ContainerField::observed(ContainerRestartPolicy::OnFailure {
            max_retries: Some(5)
        })
    );
    assert_eq!(
        row.owning_app.value().map(|app| app.id.as_str()),
        Some("shop")
    );
    assert_eq!(
        row.owning_app.value().and_then(|app| app.name.as_deref()),
        Some("web")
    );
    assert_eq!(row.facts.cpu_percent, ContainerField::observed(12.5));
    assert_eq!(
        row.facts.memory_usage_bytes,
        ContainerField::observed(1_048_576)
    );
    assert_eq!(
        row.facts.memory_limit_bytes,
        ContainerField::observed(2_097_152)
    );
    assert_eq!(row.facts.network_rx_bytes, ContainerField::observed(100));
    assert_eq!(row.facts.network_tx_bytes, ContainerField::observed(200));
    assert_eq!(row.facts.block_read_bytes, ContainerField::observed(300));
    assert_eq!(row.facts.block_write_bytes, ContainerField::observed(400));
    assert_eq!(row.facts.restart_count, ContainerField::observed(2));
    assert_eq!(row.facts.memory_usage_percent(), Some(50.0));
}

#[test]
fn podman_jsonl_fixture_sorts_rows_and_keeps_same_names_distinct_across_runtimes() {
    let podman_fixture = concat!(
        "{\"id\":\"bbb222\",\"name\":\"web\",\"state\":\"running\",\"cpu_percent\":1.5}\n",
        "{\"id\":\"aaa111\",\"name\":\"api\",\"state\":\"exited\"}\n"
    );
    let podman = parse_container_list_json(ContainerRuntime::Podman, podman_fixture);
    assert_eq!(podman.outcome, ContainerSourceOutcome::Observed);
    assert_eq!(podman.containers.len(), 2);
    assert_eq!(podman.containers[0].identity.container_id, "aaa111");
    assert_eq!(podman.containers[1].identity.container_id, "bbb222");
    assert_eq!(
        podman.containers[0].state,
        ContainerField::observed(ContainerRunState::Exited)
    );

    let docker_fixture = r#"[{"id":"ddd444","name":"web","state":"running"}]"#;
    let docker = parse_container_list_json(ContainerRuntime::Docker, docker_fixture);
    let snapshot = inventory_snapshot_from_sources(1_000, vec![podman, docker]);
    assert_eq!(
        snapshot.outcome(),
        ContainerInventoryOutcome::Observed { container_count: 3 }
    );
    let web_rows: Vec<_> = snapshot
        .containers
        .iter()
        .filter(|row| row.identity.name.as_deref() == Some("web"))
        .collect();
    assert_eq!(web_rows.len(), 2);
    assert_ne!(
        web_rows[0].identity.stable_key(),
        web_rows[1].identity.stable_key()
    );
    assert_ne!(web_rows[0].identity.runtime, web_rows[1].identity.runtime);
}

#[test]
fn missing_json_fields_stay_typed_missing_and_never_zero() {
    let fixture = r#"[{"id":"onlyid","state":"running","cpu_percent":null}]"#;
    let source = parse_container_list_json(ContainerRuntime::Docker, fixture);
    assert_eq!(source.outcome, ContainerSourceOutcome::Observed);
    let row = &source.containers[0];
    assert_eq!(row.identity.name, None);
    assert_eq!(
        row.facts.cpu_percent.availability(),
        ContainerFieldAvailability::Missing
    );
    assert_eq!(row.facts.cpu_percent.value(), None);
    assert_eq!(
        row.facts.memory_usage_bytes.availability(),
        ContainerFieldAvailability::Missing
    );
    assert_eq!(row.facts.memory_usage_bytes.value(), None);
    assert_eq!(row.facts.network_rx_bytes.value(), None);
    assert_eq!(row.facts.network_tx_bytes.value(), None);
    assert_eq!(row.facts.block_read_bytes.value(), None);
    assert_eq!(row.facts.block_write_bytes.value(), None);
    assert_eq!(row.facts.restart_count.value(), None);
    assert_eq!(row.facts.memory_usage_percent(), None);
    assert_eq!(row.restart_policy, ContainerField::missing());
    assert_eq!(row.owning_app, ContainerField::missing());
    assert_eq!(
        row.state,
        ContainerField::observed(ContainerRunState::Running)
    );
}

#[test]
fn malformed_json_is_typed_malformed_and_empty_json_array_is_observed_empty() {
    let malformed = parse_container_list_json(ContainerRuntime::Docker, "[{not json");
    assert_eq!(malformed.outcome, ContainerSourceOutcome::Malformed);
    assert!(malformed.containers.is_empty());

    let empty_payload = parse_container_list_json(ContainerRuntime::Docker, "   \n");
    assert_eq!(empty_payload.outcome, ContainerSourceOutcome::Malformed);

    let wrong_shape = parse_container_list_json(ContainerRuntime::Docker, "\"not-a-container\"");
    assert_eq!(wrong_shape.outcome, ContainerSourceOutcome::Malformed);

    let observed_empty = parse_container_list_json(ContainerRuntime::Docker, "[]");
    assert_eq!(
        observed_empty.outcome,
        ContainerSourceOutcome::ObservedEmpty
    );
    assert!(observed_empty.containers.is_empty());
    assert_ne!(observed_empty.outcome, ContainerSourceOutcome::Malformed);
}

#[test]
fn malformed_rows_make_a_source_partial_or_malformed_not_empty() {
    let partial_fixture = r#"[{"id":"good","state":"running"},{"id":"","state":"running"}]"#;
    let partial = parse_container_list_json(ContainerRuntime::Docker, partial_fixture);
    assert_eq!(
        partial.outcome,
        ContainerSourceOutcome::Partial(FailureKind::ProviderFault)
    );
    assert_eq!(partial.containers.len(), 1);
    assert_eq!(partial.containers[0].identity.container_id, "good");

    let missing_id = parse_container_list_json(
        ContainerRuntime::Docker,
        r#"[{"name":"no-id","state":"running"}]"#,
    );
    assert_eq!(missing_id.outcome, ContainerSourceOutcome::Malformed);

    let bad_number = parse_container_list_json(
        ContainerRuntime::Docker,
        r#"[{"id":"x","cpu_percent":"fast"}]"#,
    );
    assert_eq!(bad_number.outcome, ContainerSourceOutcome::Malformed);

    let negative = parse_container_list_json(
        ContainerRuntime::Docker,
        r#"[{"id":"x","cpu_percent":-1.0}]"#,
    );
    assert_eq!(negative.outcome, ContainerSourceOutcome::Malformed);

    let mixed_valid = parse_container_list_json(
        ContainerRuntime::Docker,
        concat!(
            "{\"id\":\"good\",\"state\":\"running\"}\n",
            "{\"id\":\"\",\"state\":\"running\"}\n"
        ),
    );
    assert_eq!(
        mixed_valid.outcome,
        ContainerSourceOutcome::Partial(FailureKind::ProviderFault)
    );
    assert_eq!(mixed_valid.containers.len(), 1);
}

#[test]
fn oversized_fixture_input_is_rejected_as_typed_malformed() {
    let oversized = " ".repeat(MAX_CONTAINER_FIXTURE_BYTES + 1);
    let json = parse_container_list_json(ContainerRuntime::Docker, &oversized);
    assert_eq!(json.outcome, ContainerSourceOutcome::Malformed);
    let sandbox = parse_sandbox_facts(ContainerRuntime::Flatpak, &oversized);
    assert_eq!(sandbox.outcome, ContainerSourceOutcome::Malformed);
    let cgroup = parse_cgroup_path_fixture(ContainerRuntime::Docker, &oversized);
    assert_eq!(cgroup.outcome, ContainerSourceOutcome::Malformed);
}

#[test]
fn flatpak_sandbox_facts_fixture_distinguishes_running_installed_and_missing() {
    let fixture = concat!(
        "# flatpak ps / list fixture\n",
        "org.mozilla.firefox state=running name=Firefox cpu_percent=3.5 ",
        "memory_usage_bytes=52428800 memory_limit_bytes=104857600\n",
        "org.gnome.Calculator state=installed name=Calculator\n"
    );
    let source = parse_sandbox_facts(ContainerRuntime::Flatpak, fixture);
    assert_eq!(source.runtime, ContainerRuntime::Flatpak);
    assert_eq!(source.outcome, ContainerSourceOutcome::Observed);
    assert_eq!(source.containers.len(), 2);

    let calculator = &source.containers[0];
    assert_eq!(calculator.identity.container_id, "org.gnome.Calculator");
    assert_eq!(calculator.identity.runtime, ContainerRuntime::Flatpak);
    assert_eq!(
        calculator.state,
        ContainerField::observed(ContainerRunState::Stopped)
    );
    assert_eq!(
        calculator.owning_app.value().map(|app| app.id.as_str()),
        Some("org.gnome.Calculator")
    );
    assert_eq!(
        calculator.facts.cpu_percent.availability(),
        ContainerFieldAvailability::Missing
    );
    assert_eq!(calculator.facts.cpu_percent.value(), None);

    let firefox = &source.containers[1];
    assert_eq!(firefox.identity.container_id, "org.mozilla.firefox");
    assert_eq!(firefox.identity.name.as_deref(), Some("Firefox"));
    assert_eq!(
        firefox.state,
        ContainerField::observed(ContainerRunState::Running)
    );
    assert_eq!(firefox.facts.cpu_percent, ContainerField::observed(3.5));
    assert_eq!(
        firefox.facts.memory_usage_bytes,
        ContainerField::observed(52_428_800)
    );
    assert_eq!(
        firefox.facts.memory_limit_bytes,
        ContainerField::observed(104_857_600)
    );
    assert_eq!(
        firefox
            .owning_app
            .value()
            .and_then(|app| app.name.as_deref()),
        Some("Firefox")
    );
    assert_eq!(firefox.facts.network_rx_bytes.value(), None);
}

#[test]
fn snap_sandbox_facts_fixture_and_typed_unavailable_outcomes() {
    let fixture = "firefox state=running name=Firefox\n";
    let snap = parse_sandbox_facts(ContainerRuntime::Snap, fixture);
    assert_eq!(snap.outcome, ContainerSourceOutcome::Observed);
    assert_eq!(snap.containers.len(), 1);
    assert_eq!(snap.containers[0].identity.runtime, ContainerRuntime::Snap);
    assert_eq!(snap.containers[0].identity.container_id, "firefox");

    let empty = parse_sandbox_facts(ContainerRuntime::Snap, "# nothing installed\n\n");
    assert_eq!(empty.outcome, ContainerSourceOutcome::ObservedEmpty);

    let unsupported = parse_sandbox_facts(ContainerRuntime::Docker, fixture);
    assert_eq!(unsupported.outcome, ContainerSourceOutcome::Unsupported);

    let malformed = parse_sandbox_facts(
        ContainerRuntime::Flatpak,
        "org.example.App cpu_percent=not-a-number\n",
    );
    assert_eq!(malformed.outcome, ContainerSourceOutcome::Malformed);

    let malformed_token =
        parse_sandbox_facts(ContainerRuntime::Flatpak, "org.example.App broken\n");
    assert_eq!(malformed_token.outcome, ContainerSourceOutcome::Malformed);

    let partial = parse_sandbox_facts(
        ContainerRuntime::Flatpak,
        "org.example.Good state=running\norg.example.Bad cpu_percent=fast\n",
    );
    assert_eq!(
        partial.outcome,
        ContainerSourceOutcome::Partial(FailureKind::ProviderFault)
    );
    assert_eq!(partial.containers.len(), 1);
    assert_eq!(
        partial.containers[0].identity.container_id,
        "org.example.Good"
    );
}

#[test]
fn cgroup_path_fixture_maps_runtime_identity_and_ignores_host_cgroups() {
    let fixture = concat!(
        "0::/system.slice/docker-0123456789abcdef0123456789abcdef.scope\n",
        "0::/user.slice/user-1000.slice/user@1000.service/app.slice/",
        "libpod-fedcba0987654321fedcba0987654321.scope\n",
        "0::/user.slice/user-1000.slice/user@1000.service/app.slice/",
        "app-flatpak-org.mozilla.firefox-12345.scope\n",
        "0::/user.slice/user-1000.slice/snap.discord.discord-1234.scope\n",
        "0::/user.slice/user-1000.slice/session-2.scope\n"
    );
    let docker = parse_cgroup_path_fixture(ContainerRuntime::Docker, fixture);
    assert_eq!(docker.outcome, ContainerSourceOutcome::Observed);
    assert_eq!(docker.containers.len(), 1);
    assert_eq!(docker.containers[0].identity.container_id, "0123456789ab");
    assert_eq!(
        docker.containers[0].facts.cpu_percent.availability(),
        ContainerFieldAvailability::Missing
    );
    assert_eq!(docker.containers[0].facts.memory_usage_bytes.value(), None);

    let podman = parse_cgroup_path_fixture(ContainerRuntime::Podman, fixture);
    assert_eq!(podman.containers.len(), 1);
    assert_eq!(podman.containers[0].identity.container_id, "fedcba098765");

    let flatpak = parse_cgroup_path_fixture(ContainerRuntime::Flatpak, fixture);
    assert_eq!(flatpak.containers.len(), 1);
    assert_eq!(
        flatpak.containers[0].identity.container_id,
        "org.mozilla.firefox"
    );
    assert_eq!(
        flatpak.containers[0].identity.name.as_deref(),
        Some("org.mozilla.firefox")
    );

    let snap = parse_cgroup_path_fixture(ContainerRuntime::Snap, fixture);
    assert_eq!(snap.containers.len(), 1);
    assert_eq!(snap.containers[0].identity.container_id, "discord");

    // A fixture without any container of the requested runtime is an observed
    // empty list, not malformed.
    let none_for_snap = parse_cgroup_path_fixture(
        ContainerRuntime::Snap,
        "0::/system.slice/docker-0123456789abcdef0123456789abcdef.scope\n",
    );
    assert_eq!(none_for_snap.outcome, ContainerSourceOutcome::ObservedEmpty);
}

#[test]
fn cgroup_path_fixture_reports_malformed_partial_and_unsupported() {
    let malformed =
        parse_cgroup_path_fixture(ContainerRuntime::Docker, "0::/system.slice/docker-.scope\n");
    assert_eq!(malformed.outcome, ContainerSourceOutcome::Malformed);
    assert!(malformed.containers.is_empty());

    let partial = parse_cgroup_path_fixture(
        ContainerRuntime::Docker,
        concat!(
            "0::/system.slice/docker-0123456789abcdef0123456789abcdef.scope\n",
            "0::/system.slice/docker-.scope\n"
        ),
    );
    assert_eq!(
        partial.outcome,
        ContainerSourceOutcome::Partial(FailureKind::ProviderFault)
    );
    assert_eq!(partial.containers.len(), 1);

    let unsupported = parse_cgroup_path_fixture(ContainerRuntime::Other, "0::/any/path\n");
    assert_eq!(unsupported.outcome, ContainerSourceOutcome::Unsupported);
}

#[test]
fn fixture_failures_stay_distinct_and_combine_into_partial_sources() {
    let docker = parse_container_list_json(
        ContainerRuntime::Docker,
        r#"[{"id":"web1","name":"web","state":"running","cpu_percent":5.0}]"#,
    );
    let podman = fixture_failure_source(
        ContainerRuntime::Podman,
        ContainerFixtureFailure::DaemonUnavailable,
    );
    let snap = fixture_failure_source(
        ContainerRuntime::Snap,
        ContainerFixtureFailure::PermissionDenied,
    );
    let flatpak = fixture_failure_source(
        ContainerRuntime::Flatpak,
        ContainerFixtureFailure::RuntimeAbsent,
    );
    let crio = fixture_failure_source(ContainerRuntime::Crio, ContainerFixtureFailure::Unsupported);
    assert_eq!(podman.outcome, ContainerSourceOutcome::DaemonUnavailable);
    assert_eq!(snap.outcome, ContainerSourceOutcome::PermissionDenied);
    assert_eq!(flatpak.outcome, ContainerSourceOutcome::RuntimeAbsent);
    assert_eq!(crio.outcome, ContainerSourceOutcome::Unsupported);
    assert!(podman.containers.is_empty());
    assert!(snap.containers.is_empty());
    assert!(flatpak.containers.is_empty());
    assert!(crio.containers.is_empty());

    let snapshot =
        inventory_snapshot_from_sources(12_000, vec![snap, docker, podman, flatpak, crio]);
    assert_eq!(snapshot.observed_at_ms, 12_000);
    assert_eq!(
        snapshot.outcome(),
        ContainerInventoryOutcome::Partial {
            container_count: 1,
            failed_sources: 4,
        }
    );
    assert_eq!(snapshot.containers.len(), 1);
    assert_eq!(
        snapshot.containers[0].identity.runtime,
        ContainerRuntime::Docker
    );
    // Sources sort deterministically by runtime rank.
    let runtimes: Vec<_> = snapshot
        .sources
        .iter()
        .map(|source| source.runtime)
        .collect();
    assert_eq!(
        runtimes,
        vec![
            ContainerRuntime::Docker,
            ContainerRuntime::Podman,
            ContainerRuntime::Crio,
            ContainerRuntime::Flatpak,
            ContainerRuntime::Snap,
        ]
    );
}
