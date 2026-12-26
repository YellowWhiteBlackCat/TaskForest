use super::super::Session;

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
fn cpu_detail_renders_numa_thrashing_alert_for_low_hit_ratio() {
    use taskforest_core::core::percent::percent_text;
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::edit_snapshot;
    use taskmanager_shell::viewmodel::StatRow;

    fn row<'a>(rows: &'a [StatRow], label: &str) -> Option<&'a str> {
        rows.iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value())
    }

    let mut session = Session::demo();
    let detail = session.view_model().perf_detail.expect("cpu detail");
    assert_eq!(
        row(&detail.stats, t("cpu.numa_thrashing")),
        None,
        "healthy fixture hit ratio raises no thrashing warning"
    );
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        if let Some(package) = snapshot.cpu.packages.first_mut() {
            package.numa_node_ids = vec![0, 1];
            package.numa_hit_ratio_pct = Some(82.5);
        }
    });
    let detail = session.view_model().perf_detail.expect("cpu detail");
    let summary =
        row(&detail.stats, t("cpu.numa_thrashing")).expect("remote-access warning is rendered");
    assert!(
        summary.contains("S0") && summary.contains(&percent_text(17.5)),
        "summary names the worst package and its observed remote percentage: {summary}"
    );
    let package_row = row(&detail.stats, "S0 · N0,1").expect("per-package warning row");
    assert!(
        package_row.contains(&percent_text(17.5)) && package_row.contains(&percent_text(82.5)),
        "row carries observed remote and local percentages: {package_row}"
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
    session.focus_demo_leaf(4201);
    session.open_properties();
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text")
        .text();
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
        .expect("open properties surface projects text")
        .text();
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
    session.focus_demo_leaf(4201);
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
        .expect("open properties surface projects text")
        .text();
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
    session.focus_demo_leaf(4201);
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
        .expect("open properties surface projects text")
        .text();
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
    session.focus_demo_leaf(4201);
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
        .expect("open properties surface projects text")
        .text();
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
    session.focus_demo_leaf(4201);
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
        .expect("open properties surface projects text")
        .text();
    assert!(
        text.contains(&format!("{} · 3", t("proc_insights.memory_maps"))),
        "memory-map header carries the fixture region count:\n{text}"
    );
    assert!(
        text.contains(t("proc_insights.memory_rollup"))
            && text.contains(t("proc_insights.rollup_rss"))
            && text.contains(t("proc_insights.rollup_private")),
        "memory-map facet renders the smaps-rollup summary tier:\n{text}"
    );
    assert!(
        text.contains("/opt/app/telemetry-main r-xp"),
        "file-backed executable region renders path and perms:\n{text}"
    );
    assert!(
        text.contains("/dev/shm/taskforest-demo rwxs"),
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
    session.focus_demo_leaf(4201);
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
        .expect("open properties surface projects text")
        .text();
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
    session.focus_demo_leaf(4201);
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
        .expect("open properties surface projects text")
        .text();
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
    session.focus_demo_leaf(4201);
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
        .expect("open properties surface projects text")
        .text();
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
    session.focus_demo_leaf(4201);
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
        .expect("open properties surface projects text")
        .text();
    assert!(
        text.contains(&format!(
            "{}: runq 1 · 2.5ms · lock 2",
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
    session.focus_demo_leaf(4201);
    session.open_properties();
    let text = session
        .view_model()
        .properties
        .expect("open properties surface projects text")
        .text();
    assert!(
        text.contains(&format!(
            "{}: {}",
            t("proc_insights.handle_trend"),
            expected
        )),
        "rendered handle trend line follows the owner classification:\n{text}"
    );
}
