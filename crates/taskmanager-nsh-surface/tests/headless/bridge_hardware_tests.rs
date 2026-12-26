//! Hardware-body and snapshot-export bridge tests (split from the
//! pages census file by the line guard).

use super::Session;
use taskmanager_application::{AppAction, AppPage};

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
    let memory = view
        .groups
        .iter()
        .find(|group| group.title == t("system.section.memory"))
        .expect("memory group");
    assert!(
        memory
            .rows
            .iter()
            .any(|(label, _)| label == t("common.memory")),
        "memory card carries installed capacity: {:?}",
        memory.rows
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
    session.act(AppAction::SelectPage(AppPage::Services));
    session.open_service_details();
    let text = session
        .view_model()
        .service_details
        .expect("service details projects")
        .text();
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
    session.act(AppAction::SelectPage(AppPage::Services));
    session.open_service_details();
    let text = session
        .view_model()
        .service_details
        .expect("service details projects")
        .text();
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
    session.act(AppAction::SelectPage(AppPage::Services));
    session.open_service_details();
    let text = session
        .view_model()
        .service_details
        .expect("service details projects")
        .text();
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
fn health_surface_renders_storage_pool_topology_when_seeded() {
    use taskmanager_application::i18n::{Language, t, with_language};
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::fixture::health::seed_shell_storage_pools;

    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_shell_storage_pools(&mut session.shell);
        session.set_system_section(SystemPageSection::Health);
        let body = session.view_model().system_body;
        for needle in [
            "md0 · RAID raid1 · Members 2 · Rebuild 42.5% · Degraded Yes",
            "sda1 (online), sdb1 (failed)",
            "tank · Btrfs · Members 2 · Rebuild — · Degraded No",
        ] {
            assert!(body.contains(needle), "missing {needle:?} in:\n{body}");
        }
        assert!(body.contains(t("health.storage_pools")));
    });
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
    use taskmanager_application::i18n::{Language, with_language};
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    const GIB: u64 = 1024 * 1024 * 1024;
    // The host locale owns the copy; the partition line is spelled by the
    // English catalog, so the test pins it instead of following the
    // machine.
    with_language(Language::En, || {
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
            joined.contains("nvmedemo0p1"),
            "partition topology line renders the seeded device name:\n{joined}"
        );
        assert!(
            joined.contains("\u{00b7} /data \u{00b7} btrfs"),
            "partition topology line renders mount point and filesystem:\n{joined}"
        );
        assert!(
            joined.contains("50.0 GiB")
                && joined.contains("150.0 GiB Free")
                && joined.contains("25%"),
            "partition topology line renders capacity facts:\n{joined}"
        );

        session.set_system_section(SystemPageSection::Hardware);
        let body = session.view_model().system_body;
        assert!(
            body.contains("DemoSSD 990"),
            "storage section renders the seeded device identity:\n{body}"
        );
    })
}

#[test]
fn process_surfaces_render_owner_credentials_from_canonical_metadata() {
    use taskforest_core::core::process::{ProcessMetadataObservations, ProcessOwner};
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::edit_processes;

    let mut session = Session::focused_flat_demo();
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
        .expect("open properties surface projects text")
        .text();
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

#[path = "bridge_hardware_tests/telemetry.rs"]
mod telemetry;
