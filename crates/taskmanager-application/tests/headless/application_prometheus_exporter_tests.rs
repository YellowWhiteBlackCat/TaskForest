//! Behavioral tests for the OPS-0901 Prometheus/OpenMetrics exporter slice.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

use taskforest_core::core::DiagnosticEvidenceState;
use taskforest_core::core::metrics::{DiskMetrics, NetworkMetrics, SystemSnapshot};

use super::*;

fn observed_snapshot(timestamp_ms: u64) -> ExporterSnapshot {
    let mut snapshot = ExporterSnapshot::default();
    snapshot.timestamp_ms = Some(timestamp_ms);
    snapshot.cpu_usage_percent = ExporterObservation::observed(25.5);
    snapshot.memory_used_bytes = ExporterObservation::observed(4096);
    snapshot.memory_total_bytes = ExporterObservation::observed(8192);
    snapshot.swap_used_bytes = ExporterObservation::observed(128);
    snapshot.swap_total_bytes = ExporterObservation::observed(256);
    snapshot.load_average = ExporterLoadAverage {
        one_minute: ExporterObservation::observed(0.5),
        five_minutes: ExporterObservation::observed(1.5),
        fifteen_minutes: ExporterObservation::observed(2.5),
    };
    snapshot.disks = vec![ExporterDiskSnapshot {
        slot: 0,
        capacity_bytes: ExporterObservation::observed(100_000),
        available_bytes: ExporterObservation::observed(75_000),
        read_bytes_per_second: ExporterObservation::observed(1_000),
        write_bytes_per_second: ExporterObservation::observed(2_000),
    }];
    snapshot.networks = vec![ExporterNetworkSnapshot {
        slot: 0,
        total_rx_bytes: ExporterObservation::observed(42_000),
        total_tx_bytes: ExporterObservation::observed(17_000),
        rx_bytes_per_second: ExporterObservation::observed(800),
        tx_bytes_per_second: ExporterObservation::observed(300),
    }];
    snapshot.process_count = ExporterObservation::observed(64);
    snapshot.thread_count = ExporterObservation::observed(128);
    snapshot
}

#[test]
fn schema_version_and_metric_catalogue_are_stable() {
    assert_eq!(PROMETHEUS_EXPORTER_SCHEMA_VERSION, 1);
    assert_eq!(PROMETHEUS_EXPORTER_SCHEMA_ID, "taskforest.prometheus.v1");
    let names: BTreeSet<&str> = PROMETHEUS_METRIC_SCHEMA
        .iter()
        .map(|schema| schema.name)
        .collect();
    assert_eq!(names.len(), PROMETHEUS_METRIC_SCHEMA.len());
    assert!(names.contains(&METRIC_EXPORTER_INFO));
    assert!(names.contains(&METRIC_CPU_USAGE_PERCENT));
    assert!(names.contains(&METRIC_MEMORY_USED_BYTES));
    assert!(names.contains(&METRIC_MEMORY_TOTAL_BYTES));
    assert!(names.contains(&METRIC_SWAP_USED_BYTES));
    assert!(names.contains(&METRIC_SWAP_TOTAL_BYTES));
    assert!(names.contains(&METRIC_LOAD_AVERAGE));
    assert!(names.contains(&METRIC_DISK_CAPACITY_BYTES));
    assert!(names.contains(&METRIC_DISK_AVAILABLE_BYTES));
    assert!(names.contains(&METRIC_NETWORK_RECEIVE_BYTES_TOTAL));
    assert!(names.contains(&METRIC_NETWORK_TRANSMIT_BYTES_TOTAL));
    assert!(names.contains(&METRIC_PROCESS_COUNT));
    assert!(names.contains(&METRIC_THREAD_COUNT));
    assert!(names.contains(&METRIC_METRIC_UNAVAILABLE));
    for schema in PROMETHEUS_METRIC_SCHEMA {
        assert!(!schema.help.is_empty());
        assert!(!schema.unit.stable_code().is_empty());
        match schema.metric_type {
            MetricType::Gauge | MetricType::Counter => {}
        }
        for label in schema.labels {
            assert_eq!(label.class, LabelClass::Safe, "{}", schema.name);
        }
    }
}

#[test]
fn info_metric_is_rendered_with_schema_identity() {
    let rendered = render_exporter(
        &observed_snapshot(1_700_000_000_000),
        ExporterFormat::Prometheus,
    )
    .expect("render succeeds");
    assert!(
        rendered.text.contains(
            "# HELP taskforest_exporter_info Exporter schema identity; value is always 1."
        )
    );
    assert!(
        rendered
            .text
            .contains("# TYPE taskforest_exporter_info gauge")
    );
    assert!(
        rendered.text.contains(
            "taskforest_exporter_info{schema=\"taskforest.prometheus.v1\",version=\"1\"} 1"
        )
    );
    assert!(
        rendered
            .text
            .contains("taskforest_snapshot_timestamp_seconds 1700000000")
    );
    assert_eq!(
        rendered.ledger.schema_version,
        PROMETHEUS_EXPORTER_SCHEMA_VERSION
    );
}

#[test]
fn gauge_and_counter_types_and_values_are_rendered() {
    let rendered = render_exporter(
        &observed_snapshot(1_700_000_000_000),
        ExporterFormat::Prometheus,
    )
    .expect("render succeeds");
    assert!(
        rendered
            .text
            .contains("# TYPE taskforest_cpu_usage_percent gauge")
    );
    assert!(rendered.text.contains("taskforest_cpu_usage_percent 25.5"));
    assert!(
        rendered
            .text
            .contains("# TYPE taskforest_network_receive_bytes_total counter")
    );
    assert!(
        rendered
            .text
            .contains("taskforest_network_receive_bytes_total{device=\"iface_0\"} 42000")
    );
    assert!(
        rendered
            .text
            .contains("# TYPE taskforest_network_receive_bytes_per_second gauge")
    );
    assert!(
        rendered
            .text
            .contains("taskforest_network_receive_bytes_per_second{device=\"iface_0\"} 800")
    );
}

#[test]
fn missing_observations_are_never_rendered_as_zero() {
    let rendered = render_exporter(&ExporterSnapshot::default(), ExporterFormat::Prometheus)
        .expect("render succeeds");
    assert!(!rendered.text.contains("taskforest_cpu_usage_percent 0"));
    assert!(!rendered.text.contains("taskforest_memory_used_bytes 0"));
    assert!(!rendered.text.contains("taskforest_process_count 0"));
    assert!(rendered.text.contains(
        "taskforest_metric_unavailable{metric=\"taskforest_cpu_usage_percent\",subject=\"host\",reason=\"missing_observation\"} 1"
    ));
}

#[test]
fn unavailable_reasons_remain_typed_and_distinct() {
    let mut snapshot = ExporterSnapshot::default();
    snapshot.timestamp_ms = Some(1_700_000_000_000);
    snapshot.cpu_usage_percent =
        ExporterObservation::unavailable(DiagnosticEvidenceState::PermissionDenied);
    snapshot.memory_used_bytes =
        ExporterObservation::unavailable(DiagnosticEvidenceState::Unsupported);
    snapshot.memory_total_bytes =
        ExporterObservation::unavailable(DiagnosticEvidenceState::ExternalBlocked);
    snapshot.swap_used_bytes =
        ExporterObservation::unavailable(DiagnosticEvidenceState::MissingObservation);
    let rendered = render_exporter(&snapshot, ExporterFormat::Prometheus).expect("render succeeds");
    assert!(rendered.text.contains(
        "taskforest_metric_unavailable{metric=\"taskforest_cpu_usage_percent\",subject=\"host\",reason=\"permission_denied\"} 1"
    ));
    assert!(rendered.text.contains(
        "taskforest_metric_unavailable{metric=\"taskforest_memory_used_bytes\",subject=\"host\",reason=\"unsupported\"} 1"
    ));
    assert!(rendered.text.contains(
        "taskforest_metric_unavailable{metric=\"taskforest_memory_total_bytes\",subject=\"host\",reason=\"external_blocked\"} 1"
    ));
    assert!(rendered.text.contains(
        "taskforest_metric_unavailable{metric=\"taskforest_swap_used_bytes\",subject=\"host\",reason=\"missing_observation\"} 1"
    ));
}

#[test]
fn non_finite_observations_do_not_reach_text_as_nan_or_infinity() {
    let mut snapshot = ExporterSnapshot::default();
    snapshot.timestamp_ms = Some(1_700_000_000_000);
    snapshot.cpu_usage_percent = ExporterObservation::observed(f32::NAN);
    snapshot.memory_used_bytes = ExporterObservation::observed(u64::MAX);
    let rendered = render_exporter(&snapshot, ExporterFormat::Prometheus).expect("render succeeds");
    assert!(!rendered.text.contains("NaN"));
    assert!(
        !rendered.text.lines().any(|line| line.ends_with(" NaN")
            || line.ends_with(" inf")
            || line.ends_with(" -inf"))
    );
    assert!(rendered.text.contains(
        "taskforest_metric_unavailable{metric=\"taskforest_cpu_usage_percent\",subject=\"host\",reason=\"missing_observation\"} 1"
    ));
}

#[test]
fn non_finite_sample_values_fail_closed() {
    let family = MetricFamily::new(&SCHEMA_CPU_USAGE_PERCENT, vec![MetricSample::new(f64::NAN)]);
    let rendered = render_metric_families(&[family], &ExporterRenderOptions::default());
    assert_eq!(
        rendered,
        Err(ExporterRenderError::NonFiniteValue {
            metric: METRIC_CPU_USAGE_PERCENT
        })
    );
}

#[test]
fn negative_counter_values_fail_closed() {
    let family = MetricFamily::new(
        &SCHEMA_NETWORK_RECEIVE_BYTES_TOTAL,
        vec![MetricSample::new(-1.0)],
    );
    let rendered = render_metric_families(&[family], &ExporterRenderOptions::default());
    assert_eq!(
        rendered,
        Err(ExporterRenderError::NegativeCounterValue {
            metric: METRIC_NETWORK_RECEIVE_BYTES_TOTAL
        })
    );
}

#[test]
fn label_and_help_values_are_escaped() {
    assert_eq!(escape_label_value(r#"a\"b"#), r#"a\\\"b"#);
    assert_eq!(escape_label_value("line\nbreak"), "line\\nbreak");
    assert_eq!(escape_help("back\\slash"), "back\\\\slash");
    let family = MetricFamily::new(
        &SCHEMA_LOAD_AVERAGE,
        vec![MetricSample::new(1.0).with_label("window", r#"x"y\n"#)],
    );
    let rendered = render_metric_families(&[family], &ExporterRenderOptions::default())
        .expect("render succeeds");
    assert!(
        rendered
            .text
            .contains("taskforest_load_average{window=\"x\\\"y\\\\n\"} 1")
    );
}

#[test]
fn rendering_is_deterministic_and_family_order_is_canonical() {
    let snapshot = observed_snapshot(1_700_000_000_000);
    let first = render_exporter(&snapshot, ExporterFormat::Prometheus).expect("render succeeds");
    let second = render_exporter(&snapshot, ExporterFormat::Prometheus).expect("render succeeds");
    assert_eq!(first.text, second.text);
    let disk_type = first
        .text
        .find("# TYPE taskforest_disk_capacity_bytes")
        .unwrap();
    let network_type = first
        .text
        .find("# TYPE taskforest_network_receive_bytes_total")
        .unwrap();
    assert!(disk_type < network_type);
}

#[test]
fn series_cap_truncates_and_reports_omitted_series() {
    let samples = (0..30)
        .map(|index| MetricSample::new(index as f64).with_label("device", format!("disk_{index}")))
        .collect::<Vec<_>>();
    let family = MetricFamily::new(&SCHEMA_DISK_CAPACITY_BYTES, samples);
    let options = ExporterRenderOptions {
        format: ExporterFormat::Prometheus,
        policy: ExporterRedactionPolicy::default(),
        limits: ExporterLimits {
            max_series: 5,
            max_output_bytes: MAX_EXPORTER_OUTPUT_BYTES,
        },
    };
    let rendered = render_metric_families(&[family], &options).expect("render succeeds");
    assert_eq!(rendered.ledger.series_rendered, 5);
    assert_eq!(rendered.ledger.series_omitted, 25);
    assert!(rendered.ledger.truncated);
    let sample_lines = rendered
        .text
        .lines()
        .filter(|line| line.starts_with("taskforest_disk_capacity_bytes{"))
        .count();
    assert_eq!(sample_lines, 5);
}

#[test]
fn output_byte_limit_fails_closed() {
    let family = MetricFamily::new(
        &SCHEMA_LOAD_AVERAGE,
        vec![MetricSample::new(1.0).with_label("window", "1m")],
    );
    let options = ExporterRenderOptions {
        limits: ExporterLimits {
            max_series: 10,
            max_output_bytes: 8,
        },
        ..ExporterRenderOptions::default()
    };
    let rendered = render_metric_families(&[family], &options);
    assert_eq!(
        rendered,
        Err(ExporterRenderError::OutputTooLarge { limit_bytes: 8 })
    );
}

#[test]
fn openmetrics_exposes_eof_while_prometheus_does_not() {
    let open = render_exporter(
        &observed_snapshot(1_700_000_000_000),
        ExporterFormat::OpenMetrics,
    )
    .expect("render succeeds");
    assert!(open.text.ends_with("# EOF\n"));
    let prometheus = render_exporter(
        &observed_snapshot(1_700_000_000_000),
        ExporterFormat::Prometheus,
    )
    .expect("render succeeds");
    assert!(!prometheus.text.contains("# EOF"));
}

#[test]
fn default_redaction_denies_every_sensitive_label_class() {
    let policy = ExporterRedactionPolicy::default();
    for class in SensitiveFieldClass::ALL {
        assert!(!policy.allows(class), "{}", class.stable_code());
    }
    assert_eq!(
        policy,
        ExporterRedactionPolicy::default_excludes_sensitive()
    );
}

#[test]
fn renderer_rejects_undeclared_and_sensitive_labels() {
    let undeclared = MetricFamily::new(
        &SCHEMA_CPU_USAGE_PERCENT,
        vec![MetricSample::new(1.0).with_label("secret_user", "alice")],
    );
    let rendered = render_metric_families(&[undeclared], &ExporterRenderOptions::default());
    assert_eq!(
        rendered,
        Err(ExporterRenderError::UndeclaredLabel {
            metric: METRIC_CPU_USAGE_PERCENT,
            label: "secret_user"
        })
    );

    const SENSITIVE_LABELS: &[LabelPolicy] = &[LabelPolicy {
        name: "hostname",
        class: LabelClass::Sensitive(SensitiveFieldClass::Hostnames),
    }];
    static SENSITIVE_SCHEMA: MetricSchema = MetricSchema {
        name: "taskforest_test_host",
        help: "Sensitive test schema.",
        unit: MetricUnit::Info,
        metric_type: MetricType::Gauge,
        labels: SENSITIVE_LABELS,
    };
    let sensitive = MetricFamily::new(
        &SENSITIVE_SCHEMA,
        vec![MetricSample::new(1.0).with_label("hostname", "workstation")],
    );
    let rendered = render_metric_families(&[sensitive], &ExporterRenderOptions::default());
    assert_eq!(
        rendered,
        Err(ExporterRenderError::SensitiveLabelDenied {
            metric: "taskforest_test_host",
            label: "hostname"
        })
    );
}

#[test]
fn sensitive_system_snapshot_fields_never_reach_output() {
    let mut disk = DiskMetrics::new("secret-disk");
    disk.name = "secret-disk".to_owned();
    disk.mount_point = "/home/<user>/secret".to_owned();
    disk.model = "secret-model".to_owned();
    disk.serial = Some("secret-serial".to_owned());
    disk.fs_type = "secret-fs".to_owned();
    let mut network = NetworkMetrics::new("secret-iface");
    network.interface_name = Arc::from("secret-iface");
    network.device_id = Arc::from("secret-device");
    network.ipv4_addr = Some(Arc::from("192.168.1.50"));
    network.ipv6_addr = Some(Arc::from("fd00::secret"));
    network.mac_addr = Some(Arc::from("aa:bb:cc:dd:ee:ff"));
    let mut snapshot = SystemSnapshot::default();
    snapshot.timestamp_ms = 1_700_000_000_000;
    snapshot.disks.push(disk);
    snapshot.networks.push(network);
    let exporter_snapshot = ExporterSnapshot::from_system_snapshot(&snapshot);
    let rendered =
        render_exporter(&exporter_snapshot, ExporterFormat::Prometheus).expect("render succeeds");
    for secret in [
        "secret-disk",
        "/home/<user>/secret",
        "secret-model",
        "secret-serial",
        "secret-fs",
        "secret-iface",
        "secret-device",
        "192.168.1.50",
        "fd00::secret",
        "aa:bb:cc:dd:ee:ff",
    ] {
        assert!(!rendered.text.contains(secret), "leaked {secret}");
    }
}

#[test]
fn config_defaults_to_disabled_and_requires_explicit_consent() {
    let config = ExporterConfig::default();
    assert!(!config.is_enabled());
    assert_eq!(config.consent(), ExporterConsent::NotGranted);
    assert_eq!(exporter_readiness(&config), ExporterReadiness::Disabled);
    assert_eq!(
        decide_scrape(&config, 0, None),
        ExporterScrapeDecision::Disabled
    );
    assert!(config.validate().is_ok());

    let enabled_without_consent = ExporterConfig::default().with_enabled(true);
    assert_eq!(
        enabled_without_consent.validate(),
        Err(ExporterConfigError::ConsentRequired)
    );
    assert_eq!(
        exporter_readiness(&enabled_without_consent),
        ExporterReadiness::Invalid(ExporterConfigError::ConsentRequired)
    );
    assert_eq!(
        decide_scrape(&enabled_without_consent, 0, None),
        ExporterScrapeDecision::NotReady(ExporterConfigError::ConsentRequired)
    );

    assert!(
        ExporterConfig::default()
            .with_consent(ExporterConsent::ExplicitLoopbackReadOnly)
            .with_enabled(true)
            .validate()
            .is_ok()
    );
    let enabled = ExporterConfig::default()
        .enable_with_consent()
        .expect("enable succeeds");
    assert!(enabled.is_enabled());
    assert_eq!(exporter_readiness(&enabled), ExporterReadiness::Ready);
    assert_eq!(
        decide_scrape(&enabled, 0, None),
        ExporterScrapeDecision::Serve
    );
}

#[test]
fn bind_validation_rejects_non_loopback_and_hostnames() {
    assert!(
        validate_exporter_bind_address(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 9464))
            .is_ok()
    );
    assert!(
        validate_exporter_bind_address(SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 9464))
            .is_ok()
    );

    for invalid in [
        "0.0.0.0:9464",
        "[::]:9464",
        "192.168.1.10:9464",
        "10.0.0.5:9464",
    ] {
        let address: SocketAddr = invalid.parse().expect("valid socket addr");
        assert_eq!(
            validate_exporter_bind_address(address),
            Err(ExporterConfigError::NonLoopbackBind),
            "{invalid}"
        );
    }

    for invalid in ["localhost:9464", "example.com:9464", "127.0.0.1"] {
        assert_eq!(
            parse_exporter_bind_address(invalid),
            Err(ExporterConfigError::InvalidBindAddress),
            "{invalid}"
        );
    }

    assert_eq!(
        parse_exporter_bind_address("0.0.0.0:9464"),
        Err(ExporterConfigError::NonLoopbackBind)
    );
}

#[test]
fn bearer_token_is_never_logged_and_authorization_is_enforced() {
    let config = ExporterConfig::default()
        .with_bearer_token("super-secret-token")
        .expect("valid token accepted")
        .enable_with_consent()
        .expect("enabled");
    assert!(config.has_bearer_token());
    let debug = format!("{config:?}");
    assert!(!debug.contains("super-secret-token"));
    assert!(debug.contains("<redacted>"));

    assert_eq!(
        decide_scrape(&config, 0, None),
        ExporterScrapeDecision::Unauthorized
    );
    assert_eq!(
        decide_scrape(&config, 0, Some("wrong-token")),
        ExporterScrapeDecision::Unauthorized
    );
    assert_eq!(
        decide_scrape(&config, 0, Some("super-secret-token")),
        ExporterScrapeDecision::Serve
    );

    for invalid in [
        String::new(),
        "has space".to_owned(),
        "new\nline".to_owned(),
        "x".repeat(MAX_EXPORTER_BEARER_TOKEN_CHARS + 1),
    ] {
        assert_eq!(
            ExporterBearerToken::new(invalid),
            Err(ExporterConfigError::InvalidBearerToken)
        );
    }
}

#[test]
fn scrape_concurrency_budget_is_a_pure_decision() {
    let enabled = ExporterConfig::default()
        .with_max_concurrent_scrapes(2)
        .enable_with_consent()
        .expect("enabled");
    assert_eq!(
        decide_scrape(&enabled, 2, None),
        ExporterScrapeDecision::Busy {
            in_flight: 2,
            limit: 2
        }
    );
    assert_eq!(
        decide_scrape(&enabled, 1, None),
        ExporterScrapeDecision::Serve
    );
    assert_eq!(
        ExporterConfig::default()
            .with_max_concurrent_scrapes(0)
            .validate(),
        Err(ExporterConfigError::InvalidMaxConcurrentScrapes)
    );
    assert_eq!(
        ExporterConfig::default()
            .with_max_concurrent_scrapes(MAX_EXPORTER_CONCURRENT_SCRAPES + 1)
            .validate(),
        Err(ExporterConfigError::InvalidMaxConcurrentScrapes)
    );
}

#[test]
fn observation_semantics_retain_typed_unavailable_state() {
    let observed = ExporterObservation::observed(7u64);
    assert_eq!(observed.state(), DiagnosticEvidenceState::Observed);
    assert_eq!(*observed.value().unwrap(), 7);
    let denied: ExporterObservation<u64> =
        ExporterObservation::from_option(None, DiagnosticEvidenceState::PermissionDenied);
    assert_eq!(denied.state(), DiagnosticEvidenceState::PermissionDenied);
    assert!(denied.value().is_none());
    let normalized = ExporterObservation::unavailable(DiagnosticEvidenceState::Observed);
    let rendered = render_exporter(
        &default_with_cpu_observation(normalized),
        ExporterFormat::Prometheus,
    )
    .expect("render succeeds");
    assert!(rendered.text.contains("reason=\"missing_observation\""));
}

fn default_with_cpu_observation(cpu: ExporterObservation<u64>) -> ExporterSnapshot {
    let mut snapshot = ExporterSnapshot::default();
    snapshot.timestamp_ms = Some(1_700_000_000_000);
    snapshot.cpu_usage_percent = ExporterObservation::observed(0.0);
    snapshot.process_count = cpu;
    snapshot
}
