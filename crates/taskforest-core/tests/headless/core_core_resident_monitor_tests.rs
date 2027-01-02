//! test-intent: behavior
//!
//! Resident-monitor configuration, consent, validation, persistence and pure
//! projection behavior tests (OPS-0912): default-off consent gating, typed
//! metric/surface availability, cadence/window bounds, deterministic bounded
//! projection styles, chart series caps, tooltip redaction, persisted restore
//! and schema-version rejection.

use super::*;
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;

fn full_environment(platform: ResidentHostPlatform) -> ResidentHostEnvironment {
    ResidentHostEnvironment {
        platform,
        wayland: false,
        tray_available: true,
        menu_bar_available: true,
        taskbar_available: true,
        desktop_available: true,
        dock_available: true,
    }
}

fn enabled_config() -> ResidentMonitorConfig {
    let mut config = ResidentMonitorConfig::default();
    config.grant_consent(100);
    config.enable(200).expect("granted config enables");
    config
}

fn observed_snapshot(platform: ResidentHostPlatform) -> ResidentSnapshotInput {
    let mut input = ResidentSnapshotInput {
        captured_at_ms: 1_000,
        environment: full_environment(platform),
        ..Default::default()
    };
    let readings = [
        (ResidentMetric::Cpu, ResidentMetricReading::Percent(42.5)),
        (ResidentMetric::Memory, ResidentMetricReading::Percent(61.0)),
        (ResidentMetric::Gpu, ResidentMetricReading::Percent(12.25)),
        (ResidentMetric::Npu, ResidentMetricReading::Percent(3.5)),
        (ResidentMetric::Disk, ResidentMetricReading::Percent(77.0)),
        (
            ResidentMetric::Network,
            ResidentMetricReading::BytesPerSecond(1_572_864),
        ),
        (
            ResidentMetric::Battery,
            ResidentMetricReading::Percent(88.0),
        ),
        (
            ResidentMetric::Temperature,
            ResidentMetricReading::Celsius(55.5),
        ),
    ];
    for (metric, reading) in readings {
        input.set_metric(metric, ResidentMetricObservation::observed(reading));
    }
    input
}

#[test]
fn default_config_is_disabled_requires_consent_and_projects_nothing() {
    let mut config = ResidentMonitorConfig::default();
    assert!(!config.enabled);
    assert_eq!(config.consent, ResidentMonitorConsentState::NotRequested);
    assert_eq!(config.refresh_ms, DEFAULT_RESIDENT_REFRESH_MS);
    assert_eq!(config.style, ResidentMonitorDisplayStyle::NumberOnly);
    assert_eq!(config.validate(), Ok(()));
    assert_eq!(
        config.enable(10),
        Err(ResidentMonitorConfigError::ConsentRequired)
    );
    assert!(!config.enabled);

    let input = observed_snapshot(ResidentHostPlatform::Linux);
    let projection = build_resident_projection(&config, &input).expect("disabled config projects");
    assert!(!projection.enabled);
    assert_eq!(projection.captured_at_ms, 1_000);
    assert!(projection.rows.is_empty());
    assert!(projection.surfaces.is_empty());
    assert!(projection.display_lines.is_empty());
    assert!(projection.compact_text.is_empty());
    assert!(projection.tooltip_text.is_empty());
    assert!(!projection.budget.active);
    assert_eq!(projection.budget.estimated_cost_units_per_hour, 0);
}

#[test]
fn consent_decline_keeps_disabled_and_grant_enable_disable_are_audited() {
    let mut config = ResidentMonitorConfig::default();
    let declined = config.decline_consent(50);
    assert_eq!(
        declined,
        ResidentMonitorConfigEvent::ConsentDeclined { decided_at_ms: 50 }
    );
    assert_eq!(declined.stable_code(), "consent_declined");
    assert!(config.consent.is_declined());
    assert_eq!(config.consent.decided_at_ms(), Some(50));
    assert!(!config.enabled);
    assert_eq!(
        config.enable(60),
        Err(ResidentMonitorConfigError::ConsentDeclined)
    );
    assert!(!config.enabled);
    assert_eq!(config.validate(), Ok(()));

    let granted = config.grant_consent(70);
    assert_eq!(
        granted,
        ResidentMonitorConfigEvent::ConsentGranted { decided_at_ms: 70 }
    );
    assert_eq!(granted.stable_code(), "consent_granted");
    assert_eq!(config.consent.decided_at_ms(), Some(70));
    assert!(!config.enabled, "granting consent alone does not enable");

    let enabled = config.enable(80).expect("granted config enables");
    assert_eq!(enabled, ResidentMonitorConfigEvent::Enabled { at_ms: 80 });
    assert_eq!(enabled.stable_code(), "enabled");
    assert!(config.enabled);
    assert_eq!(config.validate(), Ok(()));

    let disabled = config.disable(90);
    assert_eq!(disabled, ResidentMonitorConfigEvent::Disabled { at_ms: 90 });
    assert_eq!(disabled.stable_code(), "disabled");
    assert!(!config.enabled);

    let input = observed_snapshot(ResidentHostPlatform::Linux);
    let projection = build_resident_projection(&config, &input).expect("disabled after stop");
    assert!(!projection.enabled);
    assert!(projection.rows.is_empty());
}

#[test]
fn selected_metrics_project_in_canonical_order_with_expected_units() {
    let mut config = enabled_config();
    config.metrics = vec![
        ResidentMetric::Temperature,
        ResidentMetric::Cpu,
        ResidentMetric::Network,
    ];
    let projection =
        build_resident_projection(&config, &observed_snapshot(ResidentHostPlatform::Linux))
            .expect("projection builds");
    let metrics = projection
        .rows
        .iter()
        .map(|row| row.metric)
        .collect::<Vec<_>>();
    assert_eq!(
        metrics,
        vec![
            ResidentMetric::Cpu,
            ResidentMetric::Network,
            ResidentMetric::Temperature
        ]
    );
    assert_eq!(projection.rows[0].label, "CPU");
    assert_eq!(projection.rows[0].unit, ResidentMetricUnit::Percent);
    assert_eq!(projection.rows[0].value_text.as_deref(), Some("42.5%"));
    assert_eq!(projection.rows[1].unit, ResidentMetricUnit::BytesPerSecond);
    assert_eq!(projection.rows[1].value_text.as_deref(), Some("1.5 MiB/s"));
    assert_eq!(projection.rows[2].unit, ResidentMetricUnit::Celsius);
    assert_eq!(projection.rows[2].value_text.as_deref(), Some("55.5°C"));
    assert!(
        projection
            .rows
            .iter()
            .all(|row| row.availability.is_observed())
    );
}

#[test]
fn missing_and_unavailable_observations_never_fabricate_zero() {
    let mut config = enabled_config();
    config.metrics = ResidentMetric::ALL.to_vec();
    let mut input = ResidentSnapshotInput {
        captured_at_ms: 9,
        environment: full_environment(ResidentHostPlatform::Linux),
        ..Default::default()
    };
    let unavailable = [
        (
            ResidentMetric::Memory,
            DiagnosticEvidenceState::PermissionDenied,
            None,
        ),
        (
            ResidentMetric::Gpu,
            DiagnosticEvidenceState::MissingObservation,
            Some(ResidentUnavailableReason::InvalidReading),
        ),
        (
            ResidentMetric::Npu,
            DiagnosticEvidenceState::ExternalBlocked,
            None,
        ),
        (
            ResidentMetric::Disk,
            DiagnosticEvidenceState::Unsupported,
            None,
        ),
    ];
    for (metric, state, reason) in unavailable {
        input.set_metric(
            metric,
            ResidentMetricObservation::unavailable(state, reason),
        );
    }
    let projection = build_resident_projection(&config, &input).expect("projection builds");
    assert_eq!(projection.rows.len(), ResidentMetric::ALL.len());
    let expected = [
        (
            ResidentMetric::Cpu,
            DiagnosticEvidenceState::MissingObservation,
            ResidentUnavailableReason::NoObservation,
        ),
        (
            ResidentMetric::Memory,
            DiagnosticEvidenceState::PermissionDenied,
            ResidentUnavailableReason::PermissionRequired,
        ),
        (
            ResidentMetric::Gpu,
            DiagnosticEvidenceState::MissingObservation,
            ResidentUnavailableReason::InvalidReading,
        ),
        (
            ResidentMetric::Npu,
            DiagnosticEvidenceState::ExternalBlocked,
            ResidentUnavailableReason::ExternalProviderBlocked,
        ),
        (
            ResidentMetric::Disk,
            DiagnosticEvidenceState::Unsupported,
            ResidentUnavailableReason::PlatformUnsupported,
        ),
    ];
    for (metric, state, reason) in expected {
        let row = projection
            .rows
            .iter()
            .find(|row| row.metric == metric)
            .expect("selected row exists");
        assert_eq!(row.availability, state);
        assert_eq!(row.reason, Some(reason));
    }
    for item in &projection.rows {
        assert!(item.reading.is_none());
        assert!(item.value_text.is_none());
        assert!(item.compact_text.ends_with(" --"));
        assert!(!item.compact_text.contains('0'));
        assert!(!item.tooltip_text.contains("0.0"));
    }
    assert!(
        projection
            .tooltip_text
            .contains("missing_observation [no_observation]")
    );
}

#[test]
fn platform_availability_matrix_is_typed_and_blocks_unsupported_inputs() {
    for platform in ResidentHostPlatform::ALL {
        for metric in ResidentMetric::ALL {
            let state = resident_metric_platform_availability(platform, metric);
            assert!(DiagnosticEvidenceState::ALL.contains(&state));
        }
    }
    let cases = [
        (
            ResidentHostPlatform::Linux,
            ResidentMetric::Temperature,
            DiagnosticEvidenceState::Observed,
        ),
        (
            ResidentHostPlatform::Windows,
            ResidentMetric::Temperature,
            DiagnosticEvidenceState::ExternalBlocked,
        ),
        (
            ResidentHostPlatform::MacOs,
            ResidentMetric::Temperature,
            DiagnosticEvidenceState::PermissionDenied,
        ),
        (
            ResidentHostPlatform::MacOs,
            ResidentMetric::Npu,
            DiagnosticEvidenceState::PermissionDenied,
        ),
    ];
    for (platform, metric, expected) in cases {
        assert_eq!(
            resident_metric_platform_availability(platform, metric),
            expected
        );
    }

    let mut config = enabled_config();
    config.metrics = vec![ResidentMetric::Temperature, ResidentMetric::Npu];
    let windows =
        build_resident_projection(&config, &observed_snapshot(ResidentHostPlatform::Windows))
            .expect("windows projection builds");
    let temperature = windows
        .rows
        .iter()
        .find(|r| r.metric == ResidentMetric::Temperature)
        .expect("temperature row");
    assert_eq!(
        temperature.availability,
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert_eq!(
        temperature.reason,
        Some(ResidentUnavailableReason::ExternalProviderBlocked)
    );
    assert!(temperature.reading.is_none());
    assert!(temperature.value_text.is_none());

    let macos = build_resident_projection(&config, &observed_snapshot(ResidentHostPlatform::MacOs))
        .expect("macos projection builds");
    let npu = macos
        .rows
        .iter()
        .find(|r| r.metric == ResidentMetric::Npu)
        .expect("npu row");
    assert_eq!(npu.availability, DiagnosticEvidenceState::PermissionDenied);
    assert_eq!(
        npu.reason,
        Some(ResidentUnavailableReason::PermissionRequired)
    );
    assert!(npu.reading.is_none());
}

#[test]
fn unsupported_host_surfaces_are_typed_unsupported_with_empty_text() {
    let mut config = enabled_config();
    config.surfaces = vec![
        ResidentMonitorSurface::Dock,
        ResidentMonitorSurface::Tray,
        ResidentMonitorSurface::Desktop,
        ResidentMonitorSurface::Taskbar,
    ];
    let mut input = observed_snapshot(ResidentHostPlatform::Linux);
    input.environment.wayland = true;
    input.environment.desktop_available = false;
    input.environment.dock_available = false;

    assert_eq!(
        input
            .environment
            .surface_state(ResidentMonitorSurface::Tray),
        DiagnosticEvidenceState::Unsupported
    );
    let projection = build_resident_projection(&config, &input).expect("projection builds");
    let surfaces = projection
        .surfaces
        .iter()
        .map(|surface| surface.surface)
        .collect::<Vec<_>>();
    assert_eq!(
        surfaces,
        vec![
            ResidentMonitorSurface::Tray,
            ResidentMonitorSurface::Taskbar,
            ResidentMonitorSurface::Desktop,
            ResidentMonitorSurface::Dock
        ]
    );
    for surface in &projection.surfaces {
        if surface.surface == ResidentMonitorSurface::Taskbar {
            assert_eq!(surface.availability, DiagnosticEvidenceState::Observed);
            assert_eq!(surface.reason, None);
            assert_eq!(surface.compact_text, projection.compact_text);
            assert_eq!(surface.tooltip_text, projection.tooltip_text);
        } else {
            assert_eq!(surface.availability, DiagnosticEvidenceState::Unsupported);
            assert_eq!(
                surface.reason,
                Some(ResidentUnavailableReason::HostSurfaceUnsupported)
            );
            assert!(surface.compact_text.is_empty());
            assert!(surface.tooltip_text.is_empty());
        }
    }
}

#[test]
fn platform_environment_defaults_mark_missing_surfaces_unsupported() {
    let observed = DiagnosticEvidenceState::Observed;
    let unsupported = DiagnosticEvidenceState::Unsupported;
    let linux = ResidentHostEnvironment::for_platform(ResidentHostPlatform::Linux);
    assert_eq!(linux.surface_state(ResidentMonitorSurface::Tray), observed);
    assert_eq!(
        linux.surface_state(ResidentMonitorSurface::Desktop),
        observed
    );
    assert_eq!(
        linux.surface_state(ResidentMonitorSurface::MenuBar),
        unsupported
    );
    let windows = ResidentHostEnvironment::for_platform(ResidentHostPlatform::Windows);
    assert_eq!(
        windows.surface_state(ResidentMonitorSurface::Taskbar),
        observed
    );
    assert_eq!(
        windows.surface_state(ResidentMonitorSurface::Dock),
        unsupported
    );
    let macos = ResidentHostEnvironment::for_platform(ResidentHostPlatform::MacOs);
    assert_eq!(
        macos.surface_state(ResidentMonitorSurface::MenuBar),
        observed
    );
    assert_eq!(macos.surface_state(ResidentMonitorSurface::Dock), observed);
    assert_eq!(
        macos.surface_state(ResidentMonitorSurface::Tray),
        unsupported
    );
}

#[test]
fn cadence_bounds_and_normalization_are_enforced() {
    assert_eq!(normalize_resident_refresh_ms(0), MIN_RESIDENT_REFRESH_MS);
    assert_eq!(
        normalize_resident_refresh_ms(MIN_RESIDENT_REFRESH_MS - 1),
        MIN_RESIDENT_REFRESH_MS
    );
    assert_eq!(
        normalize_resident_refresh_ms(MIN_RESIDENT_REFRESH_MS),
        MIN_RESIDENT_REFRESH_MS
    );
    assert_eq!(normalize_resident_refresh_ms(1_250), 1_250);
    assert_eq!(
        normalize_resident_refresh_ms(MAX_RESIDENT_REFRESH_MS),
        MAX_RESIDENT_REFRESH_MS
    );
    assert_eq!(
        normalize_resident_refresh_ms(MAX_RESIDENT_REFRESH_MS + 1),
        MAX_RESIDENT_REFRESH_MS
    );

    let mut config = enabled_config();
    config.refresh_ms = 0;
    assert_eq!(
        config.validate(),
        Err(ResidentMonitorConfigError::RefreshIntervalOutOfRange {
            value_ms: 0,
            minimum_ms: MIN_RESIDENT_REFRESH_MS,
            maximum_ms: MAX_RESIDENT_REFRESH_MS,
        })
    );
    config.refresh_ms = MIN_RESIDENT_REFRESH_MS - 1;
    assert!(matches!(
        config.validate(),
        Err(ResidentMonitorConfigError::RefreshIntervalOutOfRange { .. })
    ));
    config.refresh_ms = MAX_RESIDENT_REFRESH_MS + 1;
    assert!(matches!(
        config.validate(),
        Err(ResidentMonitorConfigError::RefreshIntervalOutOfRange { .. })
    ));
    let normalized = ResidentMonitorConfig {
        refresh_ms: 0,
        ..enabled_config()
    }
    .with_normalized_cadence();
    assert_eq!(normalized.refresh_ms, MIN_RESIDENT_REFRESH_MS);
    assert_eq!(normalized.validate(), Ok(()));
    let mut normalized_in_place = ResidentMonitorConfig {
        refresh_ms: u64::MAX,
        ..enabled_config()
    };
    normalized_in_place.normalize_cadence();
    assert_eq!(normalized_in_place.refresh_ms, MAX_RESIDENT_REFRESH_MS);
    assert_eq!(normalized_in_place.validate(), Ok(()));
}

#[test]
fn window_bounds_position_and_desktop_requirement_are_validated() {
    let mut config = enabled_config();
    config.surfaces = vec![ResidentMonitorSurface::Desktop];
    let base = ResidentWindowConfig::default();
    config.window = Some(ResidentWindowConfig {
        width: MIN_RESIDENT_WINDOW_WIDTH,
        height: MAX_RESIDENT_WINDOW_HEIGHT,
        opacity_percent: MIN_RESIDENT_WINDOW_OPACITY_PERCENT,
        position: Some(ResidentWindowPosition {
            x: MAX_RESIDENT_WINDOW_POSITION_ABS,
            y: -MAX_RESIDENT_WINDOW_POSITION_ABS,
        }),
        always_on_top: true,
    });
    assert_eq!(config.validate(), Ok(()));

    let expect_err = |config: &mut ResidentMonitorConfig, window: ResidentWindowConfig| {
        config.window = Some(window);
        config.validate().expect_err("out of range window")
    };
    assert!(matches!(
        expect_err(
            &mut config,
            ResidentWindowConfig {
                width: MIN_RESIDENT_WINDOW_WIDTH - 1,
                ..base
            }
        ),
        ResidentMonitorConfigError::WindowWidthOutOfRange { .. }
    ));
    assert!(matches!(
        expect_err(
            &mut config,
            ResidentWindowConfig {
                height: MAX_RESIDENT_WINDOW_HEIGHT + 1,
                ..base
            }
        ),
        ResidentMonitorConfigError::WindowHeightOutOfRange { .. }
    ));
    assert!(matches!(
        expect_err(
            &mut config,
            ResidentWindowConfig {
                opacity_percent: MIN_RESIDENT_WINDOW_OPACITY_PERCENT - 1,
                ..base
            }
        ),
        ResidentMonitorConfigError::WindowOpacityOutOfRange { .. }
    ));
    assert!(matches!(
        expect_err(
            &mut config,
            ResidentWindowConfig {
                position: Some(ResidentWindowPosition {
                    x: MAX_RESIDENT_WINDOW_POSITION_ABS + 1,
                    y: 0,
                }),
                ..base
            }
        ),
        ResidentMonitorConfigError::WindowPositionOutOfRange { .. }
    ));
    config.window = Some(base);
    config.surfaces = vec![ResidentMonitorSurface::Tray];
    assert_eq!(
        config.validate(),
        Err(ResidentMonitorConfigError::WindowRequiresDesktopSurface)
    );
}

#[test]
fn invalid_lists_and_consent_states_are_rejected_with_typed_errors() {
    let mut config = enabled_config();
    config.metrics = Vec::new();
    assert_eq!(
        config.validate(),
        Err(ResidentMonitorConfigError::EmptyMetrics)
    );
    config.metrics = vec![ResidentMetric::Cpu, ResidentMetric::Cpu];
    assert_eq!(
        config.validate(),
        Err(ResidentMonitorConfigError::DuplicateMetric {
            metric: ResidentMetric::Cpu
        })
    );
    config.metrics = vec![ResidentMetric::Cpu];
    config.surfaces = Vec::new();
    assert_eq!(
        config.validate(),
        Err(ResidentMonitorConfigError::EmptySurfaces)
    );
    config.surfaces = vec![ResidentMonitorSurface::Tray, ResidentMonitorSurface::Tray];
    assert_eq!(
        config.validate(),
        Err(ResidentMonitorConfigError::DuplicateSurface {
            surface: ResidentMonitorSurface::Tray
        })
    );
    config.surfaces = vec![ResidentMonitorSurface::Tray];
    config.enabled = true;
    config.consent = ResidentMonitorConsentState::NotRequested;
    assert_eq!(
        config.validate(),
        Err(ResidentMonitorConfigError::ConsentRequired)
    );
    config.consent = ResidentMonitorConsentState::Declined { decided_at_ms: 7 };
    assert_eq!(
        config.validate(),
        Err(ResidentMonitorConfigError::ConsentDeclined)
    );
    assert!(
        build_resident_projection(&config, &observed_snapshot(ResidentHostPlatform::Linux))
            .is_err()
    );
}

#[test]
fn display_styles_change_lines_and_chart_series_retention() {
    let mut config = enabled_config();
    config.metrics = vec![ResidentMetric::Cpu, ResidentMetric::Memory];
    let mut input = observed_snapshot(ResidentHostPlatform::Linux);
    let series = vec![
        ResidentSeriesPoint {
            observed_at_ms: 100,
            reading: ResidentMetricReading::Percent(40.0),
        },
        ResidentSeriesPoint {
            observed_at_ms: 200,
            reading: ResidentMetricReading::Percent(41.0),
        },
    ];
    input.set_metric(
        ResidentMetric::Cpu,
        ResidentMetricObservation::observed(ResidentMetricReading::Percent(42.5))
            .with_series(series.clone()),
    );

    config.style = ResidentMonitorDisplayStyle::NumberOnly;
    let number_only = build_resident_projection(&config, &input).expect("number style");
    assert_eq!(number_only.style, ResidentMonitorDisplayStyle::NumberOnly);
    assert_eq!(
        number_only.display_lines,
        vec!["CPU 42.5% | Memory 61.0%".to_owned()]
    );
    assert_eq!(
        number_only.compact_text,
        number_only.display_lines.join("\n")
    );
    assert!(number_only.rows[0].series.is_empty());
    assert!(number_only.rows[1].series.is_empty());

    config.style = ResidentMonitorDisplayStyle::MiniChart;
    let mini_chart = build_resident_projection(&config, &input).expect("mini chart style");
    assert_eq!(mini_chart.display_lines.len(), 1);
    assert_eq!(mini_chart.rows[0].series, series);
    assert!(mini_chart.rows[1].series.is_empty());

    config.style = ResidentMonitorDisplayStyle::TwoLineChart;
    let two_line = build_resident_projection(&config, &input).expect("two line style");
    assert_eq!(
        two_line.display_lines,
        vec!["CPU | Memory".to_owned(), "42.5% | 61.0%".to_owned()]
    );
    assert_eq!(two_line.rows[0].series, series);

    input.set_metric(ResidentMetric::Memory, ResidentMetricObservation::default());
    let two_line_missing =
        build_resident_projection(&config, &input).expect("two line missing style");
    assert_eq!(
        two_line_missing.display_lines,
        vec!["CPU | Memory".to_owned(), "42.5% | --".to_owned()]
    );
}

#[test]
fn mini_chart_series_is_bounded_sorted_and_filters_invalid_points() {
    let mut series = Vec::new();
    for timestamp in (0..=84_u64).rev() {
        series.push(ResidentSeriesPoint {
            observed_at_ms: timestamp,
            reading: ResidentMetricReading::Percent((timestamp % 100) as f32),
        });
    }
    series.push(ResidentSeriesPoint {
        observed_at_ms: 9_999,
        reading: ResidentMetricReading::Percent(150.0),
    });
    series.push(ResidentSeriesPoint {
        observed_at_ms: 9_998,
        reading: ResidentMetricReading::BytesPerSecond(10),
    });
    let mut config = enabled_config();
    config.metrics = vec![ResidentMetric::Cpu];
    config.style = ResidentMonitorDisplayStyle::MiniChart;
    let mut input = ResidentSnapshotInput {
        captured_at_ms: 20_000,
        environment: full_environment(ResidentHostPlatform::Linux),
        ..Default::default()
    };
    input.set_metric(
        ResidentMetric::Cpu,
        ResidentMetricObservation::observed(ResidentMetricReading::Percent(50.0))
            .with_series(series),
    );
    let projection = build_resident_projection(&config, &input).expect("chart projection");
    let projected = &projection.rows[0].series;
    assert_eq!(projected.len(), MAX_RESIDENT_SERIES_POINTS);
    let expected_start = 85 - MAX_RESIDENT_SERIES_POINTS as u64;
    assert_eq!(
        projected.first().map(|point| point.observed_at_ms),
        Some(expected_start)
    );
    assert_eq!(projected.last().map(|point| point.observed_at_ms), Some(84));
    assert!(
        projected
            .windows(2)
            .all(|pair| pair[0].observed_at_ms <= pair[1].observed_at_ms)
    );
    assert!(projected.iter().all(|point| {
        matches!(point.reading, ResidentMetricReading::Percent(value) if (0.0..=100.0).contains(&value))
    }));

    config.style = ResidentMonitorDisplayStyle::NumberOnly;
    let number_only = build_resident_projection(&config, &input).expect("number projection");
    assert!(number_only.rows[0].series.is_empty());
}

#[test]
fn tooltip_is_bounded_and_contains_no_sensitive_host_data() {
    let mut config = enabled_config();
    config.metrics = ResidentMetric::ALL.to_vec();
    config.style = ResidentMonitorDisplayStyle::TwoLineChart;
    let mut input = observed_snapshot(ResidentHostPlatform::Linux);
    input.set_metric(
        ResidentMetric::Memory,
        ResidentMetricObservation::unavailable(DiagnosticEvidenceState::PermissionDenied, None),
    );
    let projection = build_resident_projection(&config, &input).expect("projection builds");
    assert!(projection.tooltip_text.chars().count() <= MAX_RESIDENT_TOOLTIP_CHARS);
    assert!(projection.compact_text.chars().count() > 0);
    for sensitive in [
        "/home/",
        "/Users/",
        "/etc/passwd",
        "C:\\",
        "alice",
        "root",
        "user@host",
        "192.168.1.10",
        "10.0.0.1",
        "aa:bb:cc:dd:ee:ff",
        "--serve",
        "cmd.exe",
        "\0",
    ] {
        assert!(!projection.tooltip_text.contains(sensitive));
        assert!(!projection.compact_text.contains(sensitive));
        for row in &projection.rows {
            assert!(!row.tooltip_text.contains(sensitive));
            assert!(!row.compact_text.contains(sensitive));
        }
    }
    let cpu = projection
        .rows
        .iter()
        .find(|row| row.metric == ResidentMetric::Cpu)
        .expect("cpu row");
    assert_eq!(cpu.tooltip_text, "CPU: 42.5%");
    let memory = projection
        .rows
        .iter()
        .find(|row| row.metric == ResidentMetric::Memory)
        .expect("memory row");
    assert_eq!(
        memory.tooltip_text,
        "Memory: permission_denied [permission_required]"
    );
    assert!(
        projection
            .tooltip_text
            .lines()
            .all(|line| line.contains(": "))
    );
}

#[test]
fn projection_ordering_is_deterministic_across_input_config_ordering() {
    let mut first = enabled_config();
    first.metrics = vec![
        ResidentMetric::Temperature,
        ResidentMetric::Cpu,
        ResidentMetric::Memory,
    ];
    first.surfaces = vec![ResidentMonitorSurface::Dock, ResidentMonitorSurface::Tray];
    first.style = ResidentMonitorDisplayStyle::TwoLineChart;
    let mut second = first.clone();
    second.metrics = vec![
        ResidentMetric::Cpu,
        ResidentMetric::Memory,
        ResidentMetric::Temperature,
    ];
    second.surfaces = vec![ResidentMonitorSurface::Tray, ResidentMonitorSurface::Dock];

    let mut input = observed_snapshot(ResidentHostPlatform::Linux);
    let mut series = vec![
        ResidentSeriesPoint {
            observed_at_ms: 30,
            reading: ResidentMetricReading::Percent(10.0),
        },
        ResidentSeriesPoint {
            observed_at_ms: 10,
            reading: ResidentMetricReading::Percent(20.0),
        },
        ResidentSeriesPoint {
            observed_at_ms: 20,
            reading: ResidentMetricReading::Percent(15.0),
        },
    ];
    input.set_metric(
        ResidentMetric::Cpu,
        ResidentMetricObservation::observed(ResidentMetricReading::Percent(42.5))
            .with_series(std::mem::take(&mut series)),
    );

    let first_projection =
        build_resident_projection(&first, &input).expect("first projection builds");
    let second_projection =
        build_resident_projection(&second, &input).expect("second projection builds");
    let repeat_projection =
        build_resident_projection(&first, &input).expect("repeat projection builds");
    assert_eq!(first_projection, second_projection);
    assert_eq!(first_projection, repeat_projection);
    assert_eq!(
        first_projection
            .rows
            .iter()
            .map(|row| row.metric)
            .collect::<Vec<_>>(),
        vec![
            ResidentMetric::Cpu,
            ResidentMetric::Memory,
            ResidentMetric::Temperature
        ]
    );
    assert_eq!(
        first_projection
            .surfaces
            .iter()
            .map(|surface| surface.surface)
            .collect::<Vec<_>>(),
        vec![ResidentMonitorSurface::Tray, ResidentMonitorSurface::Dock]
    );
    assert_eq!(
        first_projection.rows[0]
            .series
            .iter()
            .map(|point| point.observed_at_ms)
            .collect::<Vec<_>>(),
        vec![10, 20, 30]
    );
}

#[test]
fn persisted_config_round_trips_and_restores_on_restart() {
    let mut config = enabled_config();
    config.consent = ResidentMonitorConsentState::Granted { decided_at_ms: 77 };
    config.surfaces = vec![
        ResidentMonitorSurface::Desktop,
        ResidentMonitorSurface::Tray,
        ResidentMonitorSurface::Dock,
    ];
    config.metrics = vec![
        ResidentMetric::Network,
        ResidentMetric::Temperature,
        ResidentMetric::Cpu,
    ];
    config.refresh_ms = 750;
    config.style = ResidentMonitorDisplayStyle::MiniChart;
    config.window = Some(ResidentWindowConfig {
        width: 320,
        height: 96,
        opacity_percent: 65,
        position: Some(ResidentWindowPosition { x: -40, y: 18 }),
        always_on_top: true,
    });
    assert_eq!(config.validate(), Ok(()));

    let json = config.to_persisted_json().expect("persist config");
    assert!(json.contains("\"schema_version\": 1"));
    let restored = ResidentMonitorConfig::from_persisted_json(&json).expect("restore config");
    assert_eq!(restored, config);

    let document = PersistedResidentMonitorConfig::new(config.clone());
    let document_json = serde_json::to_string(&document).expect("serialize document");
    let decoded: PersistedResidentMonitorConfig =
        serde_json::from_str(&document_json).expect("decode document");
    assert_eq!(
        decoded.schema_version,
        RESIDENT_MONITOR_CONFIG_SCHEMA_VERSION
    );
    assert_eq!(decoded.restore().expect("restore document"), config);

    let default = ResidentMonitorConfig::default();
    let default_json = default.to_persisted_json().expect("persist default");
    let restored_default =
        ResidentMonitorConfig::from_persisted_json(&default_json).expect("restore default");
    assert_eq!(restored_default, default);
    assert!(!restored_default.enabled);
}

#[test]
fn schema_version_mismatch_and_invalid_documents_are_rejected() {
    let config = enabled_config();
    let json = config.to_persisted_json().expect("persist config");
    let mut value: serde_json::Value = serde_json::from_str(&json).expect("json value");
    value["schema_version"] = serde_json::json!(2);
    let unsupported = serde_json::to_string(&value).expect("encode unsupported");
    assert_eq!(
        ResidentMonitorConfig::from_persisted_json(&unsupported),
        Err(ResidentMonitorConfigError::UnsupportedSchemaVersion {
            found: 2,
            supported: RESIDENT_MONITOR_CONFIG_SCHEMA_VERSION,
        })
    );
    assert_eq!(
        ResidentMonitorConfig::from_persisted_json("{"),
        Err(ResidentMonitorConfigError::MalformedDocument)
    );
    assert_eq!(
        ResidentMonitorConfig::from_persisted_json("{\"config\":{}}"),
        Err(ResidentMonitorConfigError::MalformedDocument)
    );

    let mut zero_cadence: serde_json::Value = serde_json::from_str(&json).expect("json value");
    zero_cadence["config"]["refresh_ms"] = serde_json::json!(0);
    let zero_json = serde_json::to_string(&zero_cadence).expect("encode zero cadence");
    assert_eq!(
        ResidentMonitorConfig::from_persisted_json(&zero_json),
        Err(ResidentMonitorConfigError::RefreshIntervalOutOfRange {
            value_ms: 0,
            minimum_ms: MIN_RESIDENT_REFRESH_MS,
            maximum_ms: MAX_RESIDENT_REFRESH_MS,
        })
    );

    let mut unconsented = PersistedResidentMonitorConfig::new(ResidentMonitorConfig::default());
    unconsented.config.enabled = true;
    assert_eq!(
        unconsented.restore(),
        Err(ResidentMonitorConfigError::ConsentRequired)
    );
}

#[test]
fn budget_estimate_tracks_selection_style_cadence_and_limits() {
    let mut config = enabled_config();
    config.metrics = vec![ResidentMetric::Cpu, ResidentMetric::Memory];
    config.surfaces = vec![ResidentMonitorSurface::Tray];
    config.refresh_ms = 1_000;
    config.style = ResidentMonitorDisplayStyle::NumberOnly;
    let estimate = config.budget_estimate();
    assert!(estimate.active);
    assert_eq!(estimate.refreshes_per_hour, 3_600);
    assert_eq!(estimate.metric_evaluations_per_hour, 7_200);
    assert_eq!(estimate.max_retained_series_points, 0);
    assert_eq!(estimate.surface_count, 1);
    assert_eq!(estimate.estimated_cost_units_per_hour, 7_200 + 120);
    assert_eq!(
        estimate.cost_limit_units_per_hour,
        MAX_RESIDENT_COST_UNITS_PER_HOUR
    );
    assert!(estimate.within_limits());

    config.metrics = ResidentMetric::ALL.to_vec();
    config.surfaces = ResidentMonitorSurface::ALL.to_vec();
    config.refresh_ms = MIN_RESIDENT_REFRESH_MS;
    config.style = ResidentMonitorDisplayStyle::TwoLineChart;
    let max_estimate = config.budget_estimate();
    assert_eq!(max_estimate.refreshes_per_hour, 14_400);
    assert_eq!(max_estimate.metric_evaluations_per_hour, 14_400 * 8);
    assert_eq!(
        max_estimate.max_retained_series_points,
        8 * MAX_RESIDENT_SERIES_POINTS
    );
    assert_eq!(max_estimate.surface_count, 5);
    assert!(max_estimate.within_limits());
    assert!(max_estimate.estimated_cost_units_per_hour <= MAX_RESIDENT_COST_UNITS_PER_HOUR);
    assert_eq!(config.validate(), Ok(()));
    let projection =
        build_resident_projection(&config, &observed_snapshot(ResidentHostPlatform::Linux))
            .expect("max config projects");
    assert_eq!(projection.budget, max_estimate);

    let disabled = ResidentMonitorConfig::default().budget_estimate();
    assert!(!disabled.active);
    assert_eq!(disabled.refreshes_per_hour, 0);
    assert_eq!(disabled.metric_evaluations_per_hour, 0);
    assert_eq!(disabled.estimated_cost_units_per_hour, 0);
    assert!(disabled.within_limits());
}

#[test]
fn reading_unit_mismatch_and_out_of_range_values_stay_typed_missing() {
    let mut config = enabled_config();
    config.metrics = vec![
        ResidentMetric::Cpu,
        ResidentMetric::Network,
        ResidentMetric::Battery,
    ];
    let mut input = ResidentSnapshotInput {
        captured_at_ms: 5,
        environment: full_environment(ResidentHostPlatform::Linux),
        ..Default::default()
    };
    input.set_metric(
        ResidentMetric::Cpu,
        ResidentMetricObservation::observed(ResidentMetricReading::BytesPerSecond(10)),
    );
    input.set_metric(
        ResidentMetric::Network,
        ResidentMetricObservation::observed(ResidentMetricReading::Percent(10.0)),
    );
    input.set_metric(
        ResidentMetric::Battery,
        ResidentMetricObservation::observed(ResidentMetricReading::Percent(f32::NAN)),
    );
    let projection = build_resident_projection(&config, &input).expect("projection builds");
    for row in &projection.rows {
        assert_eq!(
            row.availability,
            DiagnosticEvidenceState::MissingObservation
        );
        assert_eq!(row.reason, Some(ResidentUnavailableReason::InvalidReading));
        assert!(row.reading.is_none());
        assert!(row.value_text.is_none());
    }

    config.metrics = vec![ResidentMetric::Battery];
    input.set_metric(
        ResidentMetric::Battery,
        ResidentMetricObservation::observed(ResidentMetricReading::Percent(150.0)),
    );
    let over = build_resident_projection(&config, &input).expect("over range");
    assert_eq!(
        over.rows[0].reason,
        Some(ResidentUnavailableReason::InvalidReading)
    );
    input.set_metric(
        ResidentMetric::Battery,
        ResidentMetricObservation::observed(ResidentMetricReading::Percent(-1.0)),
    );
    let under = build_resident_projection(&config, &input).expect("under range");
    assert_eq!(
        under.rows[0].reason,
        Some(ResidentUnavailableReason::InvalidReading)
    );

    input.set_metric(
        ResidentMetric::Battery,
        ResidentMetricObservation::observed(ResidentMetricReading::Percent(0.0)),
    );
    let measured_zero = build_resident_projection(&config, &input).expect("measured zero");
    assert_eq!(
        measured_zero.rows[0].availability,
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(measured_zero.rows[0].value_text.as_deref(), Some("0.0%"));
    assert_eq!(measured_zero.rows[0].reason, None);
}
