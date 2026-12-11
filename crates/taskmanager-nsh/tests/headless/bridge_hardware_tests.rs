//! Hardware-body and snapshot-export bridge tests (split from the
//! pages census file by the line guard).

use super::Session;

#[test]
fn hardware_body_renders_smbios_inventory_and_npu_rows_when_seeded() {
    use taskforest_core::core::npu::{
        NpuDevice, NpuEngineKind, NpuEngineUsage, NpuInventorySnapshot, NpuMemoryReport,
    };
    use taskforest_core::core::{DeviceGeneration, DeviceId, ScalarObservation};
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::fixture::smbios_memory::seed_shell_memory_inventory;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    use taskmanager_shell::presentation::observed_percentage;
    let mut session = Session::demo();
    session.set_system_section(SystemPageSection::Hardware);
    let body = session.view_model().system_body;
    assert!(
        !body.contains(t("system.memory_inventory")),
        "closed SMBIOS lane paints no inventory group:\n{body}"
    );

    seed_shell_memory_inventory(&mut session.shell);
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::NpuInventory(Some(NpuInventorySnapshot::discovered(
            vec![NpuDevice {
                device_id: DeviceId::new("accel:nsh0"),
                device_generation: DeviceGeneration::new(1),
                brand: Some("NSH Neural".into()),
                driver: Some("nsh_npu".into()),
                utilization_pct: ScalarObservation::available(42.0, 1_000),
                engines: vec![NpuEngineUsage {
                    kind: NpuEngineKind::Matrix,
                    utilization_pct: ScalarObservation::available(37.0, 1_000),
                }],
                memory: NpuMemoryReport {
                    dedicated_total_bytes: ScalarObservation::available(0, 1_000),
                    shared_total_bytes: ScalarObservation::unavailable(
                        taskforest_core::core::failure::FailureKind::Unsupported,
                    ),
                    sram_total_bytes: ScalarObservation::available(32 * 1024 * 1024, 1_000),
                },
            }],
            1_000,
        ))),
    );
    let body = session.view_model().system_body;
    for needle in [
        t("system.memory_inventory").to_owned(),
        t("system.memory_slots").to_owned(),
        "EXAMPLE-DDR5-16G-SODIMM".to_owned(),
        "NSH Neural (nsh_npu)".to_owned(),
        observed_percentage(Some(42.0)),
    ] {
        assert!(body.contains(&needle), "missing {needle:?} in:\n{body}");
    }
}

#[test]
fn snapshot_export_without_session_records_typed_unavailable_notice() {
    use taskmanager_application::i18n::t;
    let mut session = Session::demo();
    assert!(session.view_model().snapshot_export_notice.is_none());
    session.export_system_snapshot();
    assert_eq!(
        session.view_model().snapshot_export_notice.as_deref(),
        Some(t("system.export_unavailable")),
        "demo/no-session export stays an honest typed unavailable"
    );
    // The drain fold is a no-op without a session (demo tick safety).
    session.drain_snapshot_export();
    assert_eq!(
        session.view_model().snapshot_export_notice.as_deref(),
        Some(t("system.export_unavailable"))
    );
}

#[test]
fn hardware_body_carries_parameter_tile_rows() {
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_application::truncate_text;
    use taskmanager_shell::fixture::edit_hardware;
    let mut session = Session::demo();
    edit_hardware(&mut session.shell, |hardware| {
        let hardware = hardware.as_mut().expect("demo hardware");
        hardware.cpu_brand = Some("Demo (R) CPU-TM Extra Long Name Here".to_owned());
    });
    session.set_system_section(SystemPageSection::Hardware);
    let body = session.view_model().system_body;
    let compact = truncate_text("Demo CPU-TM Extra Long Name Here", 28);
    for needle in [
        t("system.title").to_owned(),
        format!("{}: {}", t("common.cpu"), compact),
        format!("{}:", t("common.memory")),
        format!("{}:", t("system.storage")),
        format!("{}:", t("common.gpu")),
    ] {
        assert!(body.contains(&needle), "missing {needle:?} in:\n{body}");
    }
}

#[test]
fn hardware_body_opens_with_hero_identity_lines() {
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::fixture::edit_hardware;
    let mut session = Session::demo();
    edit_hardware(&mut session.shell, |hardware| {
        let hardware = hardware.as_mut().expect("demo hardware");
        hardware.product_name = Some("HeroBoard 24".to_owned());
        hardware.hostname = Some("hero-host-24".to_owned());
        hardware.virt = Some("KVM".to_owned());
    });
    session.set_system_section(SystemPageSection::Hardware);
    let body = session.view_model().system_body;
    assert!(
        body.starts_with("HeroBoard 24"),
        "hero title opens the body:\n{body}"
    );
    assert!(body.contains("hero-host-24"), "subtitle hostname:\n{body}");
    assert!(
        body.contains(&format!("{}: KVM", t("common.virtualization"))),
        "virt badge row:\n{body}"
    );
}

#[test]
fn hardware_view_structures_hero_tiles_and_groups_for_cards() {
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::SystemPageSection;
    let mut session = Session::demo();
    assert!(
        session.view_model().hardware_view.is_none(),
        "no structured view outside the Hardware section"
    );
    session.set_system_section(SystemPageSection::Hardware);
    let view = session
        .view_model()
        .hardware_view
        .expect("structured hardware view on the Hardware section");
    assert!(!view.hero_title.is_empty(), "hero title always resolves");
    assert_eq!(view.tiles.len(), 4, "four parameter tiles with a snapshot");
    let titles: Vec<&str> = view
        .groups
        .iter()
        .map(|group| group.title.as_str())
        .collect();
    assert!(
        titles.contains(&t("system.section.cpu")),
        "cpu card group present: {titles:?}"
    );
    assert!(
        titles.contains(&t("system.section.graphics")),
        "graphics card group present: {titles:?}"
    );
    let cpu = view
        .groups
        .iter()
        .find(|group| group.title == t("system.section.cpu"))
        .expect("cpu group");
    assert!(
        cpu.rows
            .iter()
            .any(|(label, _)| label == t("common.sockets")),
        "cpu card carries the sockets row: {:?}",
        cpu.rows
    );
    // The flattened text body derives from the same structure.
    let body = session.view_model().system_body;
    assert!(
        body.starts_with(&view.hero_title),
        "text opens with hero:\n{body}"
    );
}

#[test]
fn hardware_health_score_renders_saturation_grade_and_thrashing_deduction() {
    use taskforest_core::core::ScalarObservation;
    use taskforest_core::core::metrics::{
        PressureWindow, ResourcePressure, SystemPressureSnapshot,
    };
    use taskforest_core::core::system_health::HealthDeductionKind;
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::fixture::edit_snapshot;
    use taskmanager_shell::presentation::{health_score_for_snapshot, health_score_summary};
    let mut session = Session::demo();
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        snapshot.pressure = Some(SystemPressureSnapshot {
            memory: ScalarObservation::available(
                ResourcePressure::new(
                    PressureWindow::new(20.0, 18.0, 15.0, 9_000),
                    PressureWindow::new(5.0, 4.0, 3.0, 2_000),
                ),
                1_000,
            ),
            ..SystemPressureSnapshot::default()
        });
    });
    let snapshot = session
        .shell
        .projection()
        .snapshot
        .clone()
        .expect("demo snapshot");
    let score = health_score_for_snapshot(&snapshot).expect("owner health score");
    assert!(
        score
            .deductions
            .iter()
            .any(|deduction| deduction.kind == HealthDeductionKind::MemoryFullStall),
        "seeded full-stall pressure produces the thrashing deduction: {:?}",
        score.deductions
    );
    let expected = health_score_summary(&score);
    assert!(
        expected.contains(t("system.saturation_grade")),
        "summary carries the saturation grade: {expected}"
    );
    session.set_system_section(SystemPageSection::Hardware);
    let body = session.view_model().system_body;
    assert!(
        body.contains(&expected),
        "hardware body renders the owner health summary verbatim:\n{body}"
    );
}

#[test]
fn service_details_render_cgroup_memory_limit_row() {
    use taskforest_core::core::services::ServiceDiagnostics;
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    use taskmanager_shell::presentation::bytes;
    let mut session = Session::demo();
    let mut services = (*session
        .shell
        .projection()
        .services
        .as_ref()
        .expect("demo services"))
    .clone();
    for service in &mut services {
        service.diagnostics = ServiceDiagnostics {
            memory_current_bytes: Some(268_435_456),
            memory_max_bytes: Some(1_073_741_824),
            ..ServiceDiagnostics::default()
        };
    }
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(services)),
    );
    session.select_row(0);
    session.open_service_details();
    let text = session
        .view_model()
        .service_details
        .expect("service details projects");
    let expected = format!(
        "{}: {} / {}",
        t("svc.memory_limit"),
        bytes(268_435_456),
        bytes(1_073_741_824)
    );
    assert!(
        text.contains(&expected),
        "cgroup memory limit row renders owner format:\n{text}"
    );
}

#[test]
fn service_details_render_timer_and_socket_activation_rows() {
    use taskforest_core::core::services::ServiceDiagnostics;
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    let mut session = Session::demo();
    let mut services = (*session
        .shell
        .projection()
        .services
        .as_ref()
        .expect("demo services"))
    .clone();
    for service in &mut services {
        service.diagnostics = ServiceDiagnostics {
            next_trigger_realtime: Some("Thu 2026-12-11 12:00:00 UTC".to_owned()),
            triggers: vec!["backup.timer".to_owned()],
            triggered_by: vec!["sshd.socket".to_owned()],
            ..ServiceDiagnostics::default()
        };
    }
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(services)),
    );
    session.select_row(0);
    session.open_service_details();
    let text = session
        .view_model()
        .service_details
        .expect("service details projects");
    for needle in [
        format!("{}: Thu 2026-12-11 12:00:00 UTC", t("svc.next_trigger")),
        format!("{}: sshd.socket", t("svc.triggered_by")),
    ] {
        assert!(text.contains(&needle), "missing {needle:?} in:\n{text}");
    }
}

#[test]
fn service_details_render_the_supervisor_state_machine() {
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = Session::demo();
    let mut services = (*session
        .shell
        .projection()
        .services
        .as_ref()
        .expect("demo services"))
    .clone();
    services[0].load_state = "loaded".to_owned();
    services[0].active_state = "active".to_owned();
    services[0].sub_state = "running".to_owned();
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(services)),
    );
    session.select_row(0);
    session.open_service_details();
    let text = session
        .view_model()
        .service_details
        .expect("service details projects");
    for needle in [
        format!("{}: loaded", t("svc.load_state")),
        format!("{}: active", t("svc.active_state")),
        format!("{}: running", t("svc.sub_state")),
    ] {
        assert!(text.contains(&needle), "missing {needle:?} in:\n{text}");
    }
}

#[test]
fn health_surface_renders_read_only_filesystem_row_when_seeded() {
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::fixture::health::seed_shell_health;

    let mut session = Session::demo();
    seed_shell_health(&mut session.shell);
    session.set_system_section(SystemPageSection::Health);
    let body = session.view_model().system_body;
    let read_only = t("health.read_only");
    for needle in ["/srv/archive", "xfs", read_only] {
        assert!(body.contains(needle), "missing {needle:?} in:\n{body}");
    }
}

#[test]
fn health_surface_identifies_tmpfs_backing_when_seeded() {
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::fixture::health::seed_shell_health;

    let mut session = Session::demo();
    seed_shell_health(&mut session.shell);
    session.set_system_section(SystemPageSection::Health);
    let body = session.view_model().system_body;
    let needle = format!("/dev/shm · tmpfs · {}", t("disk.backing_tmpfs"));
    assert!(
        body.contains(&needle),
        "in-memory filesystem row carries its backing classification:\n{body}"
    );
}

#[test]
fn drain_alert_notifications_consumes_shell_queue_after_rule_fires() {
    use std::time::Duration;

    use taskforest_core::core::alerts::{
        AlertMetric, AlertRule, AlertSeverity, NotificationPolicy,
    };
    use taskforest_core::core::metrics::{CpuMetrics, CpuScalarObservations, ScalarObservation};
    use taskmanager_application::{
        AlertRuleImportMode, ManagedAlertRule, ManagedAlertRuleEdit, PlatformEventBatch,
    };
    use taskmanager_shell::fixture::edit_snapshot;

    let mut session = Session::demo();
    session.shell.set_alert_policy(NotificationPolicy {
        enabled: true,
        cooldown_ms: 0,
        ..NotificationPolicy::default()
    });
    session
        .shell
        .edit_alert_rules(ManagedAlertRuleEdit::Import {
            rules: vec![ManagedAlertRule::new(
                AlertRule::new(
                    "cpu-high",
                    AlertMetric::CpuUsagePercent,
                    AlertSeverity::Warning,
                    90.0,
                    Duration::ZERO,
                    0.0,
                ),
                true,
            )],
            mode: AlertRuleImportMode::Replace,
        })
        .expect("rule import");
    let base_ts = session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .map_or(0, |snapshot| snapshot.timestamp_ms);
    let tick = base_ts + 100_000;
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        snapshot.timestamp_ms = tick;
        snapshot.cpu = CpuMetrics::from_observations(CpuScalarObservations {
            global_usage_pct: ScalarObservation::available(95.0, tick),
            ..Default::default()
        });
    });
    session
        .shell
        .apply_platform_batch(PlatformEventBatch::default());
    session.drain_alert_notifications();
    assert!(
        session.shell.drain_alert_notifications().is_empty(),
        "NSH drain consumed the typed notification request"
    );
}

#[test]
fn storage_surface_renders_device_and_partition_topology_when_seeded() {
    use taskforest_core::core::DeviceState;
    use taskforest_core::core::metrics::{
        DiskPartition, DiskPartitionScalarObservations, ScalarObservation,
    };
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    const GIB: u64 = 1024 * 1024 * 1024;
    let mut session = Session::demo();
    let mut snap = (*session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .expect("demo snapshot"))
    .clone();
    let ts = 1_785_292_800_000;
    let mut data = DiskPartition::new("nvmedemo0p1");
    data.mount_point = "/data".to_owned();
    data.fs_type = "btrfs".to_owned();
    data.device_state = DeviceState::healthy(ts);
    data.apply_scalar_observations(DiskPartitionScalarObservations {
        capacity_bytes: ScalarObservation::available(200 * GIB, ts),
        used_bytes: ScalarObservation::available(50 * GIB, ts),
        free_bytes: ScalarObservation::available(150 * GIB, ts),
    });
    snap.disks[0].model = "DemoSSD 990".to_owned();
    snap.disks[0].partitions = vec![data];
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Snapshot(Box::new(Some(snap))),
    );

    let disk_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .map(|row| row.key.clone())
        .expect("demo disk row");
    session.select_device(&disk_key);
    let lines = session.view_model().disk_partition_lines;
    let joined = lines.join("\n");
    assert!(
        joined.contains("/dev/nvmedemo0p1 \u{00b7} /data \u{00b7} btrfs"),
        "partition topology line renders device/mount/type:\n{joined}"
    );

    session.set_system_section(SystemPageSection::Hardware);
    let body = session.view_model().system_body;
    assert!(
        body.contains("DemoSSD 990"),
        "storage section renders the seeded device identity:\n{body}"
    );
}

#[test]
fn process_surfaces_render_owner_credentials_from_canonical_metadata() {
    use taskforest_core::core::process::{ProcessMetadataObservations, ProcessOwner};
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::edit_processes;

    let mut session = Session::demo();
    edit_processes(&mut session.shell, |processes| {
        let processes = processes.as_mut().expect("demo processes");
        processes[0].apply_metadata_observations(ProcessMetadataObservations::current(
            ProcessOwner::opaque("alice"),
            None,
            42_000,
        ));
    });

    let row = &session.view_model().rows[0];
    let user_cell = row
        .cells
        .iter()
        .find(|(token, _)| *token == "User")
        .map(|(_, value)| value.as_str());
    assert_eq!(
        user_cell,
        Some("alice"),
        "table User column renders the canonical owner label"
    );

    session.select_row(0);
    session.open_properties();
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains(&format!("{}: alice", t("common.user"))),
        "properties overview renders the owning user:\n{text}"
    );
}

#[test]
fn memory_inventory_verifies_multi_channel_population_when_seeded() {
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::fixture::smbios_memory::seed_shell_memory_inventory;

    let mut session = Session::demo();
    seed_shell_memory_inventory(&mut session.shell);
    session.set_system_section(SystemPageSection::Hardware);
    let body = session.view_model().system_body;
    let expected_value = t("system.memory_channels_value")
        .replace("{count}", "2")
        .replace("{channels}", "ChannelA, ChannelB");
    for needle in [
        t("system.memory_channels").to_owned(),
        expected_value,
        "ChannelA-DIMM0".to_owned(),
        "ChannelB-DIMM0".to_owned(),
    ] {
        assert!(body.contains(&needle), "missing {needle:?} in:\n{body}");
    }
}

#[test]
fn alert_state_stays_visible_when_notification_delivery_disabled() {
    use std::time::Duration;

    use taskforest_core::core::alerts::{
        AlertMetric, AlertRule, AlertSeverity, NotificationPolicy,
    };
    use taskforest_core::core::metrics::{CpuMetrics, CpuScalarObservations, ScalarObservation};
    use taskmanager_application::{
        AlertRuleImportMode, AppAction, ManagedAlertRule, ManagedAlertRuleEdit, PlatformEventBatch,
    };
    use taskmanager_shell::fixture::edit_snapshot;

    let mut session = Session::demo();
    session.shell.set_alert_policy(NotificationPolicy {
        enabled: false,
        cooldown_ms: 0,
        ..NotificationPolicy::default()
    });
    session
        .shell
        .edit_alert_rules(ManagedAlertRuleEdit::Import {
            rules: vec![ManagedAlertRule::new(
                AlertRule::new(
                    "cpu-high",
                    AlertMetric::CpuUsagePercent,
                    AlertSeverity::Warning,
                    90.0,
                    Duration::ZERO,
                    0.0,
                ),
                true,
            )],
            mode: AlertRuleImportMode::Replace,
        })
        .expect("rule import");
    let base_ts = session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .map_or(0, |snapshot| snapshot.timestamp_ms);
    let tick = base_ts + 200_000;
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        snapshot.timestamp_ms = tick;
        snapshot.cpu = CpuMetrics::from_observations(CpuScalarObservations {
            global_usage_pct: ScalarObservation::available(95.0, tick),
            ..Default::default()
        });
    });
    session
        .shell
        .apply_platform_batch(PlatformEventBatch::default());
    session.drain_alert_notifications();
    assert!(
        session.shell.drain_alert_notifications().is_empty(),
        "disabled delivery queues no desktop notification"
    );

    session.act(AppAction::OpenAlerts);
    let alerts = session
        .view_model()
        .alerts
        .expect("alerts bar projects rows while open");
    assert_eq!(
        alerts.len(),
        1,
        "the fired alert stays visible on the surface despite disabled delivery"
    );
}

#[test]
fn battery_inventory_rows_follow_typed_observations() {
    use crate::bridge::perf::dynamic::battery_detail;
    use taskforest_core::core::percent::percent_text;
    use taskforest_core::core::power::BatteryScalarObservations;
    use taskforest_core::core::{BatteryInfo, ScalarObservation};
    use taskmanager_application::i18n::t;
    use taskmanager_shell::viewmodel::StatRow;

    fn row_value<'a>(rows: &'a [StatRow], label_key: &'static str) -> Option<&'a str> {
        let label = t(label_key);
        rows.iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value())
    }

    let mut battery = BatteryInfo::default();
    let absent = battery_detail(&battery, 0);
    for key in [
        "battery.voltage",
        "battery.power",
        "battery.cycles",
        "battery.health",
    ] {
        assert_eq!(
            row_value(&absent.stats, key),
            None,
            "unobserved {key} renders no fabricated row"
        );
    }
    battery.apply_scalar_observations(BatteryScalarObservations {
        voltage_uv: ScalarObservation::available(11_400_000, 1_000),
        power_w: ScalarObservation::available(12.5, 1_000),
        cycle_count: ScalarObservation::available(321, 1_000),
        energy_full_uwh: ScalarObservation::available(45_000_000.0, 1_000),
        energy_full_design_uwh: ScalarObservation::available(50_000_000.0, 1_000),
        ..BatteryScalarObservations::default()
    });
    let detail = battery_detail(&battery, 0);
    assert_eq!(row_value(&detail.stats, "battery.voltage"), Some("11.40 V"));
    assert_eq!(row_value(&detail.stats, "battery.power"), Some("12.5 W"));
    assert_eq!(row_value(&detail.stats, "battery.cycles"), Some("321"));
    assert_eq!(
        row_value(&detail.stats, "battery.health"),
        Some(percent_text(90.0).as_str()),
        "health row follows the owner degradation ratio"
    );
}

#[test]
fn cpu_detail_renders_numa_node_memory_and_hit_ratio_rows() {
    use taskforest_core::core::percent::percent_text;
    use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::edit_snapshot;
    use taskmanager_shell::viewmodel::StatRow;

    fn numa_row<'a>(rows: &'a [StatRow], key: &'static str) -> Option<&'a str> {
        let label = t(key).replace("{id}", "0");
        rows.iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value())
    }

    let mut session = Session::demo();
    let detail = session.view_model().perf_detail.expect("cpu detail");
    let expected_memory = UnitPreferences::default().format_quantity(
        32 * 1024 * 1024 * 1024,
        QuantityFamily::Memory,
        false,
    );
    assert_eq!(
        numa_row(&detail.stats, "cpu.numa_local_memory"),
        Some(expected_memory.as_str()),
        "local-memory row follows the fixture package fact"
    );
    assert_eq!(
        numa_row(&detail.stats, "cpu.numa_hit_ratio"),
        Some(percent_text(99.8).as_str()),
        "hit-ratio row follows the fixture package fact"
    );

    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        if let Some(package) = snapshot.cpu.packages.first_mut() {
            package.numa_node_ids = vec![0, 1];
        }
    });
    let detail = session.view_model().perf_detail.expect("cpu detail");
    let expected_memory = UnitPreferences::default().format_quantity(
        32 * 1024 * 1024 * 1024,
        QuantityFamily::Memory,
        false,
    );
    assert!(
        detail.stats.iter().any(|row| row.label()
            == t("cpu.numa_local_memory").replace("{id}", "0, 1")
            && row.value() == Some(expected_memory.as_str())),
        "multi-node package keys its row by every node identity:\n{:?}",
        detail
            .stats
            .iter()
            .map(|row| row.label())
            .collect::<Vec<_>>()
    );

    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        for package in &mut snapshot.cpu.packages {
            package.local_memory_bytes = None;
            package.numa_hit_ratio_pct = None;
        }
    });
    let detail = session.view_model().perf_detail.expect("cpu detail");
    assert_eq!(
        numa_row(&detail.stats, "cpu.numa_local_memory"),
        None,
        "unobserved local memory renders no fabricated row"
    );
    assert_eq!(
        numa_row(&detail.stats, "cpu.numa_hit_ratio"),
        None,
        "unobserved hit ratio renders no fabricated row"
    );
}

#[test]
fn dashboard_readouts_render_percentile_aggregates() {
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::TimelineMetric;

    let session = Session::demo();
    let series = session
        .shell
        .system_timeline_series(session.dashboard_window);
    let mut cpu: Vec<f32> = series
        .samples(TimelineMetric::Cpu)
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    assert!(!cpu.is_empty(), "demo history carries CPU samples");
    cpu.sort_by(|a, b| a.partial_cmp(b).expect("finite samples order"));
    let rank = (0.50 * cpu.len() as f64).ceil() as usize;
    let expected_p50 = cpu[rank.clamp(1, cpu.len()) - 1];

    let body = session.view_model().system_body;
    for key in ["dashboard.p50", "dashboard.p90", "dashboard.p99"] {
        assert!(
            body.contains(t(key)),
            "percentile label {key} renders:\n{body}"
        );
    }
    assert!(
        body.contains(&format!("{expected_p50:.1} %")),
        "P50 value follows the shared history samples:\n{body}"
    );
}

#[test]
fn properties_render_memory_trend_from_history_samples() {
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::edit_processes;
    use taskmanager_shell::presentation::memory_leak_trend_summary;

    let mut session = Session::demo();
    let rising: Vec<f32> = (0..60).map(|index| (256 + index) as f32 * 1024.0).collect();
    let expected = memory_leak_trend_summary(&rising).expect("owner trend verdict");
    edit_processes(&mut session.shell, |processes| {
        let processes = processes.as_mut().expect("demo processes");
        processes[0].mem_history = rising;
    });
    session.select_row(0);
    session.open_properties();
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains(&format!(
            "{}: {}",
            t("proc_insights.memory_trend"),
            expected
        )),
        "rendered trend line follows the owner classification:\n{text}"
    );

    edit_processes(&mut session.shell, |processes| {
        let processes = processes.as_mut().expect("demo processes");
        processes[0].mem_history = vec![1024.0; 60];
    });
    session.select_row(0);
    session.open_properties();
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains(&format!(
            "{}: {}",
            t("proc_insights.memory_trend"),
            t("proc_insights.memory_trend_stable")
        )),
        "flat history renders the stable verdict:\n{text}"
    );
}

#[test]
fn threads_facet_renders_context_switch_counts() {
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::process_insights::{
        process_insights_projection_from_snapshot, process_insights_snapshot,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = Session::demo();
    session.select_row(0);
    session.open_properties();
    let target = session
        .shell
        .process_properties_target()
        .expect("demo row freezes a properties target");
    let projection =
        process_insights_projection_from_snapshot(target.clone(), process_insights_snapshot())
            .expect("fixture snapshot projects for the frozen target");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains(&format!("{} 1234/56", t("proc_insights.ctx_switches"))),
        "voluntary/involuntary counters render on the thread row:\n{text}"
    );
    assert!(
        text.contains("77/\u{2014}"),
        "an unobserved counter side renders the shared dash:\n{text}"
    );
}

#[test]
fn connection_lines_render_socket_queue_depths() {
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::process_insights::{
        process_insights_projection_from_snapshot, process_insights_snapshot,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = Session::demo();
    session.select_row(0);
    session.open_properties();
    let target = session
        .shell
        .process_properties_target()
        .expect("demo row freezes a properties target");
    let projection =
        process_insights_projection_from_snapshot(target.clone(), process_insights_snapshot())
            .expect("fixture snapshot projects for the frozen target");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains(&format!("{} 4096/1024", t("proc_insights.queue_backlog"))),
        "send/receive queue depths render on the TCP connection line:\n{text}"
    );
}

#[test]
fn network_facet_renders_unix_socket_peer_topology() {
    use taskforest_core::core::process_telemetry::{
        ConnectionAddressFamily, ConnectionEndpoint, ConnectionState, ConnectionTransport,
        ProcessConnection,
    };
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::process_insights::{
        process_insights_projection_from_snapshot, process_insights_snapshot,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = Session::demo();
    session.select_row(0);
    session.open_properties();
    let target = session
        .shell
        .process_properties_target()
        .expect("demo row freezes a properties target");
    let mut snapshot = process_insights_snapshot();
    snapshot.network.connections.push(ProcessConnection {
        transport: ConnectionTransport::Local,
        family: ConnectionAddressFamily::Local,
        local: ConnectionEndpoint::Unspecified,
        remote: ConnectionEndpoint::Unspecified,
        state: ConnectionState::Established,
        provider_key: Some(9002.into()),
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    });
    let projection = process_insights_projection_from_snapshot(target.clone(), snapshot)
        .expect("fixture snapshot projects for the frozen target");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains(&format!("{} · 2", t("proc_insights.unix_sockets"))),
        "unix topology header carries both local endpoints:\n{text}"
    );
    assert!(
        text.contains("/run/taskmanager.sock · LISTEN"),
        "named listener renders with its listen state:\n{text}"
    );
    assert!(
        text.contains("ESTABLISHED · ino 9002"),
        "unnamed connected peer renders by inode:\n{text}"
    );
}

#[test]
fn properties_renders_memory_map_regions_from_facet() {
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::process_insights::{
        process_insights_projection_from_snapshot, process_insights_snapshot,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = Session::demo();
    session.select_row(0);
    session.open_properties();
    let target = session
        .shell
        .process_properties_target()
        .expect("demo row freezes a properties target");
    let projection =
        process_insights_projection_from_snapshot(target.clone(), process_insights_snapshot())
            .expect("fixture snapshot projects for the frozen target");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains(&format!("{} · 3", t("proc_insights.memory_maps"))),
        "memory-map header carries the fixture region count:\n{text}"
    );
    assert!(
        text.contains("/opt/app/telemetry-main r-xp"),
        "file-backed executable region renders path and perms:\n{text}"
    );
    assert!(
        text.contains("/dev/shm/taskforest-demo rw-s"),
        "shared-memory segment renders with shared permission:\n{text}"
    );
    assert!(
        text.contains(": 8/8"),
        "all eight facets report ready:\n{text}"
    );
}

#[test]
fn health_surface_renders_use_bottleneck_attribution() {
    use taskforest_core::core::ScalarObservation;
    use taskforest_core::core::metrics::{
        PressureWindow, ResourcePressure, SystemPressureSnapshot,
    };
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::fixture::edit_snapshot;
    use taskmanager_shell::presentation::use_bottleneck_summary;

    let resource = |avg10| {
        ScalarObservation::available(
            ResourcePressure::some_only(PressureWindow::new(avg10, avg10, avg10, 0)),
            1_000,
        )
    };
    let pressure = SystemPressureSnapshot {
        cpu: resource(2.0),
        memory: resource(42.0),
        io: resource(5.0),
    };
    let expected = use_bottleneck_summary(&pressure).expect("owner attribution");

    let mut session = Session::demo();
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        snapshot.pressure = Some(pressure);
    });
    session.set_system_section(SystemPageSection::Health);
    let body = session.view_model().system_body;
    assert!(
        body.contains(&format!("{}: {}", t("system.use_bottleneck"), expected)),
        "USE bottleneck line follows the owner attribution:\n{body}"
    );
}

#[test]
fn network_detail_renders_listening_ports_with_conflict_callout() {
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    let net_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("network:"))
        .expect("demo network")
        .key
        .clone();
    session.select_device(&net_key);
    let detail = session.view_model().perf_detail.expect("network detail");
    let rows: Vec<String> = detail
        .stats
        .iter()
        .map(|row| format!("{} = {}", row.label(), row.value().unwrap_or("—")))
        .collect();
    let joined = rows.join("\n");
    assert!(
        rows.iter()
            .any(|row| row.starts_with(&format!("{} = 3", t("net.listening_ports")))),
        "inventory header carries the fixture listener count:\n{joined}"
    );
    assert!(
        rows.iter().any(|row| row.contains("8080")
            && row.contains("4242 telemetry-main")
            && row.contains(t("net.port_conflict"))),
        "first 8080 listener carries the conflict callout:\n{joined}"
    );
    assert!(
        rows.iter()
            .any(|row| row.contains("8080") && row.contains("7777 other-daemon")),
        "second 8080 listener surfaces its rival owner:\n{joined}"
    );
    assert!(
        rows.iter().any(|row| row.contains("5353")),
        "unattributed UDP listener still renders:\n{joined}"
    );
}

#[test]
fn processes_page_projects_uninterruptible_sleep_share() {
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::edit_processes;
    use taskmanager_shell::presentation::uninterruptible_process_summary;

    let mut session = Session::demo();
    let mut expected = None;
    edit_processes(&mut session.shell, |processes| {
        let processes = processes.as_mut().expect("demo processes");
        for (index, process) in processes.iter_mut().enumerate() {
            process.status = if index == 0 { "D" } else { "S" }.to_owned();
        }
        expected = uninterruptible_process_summary(Some(processes.as_slice()));
    });
    let expected = expected.expect("owner D-state summary");
    assert!(
        expected.starts_with(&format!("{} 1 ·", t("proc.d_state"))),
        "exactly one fixture process sits in D state: {expected}"
    );
    assert_eq!(
        session.view_model().uninterruptible_summary.as_deref(),
        Some(expected.as_str()),
        "processes page projection carries the owner D-state diagnostic"
    );
}

#[test]
fn properties_render_mandatory_access_control_label() {
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::process_insights::{
        process_insights_projection_from_snapshot, process_insights_snapshot,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = Session::demo();
    session.select_row(0);
    session.open_properties();
    let target = session
        .shell
        .process_properties_target()
        .expect("demo row freezes a properties target");
    let projection =
        process_insights_projection_from_snapshot(target.clone(), process_insights_snapshot())
            .expect("fixture snapshot projects for the frozen target");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains(&format!(
            "{}: docker-default",
            t("proc_insights.security_profile")
        )),
        "MAC security profile renders from the isolation facet:\n{text}"
    );
}

#[test]
fn threads_facet_flags_zombie_threads_when_seeded() {
    use taskforest_core::core::process_telemetry::ThreadState;
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::process_insights::{
        process_insights_projection_from_snapshot, process_insights_snapshot,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = Session::demo();
    session.select_row(0);
    session.open_properties();
    let target = session
        .shell
        .process_properties_target()
        .expect("demo row freezes a properties target");
    let mut snapshot = process_insights_snapshot();
    snapshot.threads.threads[0].state = ThreadState::Zombie;
    let projection = process_insights_projection_from_snapshot(target.clone(), snapshot)
        .expect("fixture snapshot projects for the frozen target");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains(&format!("{}: 1", t("proc_insights.zombie_threads"))),
        "one seeded zombie thread renders the lifecycle-leak line:\n{text}"
    );
}

#[test]
fn open_files_facet_decodes_memfd_seals_when_seeded() {
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::process_insights::{
        process_insights_projection_from_snapshot, process_insights_snapshot,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = Session::demo();
    session.select_row(0);
    session.open_properties();
    let target = session
        .shell
        .process_properties_target()
        .expect("demo row freezes a properties target");
    let projection =
        process_insights_projection_from_snapshot(target.clone(), process_insights_snapshot())
            .expect("fixture snapshot projects for the frozen target");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains("F_SEAL_WRITE+F_SEAL_SHRINK+F_SEAL_GROW"),
        "fixture memfd seals decode onto the open-file row:\n{text}"
    );
    assert!(
        text.contains(&format!("{} F_SEAL_WRITE", t("proc_insights.seals"))),
        "seals segment is labeled:\n{text}"
    );
}

#[test]
fn threads_facet_breaks_down_off_cpu_blocking_by_kind() {
    use taskforest_core::core::process_telemetry::ThreadWaitKind;
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::process_insights::{
        process_insights_projection_from_snapshot, process_insights_snapshot,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = Session::demo();
    session.select_row(0);
    session.open_properties();
    let target = session
        .shell
        .process_properties_target()
        .expect("demo row freezes a properties target");
    let mut snapshot = process_insights_snapshot();
    snapshot.threads.threads[0].wait_kind = Some(ThreadWaitKind::RunQueue);
    snapshot.threads.threads[0].run_queue_wait_ns = Some(2_500_000);
    snapshot.threads.threads[1].wait_kind = Some(ThreadWaitKind::KernelLock);
    let projection = process_insights_projection_from_snapshot(target.clone(), snapshot)
        .expect("fixture snapshot projects for the frozen target");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains(&format!(
            "{}: runq 1 · 2.5ms · lock 1",
            t("proc_insights.off_cpu")
        )),
        "off-CPU breakdown distinguishes runqueue from lock waits:\n{text}"
    );
}

#[test]
fn properties_render_handle_leak_trend_from_history_samples() {
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::edit_processes;
    use taskmanager_shell::presentation::handle_leak_trend_summary;

    let mut session = Session::demo();
    let rising: Vec<f32> = (0..60).map(|index| (128 + index) as f32).collect();
    let expected = handle_leak_trend_summary(&rising).expect("owner handle trend verdict");
    edit_processes(&mut session.shell, |processes| {
        let processes = processes.as_mut().expect("demo processes");
        processes[0].handle_history = rising;
    });
    session.select_row(0);
    session.open_properties();
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text");
    assert!(
        text.contains(&format!(
            "{}: {}",
            t("proc_insights.handle_trend"),
            expected
        )),
        "rendered handle trend line follows the owner classification:\n{text}"
    );
}
