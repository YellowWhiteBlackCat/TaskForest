use super::Session;
use taskmanager_application::i18n::t;
use taskmanager_shell::viewmodel::StatRow;

#[test]
fn sidebar_devices_follow_categories_overrides_and_order() {
    let mut session = Session::demo();
    let baseline = session.view_model().sidebar_devices.clone();
    let cpu = baseline.iter().find(|row| row.key == "cpu");
    assert!(cpu.is_some(), "cpu sidebar row is present by default");
    // Category switch hides every gpu row when no override exists.
    let gpu_keys: Vec<String> = baseline
        .iter()
        .map(|row| row.key.clone())
        .filter(|key| key.starts_with("gpu:"))
        .collect();
    let mut snapshot = (*session.config_snapshot).clone();
    snapshot.show_gpus = false;
    session.apply_config_snapshot(std::sync::Arc::new(snapshot.clone()));
    assert!(
        session
            .view_model()
            .sidebar_devices
            .iter()
            .all(|row| !row.key.starts_with("gpu:")),
        "show_gpus=false hides gpu rows"
    );
    // A concrete-device override wins over the category switch.
    if let Some(gpu_key) = gpu_keys.first() {
        snapshot.sidebar_device_overrides =
            vec![taskforest_core::config::SidebarDeviceOverrideConfig {
                device: gpu_key.clone(),
                visible: true,
            }];
        session.apply_config_snapshot(std::sync::Arc::new(snapshot));
        let model = session.view_model();
        let keys: Vec<&str> = model
            .sidebar_devices
            .iter()
            .map(|row| row.key.as_str())
            .collect();
        assert!(
            keys.contains(&gpu_key.as_str()),
            "override re-shows the gpu row"
        );
        assert_eq!(
            keys.iter().filter(|key| **key == gpu_key.as_str()).count(),
            1
        );
    }
    // Persisted order moves the named device first.
    let mut session = Session::demo();
    let keys_before: Vec<String> = session
        .view_model()
        .sidebar_devices
        .iter()
        .map(|row| row.key.clone())
        .collect();
    if keys_before.len() >= 2 {
        let mut snapshot = (*session.config_snapshot).clone();
        snapshot.sidebar_order = vec![keys_before[1].clone()];
        session.apply_config_snapshot(std::sync::Arc::new(snapshot));
        let keys_after: Vec<String> = session
            .view_model()
            .sidebar_devices
            .iter()
            .map(|row| row.key.clone())
            .collect();
        assert_eq!(keys_after.first(), Some(&keys_before[1]));
    }
}

#[test]
fn sidebar_drag_previews_clamps_and_persists_width() {
    let mut session = Session::demo();
    let start = session.sidebar_width();
    session.begin_sidebar_drag(100.0);
    session.drag_sidebar_to(160.0);
    assert_eq!(session.view_model().sidebar_width, start + 60.0);
    session.end_sidebar_drag();
    assert_eq!(session.config_snapshot.sidebar_width, start + 60.0);
    session.begin_sidebar_drag(0.0);
    session.drag_sidebar_to(100_000.0);
    session.end_sidebar_drag();
    assert_eq!(session.config_snapshot.sidebar_width, 460.0);
    assert_eq!(session.view_model().sidebar_width, 460.0);
    session.select_device("cpu");
    assert_eq!(session.view_model().selected_device.as_deref(), Some("cpu"));
}

#[test]
fn device_series_and_sidebar_sparkline_project() {
    let mut session = Session::demo();
    // Sidebar cpu row carries the timeline sparkline.
    let model = session.view_model();
    let cpu_row = model
        .sidebar_devices
        .iter()
        .find(|row| row.key == "cpu")
        .expect("cpu sidebar row");
    assert!(!cpu_row.spark.is_empty(), "cpu sidebar sparkline projects");
    // Selecting a disk swaps the disk chart to activity % (peak 100).
    let key = model
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .expect("fixture disk")
        .key
        .clone();
    session.select_device(&key);
    let model = session.view_model();
    assert!(model.disk_peak100, "selected disk uses activity peak");
    assert_eq!(model.selected_device.as_deref(), Some(key.as_str()));
}

#[test]
fn sidebar_edit_mode_shows_hidden_and_toggles_override() {
    let mut session = Session::demo();
    let gpu_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("gpu:"))
        .map(|row| row.key.clone());
    let mut snapshot = (*session.config_snapshot).clone();
    snapshot.show_gpus = false;
    session.apply_config_snapshot(std::sync::Arc::new(snapshot));
    assert!(
        session
            .view_model()
            .sidebar_devices
            .iter()
            .all(|row| !row.key.starts_with("gpu:"))
    );
    session.toggle_sidebar_edit();
    assert!(session.view_model().sidebar_edit);
    if let Some(key) = gpu_key.clone() {
        let model = session.view_model();
        let gpu_row = model
            .sidebar_devices
            .iter()
            .find(|row| row.key == key)
            .expect("edit mode lists hidden devices");
        assert!(!gpu_row.visible);
        session.toggle_device_override(&key);
        let model = session.view_model();
        let shown = model
            .sidebar_devices
            .iter()
            .find(|row| row.key == key)
            .expect("gpu row still listed");
        assert!(shown.visible, "override re-shows the device");
        session.toggle_device_override(&key);
        let model = session.view_model();
        let hidden = model
            .sidebar_devices
            .iter()
            .find(|row| row.key == key)
            .expect("gpu row still listed in edit mode");
        assert!(!hidden.visible);
        // Reorder persists the full key order.
        let before: Vec<String> = session
            .view_model()
            .sidebar_devices
            .iter()
            .map(|row| row.key.clone())
            .collect();
        if before.len() >= 2 {
            session.move_device(&before[1].clone(), true);
            let after: Vec<String> = session
                .view_model()
                .sidebar_devices
                .iter()
                .map(|row| row.key.clone())
                .collect();
            assert_eq!(after.first(), before.get(1));
        }
    }
}

fn row_value<'a>(rows: &'a [StatRow], label_key: &'static str) -> Option<&'a str> {
    let label = t(label_key);
    rows.iter()
        .find(|row| row.label() == label)
        .and_then(|row| row.value())
}

#[test]
fn sidebar_edits_preserve_offline_order_and_reject_unknown_overrides() {
    let mut session = Session::demo();
    let mut snapshot = (*session.config_snapshot).clone();
    snapshot.sidebar_order = vec![
        "disk:offline-fixture".to_owned(),
        "cpu".to_owned(),
        "memory".to_owned(),
    ];
    session.apply_config_snapshot(std::sync::Arc::new(snapshot));
    session.toggle_sidebar_edit();
    let before = session.config_snapshot.sidebar_device_overrides.clone();
    session.toggle_device_override("disk:offline-fixture");
    assert_eq!(session.config_snapshot.sidebar_device_overrides, before);
    session.move_device("not-a-rendered-device", true);
    assert_eq!(
        session.config_snapshot.sidebar_order,
        ["disk:offline-fixture", "cpu", "memory"]
    );
    session.move_device("memory", true);
    assert_eq!(
        session.config_snapshot.sidebar_order.first(),
        Some(&"memory".to_owned())
    );
    assert!(session
        .config_snapshot
        .sidebar_order
        .iter()
        .any(|key| key == "disk:offline-fixture"));
}

#[test]
fn sidebar_captions_replicate_gpui_lines() {
    let session = Session::demo();
    let model = session.view_model();
    let cpu = model
        .sidebar_devices
        .iter()
        .find(|row| row.key == "cpu")
        .expect("cpu row");
    assert_eq!(cpu.cap1, "Intel(R) Core(TM) Ultra 7 358H");
    assert!(cpu.cap2.contains('%'), "cpu usage caption: {}", cpu.cap2);
    let memory = model
        .sidebar_devices
        .iter()
        .find(|row| row.key == "memory")
        .expect("memory row");
    assert!(
        memory.cap1.contains(" / "),
        "memory used/total: {}",
        memory.cap1
    );
    assert!(memory.cap2.contains('%'), "memory percent: {}", memory.cap2);
    let disk = model
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .expect("disk row");
    assert_eq!(disk.title, "TiPro9000 2TB");
    assert!(
        disk.cap1.contains('%'),
        "disk activity caption: {}",
        disk.cap1
    );
    assert!(
        disk.cap2.starts_with("nvme0n1") && disk.cap2.contains("NVMe SSD"),
        "disk base/type caption: {}",
        disk.cap2
    );
    let net = model
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("network:"))
        .expect("network row");
    assert!(net.title.contains("wlan0"), "nic heading: {}", net.title);
    assert!(
        net.cap1.contains(t("sidebar.send_label")),
        "send/recv caption: {}",
        net.cap1
    );
    let gpu = model
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("gpu:"))
        .expect("gpu row");
    assert!(
        gpu.title.contains("Intel Graphics"),
        "gpu identity heading: {}",
        gpu.title
    );
}

#[test]
fn perf_detail_cpu_default_projects_live_spec_and_core_labels() {
    let session = Session::demo();
    let detail = session
        .view_model()
        .perf_detail
        .expect("default cpu detail projects");
    assert_eq!(detail.key, "cpu");
    assert_eq!(detail.title, t("common.cpu"));
    assert_eq!(detail.subtitle, "Intel(R) Core(TM) Ultra 7 358H");
    assert!(
        row_value(&detail.stats, "common.utilization").is_some_and(|v| v.contains('%')),
        "utilization row carries the observed percent"
    );
    assert_eq!(row_value(&detail.stats, "cpu.processes"), Some("347"));
    assert!(row_value(&detail.stats, "common.up_time").is_some());
    assert!(
        row_value(&detail.stats, "cpu.cpufreq_driver").is_some_and(|v| v.contains("intel_pstate")),
        "spec rows project the policy facts"
    );
    assert!(
        !detail.core_labels.is_empty()
            && detail.core_labels.iter().any(|label| label.contains('%')),
        "per-core labels project measured usage: {:?}",
        detail.core_labels
    );
}

#[test]
fn perf_detail_memory_rows_follow_gpui_order_and_gates() {
    let mut session = Session::demo();
    session.select_device("memory");
    let detail = session
        .view_model()
        .perf_detail
        .expect("memory detail projects");
    assert_eq!(detail.key, "memory");
    assert!(detail.subtitle.starts_with(t("mem.total")));
    let labels: Vec<&str> = detail.stats.iter().map(|row| row.label()).collect();
    assert_eq!(
        &labels[..4],
        &[
            t("mem.in_use"),
            t("mem.available"),
            t("mem.hardware_reserved"),
            t("mem.cached")
        ]
    );
    assert_eq!(
        labels[4],
        t("mem.buffers"),
        "buffers gate inserts at index 4"
    );
    assert!(labels.contains(&t("mem.committed")));
    assert!(labels.contains(&t("mem.zram_swap")));
    assert!(labels.contains(&t("mem.usage_rate")));
    assert!(
        row_value(&detail.stats, "mem.in_use").is_some_and(|v| v.contains('(')),
        "in-use row shows the observed percent pair"
    );
}

#[test]
fn perf_detail_disk_network_gpu_project_titles_vitals_and_lanes() {
    let mut session = Session::demo();
    let keys: Vec<String> = session
        .view_model()
        .sidebar_devices
        .iter()
        .map(|row| row.key.clone())
        .collect();
    let disk_key = keys
        .iter()
        .find(|key| key.starts_with("disk:"))
        .expect("demo disk")
        .clone();
    session.select_device(&disk_key);
    let model = session.view_model();
    let detail = model.perf_detail.as_ref().expect("disk detail projects");
    assert_eq!(detail.title, "TiPro9000 2TB");
    assert!(
        detail.vital.as_deref().is_some_and(|v| v.contains(" / ")),
        "disk vital line carries used/total"
    );
    assert_eq!(detail.stats[0].label(), t("device.status"));
    assert!(row_value(&detail.stats, "disk.active_time").is_some_and(|v| v.contains('%')));
    assert!(row_value(&detail.stats, "disk.read").is_some_and(|v| v != "—"));
    assert!(
        !model.disk_read_series.is_empty() && !model.disk_write_series.is_empty(),
        "selected disk projects both direction lanes"
    );
    assert!(
        model.disk_lane_peak > 0.0,
        "shared lane peak is floored positive"
    );

    let net_key = keys
        .iter()
        .find(|key| key.starts_with("network:"))
        .expect("demo network")
        .clone();
    session.select_device(&net_key);
    let model = session.view_model();
    let detail = model.perf_detail.as_ref().expect("network detail projects");
    assert!(
        detail.title.contains("TaskForest Lab") && detail.title.contains("wlan0"),
        "wireless title surfaces the SSID: {}",
        detail.title
    );
    assert_eq!(detail.subtitle, "192.168.1.42");
    assert!(detail.vital.is_some(), "network vital line projects");
    assert_eq!(row_value(&detail.stats, "net.ipv4"), Some("192.168.1.42"));
    assert!(row_value(&detail.stats, "net.receive").is_some_and(|v| v != "—"));
    assert!(
        !model.net_rx_series.is_empty() && !model.net_tx_series.is_empty(),
        "selected adapter projects rx/tx lanes"
    );

    let gpu_key = keys
        .iter()
        .find(|key| key.starts_with("gpu:"))
        .expect("demo gpu")
        .clone();
    session.select_device(&gpu_key);
    let detail = session
        .view_model()
        .perf_detail
        .expect("gpu detail projects");
    assert_eq!(detail.stats[0].label(), t("device.status"));
    assert!(row_value(&detail.stats, "common.utilization").is_some_and(|v| v.contains('%')));
    assert_eq!(row_value(&detail.stats, "common.driver"), Some("xe"));
    assert!(row_value(&detail.stats, "common.temperature").is_some_and(|v| v.contains("48")));
}

#[test]
fn perf_detail_unknown_device_is_absent_not_fabricated() {
    let mut session = Session::demo();
    session.select_device("disk:no-such-device");
    assert!(
        session.view_model().perf_detail.is_none(),
        "an unknown device key projects no detail page"
    );
}

#[test]
fn swap_and_per_core_series_project_from_demo_history() {
    let session = Session::demo();
    let model = session.view_model();
    assert!(model.has_swap, "demo snapshot carries an 8 GiB swap total");
    assert!(
        !model.swap_series.is_empty(),
        "swap headline lane projects from correlated history"
    );
    assert!(
        !model.per_core_series.is_empty()
            && model
                .per_core_series
                .iter()
                .all(|series| !series.is_empty()),
        "every per-core lane projects its tail"
    );
    assert_eq!(
        model.per_core_series.len(),
        model
            .perf_detail
            .as_ref()
            .expect("cpu detail")
            .core_labels
            .len(),
        "per-core lanes align with the detail core labels"
    );
}

#[test]
fn selected_disk_projects_aggregate_lane_beside_activity() {
    let mut session = Session::demo();
    let disk_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .map(|row| row.key.clone())
        .expect("demo disk row");
    session.select_device(&disk_key);
    let model = session.view_model();
    assert!(
        !model.disk_aggregate_series.is_empty(),
        "selected disk projects the aggregate throughput lane"
    );
    assert!(
        !model.disk_series.is_empty(),
        "selected disk keeps its activity lane as the secondary series"
    );
    assert!(model.battery_series.is_empty() && model.fan_series.is_empty());
}

#[test]
fn dynamic_series_stay_absent_until_their_device_is_selected() {
    let session = Session::demo();
    let model = session.view_model();
    assert!(model.battery_series.is_empty());
    assert!(model.battery_power_series.is_empty());
    assert!(model.fan_series.is_empty());
    assert!(model.fan_temperature_series.is_empty());
    assert_eq!(
        model.fan_peak, 1000.0,
        "fan peak floors at 1000 with no samples"
    );
    assert!(
        model.gpu_engine_series.is_empty(),
        "demo GPU declares no engines, so no engine lanes are fabricated"
    );
    let failed = Session::failed("boom".to_owned()).view_model();
    assert!(!failed.has_swap);
    assert!(failed.swap_series.is_empty());
    assert_eq!(failed.fan_peak, 1000.0);
}

const GIB: u64 = 1024 * 1024 * 1024;

fn seed_demo_disk_partitions(session: &mut Session) {
    use taskforest_core::core::metrics::{
        DiskPartition, DiskPartitionScalarObservations, ScalarObservation,
    };
    use taskforest_core::core::{DeviceState, FailureKind};
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    let mut snap = (*session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .expect("demo snapshot"))
    .clone();
    let ts = 1_785_292_800_000;
    let mut root = DiskPartition::new("nvme0n1p1");
    root.mount_point = "/".to_owned();
    root.fs_type = "ext4".to_owned();
    root.device_state = DeviceState::healthy(ts);
    root.apply_scalar_observations(DiskPartitionScalarObservations {
        capacity_bytes: ScalarObservation::available(100 * GIB, ts),
        used_bytes: ScalarObservation::available(40 * GIB, ts),
        free_bytes: ScalarObservation::available(60 * GIB, ts),
    });
    let mut boot = DiskPartition::new("nvme0n1p2");
    boot.mount_point = "/boot".to_owned();
    boot.fs_type = "vfat".to_owned();
    boot.device_state = DeviceState::healthy(ts);
    let mut spare = DiskPartition::new("nvme0n1p3");
    spare.device_state = DeviceState::healthy(ts);
    spare.apply_scalar_observations(DiskPartitionScalarObservations::unavailable(
        FailureKind::Unsupported,
    ));
    snap.disks[0].partitions = vec![root, boot, spare];
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Snapshot(Box::new(Some(snap))),
    );
}

#[test]
fn disk_partition_panel_projects_mounted_unmounted_and_empty_states() {
    let mut session = Session::demo();
    let disk_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .map(|row| row.key.clone())
        .expect("demo disk row");
    session.select_device(&disk_key);
    let model = session.view_model();
    assert_eq!(
        model.disk_partition_lines,
        vec![t("disk.no_partitions").to_owned()],
        "partition-less disk renders the honest empty line"
    );
    assert_eq!(
        model.disk_usage_lines,
        vec![t("disk.usage_no_mounts").to_owned()]
    );

    seed_demo_disk_partitions(&mut session);
    session.select_device(&disk_key);
    let lines = session.view_model().disk_partition_lines;
    let joined = lines.join("\n");
    assert!(
        joined.contains("nvme0n1p1 · / · ext4"),
        "mounted label replicates GPUI partition device/mount/type semantics:\n{joined}"
    );
    assert!(
        lines.iter().any(|line| line.contains(" / ")
            && line.contains(t("disk.free"))
            && line.contains('%')),
        "mounted usage line carries pair/free/percent:\n{joined}"
    );
    assert!(
        joined.contains("/boot") && lines.iter().any(|line| line == t("disk.usage_unavailable")),
        "unobserved mounted partition renders the typed unavailable line:\n{joined}"
    );
    assert!(
        lines.iter().any(|line| line.contains("nvme0n1p3")),
        "unmounted summary names the spare partition:\n{joined}"
    );
}

#[test]
fn directory_usage_panel_projects_totals_entries_and_targeting() {
    use taskforest_core::core::metrics::ScalarObservation;
    use taskforest_core::core::{
        DirectoryScanId, DirectoryScanStatus, DirectoryScanTotals, DirectoryUsageEntry,
        DirectoryUsageSnapshot, FailureKind,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    let mut session = Session::demo();
    seed_demo_disk_partitions(&mut session);
    let disk_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .map(|row| row.key.clone())
        .expect("demo disk row");
    let mut totals = DirectoryScanTotals::fresh(10);
    totals.files_counted = 123;
    totals.directories_visited = 7;
    let snapshot = DirectoryUsageSnapshot {
        scan_id: DirectoryScanId::new(1),
        root: "/".to_owned(),
        status: DirectoryScanStatus::Completed,
        entries: vec![
            DirectoryUsageEntry {
                path: String::new(),
                depth: 0,
                size_bytes: ScalarObservation::available(50 * GIB, 10),
                file_count: ScalarObservation::available(100, 10),
                unreadable: None,
            },
            DirectoryUsageEntry {
                path: "proc".to_owned(),
                depth: 1,
                size_bytes: ScalarObservation::unavailable(FailureKind::PermissionDenied),
                file_count: ScalarObservation::unavailable(FailureKind::PermissionDenied),
                unreadable: Some(FailureKind::PermissionDenied),
            },
        ],
        totals,
    };
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::DirectoryUsage(Some(snapshot)),
    );
    session.select_device(&disk_key);
    let lines = session.view_model().disk_usage_lines;
    let joined = lines.join("\n");
    assert!(joined.contains("/boot"), "mount targets line:\n{joined}");
    assert!(
        joined.contains(t("disk.usage_completed")),
        "status:\n{joined}"
    );
    assert!(
        joined.contains("123") && joined.contains(t("disk.usage_files")),
        "totals row:\n{joined}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("proc") && line.contains(t("disk.usage_unreadable"))),
        "unreadable entry renders the typed line, not zero:\n{joined}"
    );
    // The largest scanned entry renders as a top-entry line with its
    // owner-formatted size (StorageTopAccessedFiles surface).
    use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
    let largest =
        UnitPreferences::default().format_quantity(50 * GIB, QuantityFamily::Drive, false);
    assert!(
        lines.iter().any(|line| line.contains(&largest)),
        "largest entry renders with owner size format:\n{joined}"
    );

    // A snapshot rooted outside every mount of this disk is not its own.
    let mut foreign = DirectoryUsageSnapshot {
        scan_id: DirectoryScanId::new(2),
        root: "relative/path".to_owned(),
        status: DirectoryScanStatus::Completed,
        entries: Vec::new(),
        totals: DirectoryScanTotals::fresh(10),
    };
    foreign.totals.files_counted = 999;
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::DirectoryUsage(Some(foreign)),
    );
    let lines = session.view_model().disk_usage_lines;
    assert!(
        lines.iter().any(|line| line == t("disk.usage_idle")),
        "foreign-root snapshot stays idle for this disk: {lines:?}"
    );
}

#[test]
fn smart_details_dialog_projects_gpui_rows_and_gates_on_visibility() {
    use crate::bridge::{SmartAction, SmartEvidence, SmartFactKind};
    use taskforest_core::core::identity::DeviceGeneration;
    use taskforest_core::core::metrics::SmartAvailability;
    use taskmanager_application::{AppAction, AppPage};
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    let disk_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .map(|row| row.key.clone())
        .expect("demo disk row");
    session.select_device(&disk_key);
    assert!(
        session.view_model().smart_entry.is_none(),
        "fixture disk exposes no SMART section"
    );
    assert!(
        session.view_model().smart_details.is_none(),
        "dialog never opens for a disk without a SMART section"
    );

    let mut snap = (*session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .expect("demo snapshot"))
    .clone();
    snap.disks[0].device_generation = DeviceGeneration::INITIAL;
    snap.disks[0].smart_availability = SmartAvailability::Available;
    snap.disks[0].smart_temperature_c = Some(41.0);
    snap.disks[0].smart_temp_critical_c = Some(80.0);
    snap.disks[0].smart_temperature_sensors_c = vec![36.5];
    snap.disks[0].smart_percent_used = Some(12.0);
    snap.disks[0].smart_power_on_hours = Some(9000);
    snap.disks[0].smart_unsafe_shutdowns = Some(3);
    snap.disks[0].smart_critical_warning = Some(false);
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Snapshot(Box::new(Some(snap))),
    );
    session.select_device(&disk_key);
    let lease = session.view_model().smart_entry.expect("read-only entry");
    assert!(session.view_model().smart_details.is_none());
    session.smart_action(SmartAction::Open(lease));
    let details = session.view_model().smart_details.expect("SMART dialog");
    let SmartEvidence::Readout { facts, alert } = details.evidence else {
        panic!("SMART target should be current");
    };
    for (kind, value) in [
        (SmartFactKind::Temperature, "41 °C"),
        (SmartFactKind::CriticalTemperature, "80 °C"),
        (SmartFactKind::Endurance, "12%"),
        (SmartFactKind::PowerOn, "9000 h"),
        (SmartFactKind::UnsafeShutdowns, "3"),
    ] {
        assert!(
            facts
                .iter()
                .any(|fact| fact.kind == kind && fact.value.starts_with(value))
        );
    }
    assert_eq!(alert, None);
    session.close_smart_details();
    assert!(session.view_model().smart_details.is_none());
}

#[test]
fn cpu_detail_projects_msr_empty_section_and_thermal_segments() {
    let session = Session::demo();
    let detail = session
        .view_model()
        .perf_detail
        .expect("cpu detail projects");
    // The demo MSR session is Ready with an empty package inventory:
    // GPUI renders the typed none line, never fabricated registers.
    assert_eq!(
        row_value(&detail.stats, "cpu.msr_readouts"),
        Some(t("cpu.msr_readouts_none")),
        "accepted-but-empty MSR payload renders the none line"
    );
    // Seeded thermal-status readouts surface as spec segment rows.
    assert!(
        detail
            .stats
            .iter()
            .any(|row| row.label() == t("cpu.thermal_status")),
        "thermal status segments project into the spec rows"
    );
    // No RAPL session was begun in demo: the package-power section is
    // absent entirely (GPUI Hidden), not a zero-watt row.
    assert!(
        detail
            .stats
            .iter()
            .all(|row| row.label() != t("cpu.package_power")),
        "package-power section stays absent without an accepted payload"
    );
}

#[test]
fn battery_time_rows_follow_typed_observations() {
    use crate::bridge::perf::dynamic::battery_detail;
    use taskforest_core::core::power::BatteryScalarObservations;
    use taskforest_core::core::{BatteryInfo, ScalarObservation};
    use taskmanager_shell::presentation::duration;
    let mut battery = BatteryInfo::default();
    let absent = battery_detail(&battery, 0);
    assert!(
        absent
            .stats
            .iter()
            .all(|row| row.label() != t("battery.time_to_full")),
        "unobserved time-to-full renders no fabricated row"
    );
    battery.apply_scalar_observations(BatteryScalarObservations {
        time_to_full_secs: ScalarObservation::available(5400.0, 1_000),
        time_to_empty_secs: ScalarObservation::available(1800.0, 1_000),
        ..BatteryScalarObservations::default()
    });
    let detail = battery_detail(&battery, 0);
    assert_eq!(
        row_value(&detail.stats, "battery.time_to_full"),
        Some(duration(5400).as_str()),
        "time-to-full row follows the typed observation"
    );
    assert_eq!(
        row_value(&detail.stats, "battery.time_to_empty"),
        Some(duration(1800).as_str()),
        "time-to-empty row follows the typed observation"
    );
}

#[test]
fn memory_compression_rows_follow_typed_observations() {
    use crate::bridge::perf::memory::memory_detail;
    use taskforest_core::core::metrics::{
        MemoryCompressionObservations, MemoryMetrics, MemoryOptionalObservations,
        MemoryScalarObservations, OptionalObservation,
    };
    use taskforest_core::core::units::UnitPreferences;
    let empty = memory_detail(
        &MemoryMetrics::default(),
        UnitPreferences::default(),
        &[],
        None,
        &taskforest_core::core::metrics::MessageQueueInventory::default(),
        &taskforest_core::core::metrics::SemaphoreInventory::default(),
        &[],
    );
    assert!(
        empty
            .stats
            .iter()
            .all(|row| row.label() != t("mem.compression_ratio") && row.label() != t("mem.zswap")),
        "unobserved compression renders no fabricated rows"
    );
    let memory = MemoryMetrics::from_observations(
        MemoryScalarObservations::default(),
        MemoryOptionalObservations {
            compression: MemoryCompressionObservations {
                compressed_swap_original_bytes: OptionalObservation::present(3_000_000, 10),
                compressed_swap_compressed_bytes: OptionalObservation::present(1_000_000, 10),
                compressed_swap_cache_enabled: OptionalObservation::present(true, 10),
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let detail = memory_detail(
        &memory,
        UnitPreferences::default(),
        &[],
        None,
        &taskforest_core::core::metrics::MessageQueueInventory::default(),
        &taskforest_core::core::metrics::SemaphoreInventory::default(),
        &[],
    );
    assert_eq!(
        row_value(&detail.stats, "mem.compression_ratio"),
        Some("3.0:1"),
        "ratio row folds original/compressed through the owner rule"
    );
    assert_eq!(
        row_value(&detail.stats, "mem.zswap"),
        Some(t("common.enabled")),
        "zswap cache-enabled row follows the typed observation"
    );
}

#[test]
fn thermal_throttle_row_follows_package_counters() {
    use taskmanager_shell::fixture::edit_snapshot;
    use taskmanager_shell::presentation::cpu_thermal_throttle_summary;
    let mut session = Session::demo();
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        if let Some(package) = snapshot.cpu.packages.first_mut() {
            package.package_throttle_count = Some(7);
            package.core_throttle_count = Some(3);
        }
    });
    let expected = session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .and_then(|snapshot| cpu_thermal_throttle_summary(&snapshot.cpu))
        .expect("owner throttle summary");
    let detail = session.view_model().perf_detail.expect("cpu detail");
    assert_eq!(
        row_value(&detail.stats, "cpu.thermal_throttle"),
        Some(expected.as_str()),
        "throttle row renders the owner package/core summary"
    );
}

#[test]
fn gpu_throttle_reason_row_follows_typed_reasons() {
    use taskforest_core::core::ScalarObservation;
    use taskforest_core::core::metrics::GpuThrottleReason;
    use taskmanager_shell::fixture::edit_snapshot;
    let mut session = Session::demo();
    let gpu_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .map(|device| device.key.clone())
        .find(|key| key.starts_with("gpu:"))
        .expect("demo gpu device");
    session.select_device(&gpu_key);
    let before = session.view_model().perf_detail.expect("gpu detail");
    assert!(
        row_value(&before.stats, "gpu.throttling").is_none(),
        "no throttle reasons, no fabricated row"
    );
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        if let Some(gpu) = snapshot.gpu.first_mut() {
            gpu.apply_throttle_observation(ScalarObservation::available(
                vec![GpuThrottleReason::SoftwarePowerLimit],
                1_000,
            ));
        }
    });
    let expected = session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.gpu.first())
        .and_then(|gpu| gpu.current_throttle_reason_text())
        .expect("owner throttle text");
    let detail = session.view_model().perf_detail.expect("gpu detail");
    assert_eq!(
        row_value(&detail.stats, "gpu.throttling"),
        Some(expected.as_str()),
        "throttle row renders the owner reason text"
    );
}

#[test]
fn cpu_idle_states_row_follows_typed_residency() {
    use taskforest_core::core::metrics::CpuIdleState;
    use taskmanager_shell::fixture::edit_snapshot;
    use taskmanager_shell::presentation::cpu_idle_state_summary;
    let mut session = Session::demo();
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        snapshot.cpu.idle_states = vec![
            CpuIdleState {
                name: "C1".to_owned(),
                residency_us: Some(1_200_000),
                usage_count: Some(900),
                ..CpuIdleState::default()
            },
            CpuIdleState {
                name: "C6".to_owned(),
                residency_us: Some(48_000_000),
                usage_count: Some(120),
                ..CpuIdleState::default()
            },
        ];
    });
    let expected = session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .and_then(|snapshot| cpu_idle_state_summary(&snapshot.cpu))
        .expect("owner idle summary");
    let detail = session.view_model().perf_detail.expect("cpu detail");
    assert_eq!(
        row_value(&detail.stats, "cpu.idle_states"),
        Some(expected.as_str()),
        "idle-states row renders the owner residency summary"
    );
}

#[test]
fn cpu_detail_renders_psi_load_and_interrupt_summaries() {
    use taskforest_core::core::ScalarObservation;
    use taskforest_core::core::metrics::{
        CpuInterruptSnapshot, PressureWindow, ResourcePressure, SystemLoadAverage,
        SystemPressureSnapshot,
    };
    use taskmanager_shell::fixture::edit_snapshot;
    use taskmanager_shell::presentation::{
        cpu_interrupt_summary, load_average_values_compact_summary,
        pressure_window_values_compact_summary,
    };
    let load = SystemLoadAverage::from_raw(8.0, 6.0, 4.0, 4).expect("load normalizes");
    let some_window = PressureWindow::new(1.0, 2.0, 3.0, 4_000);
    let full_window = PressureWindow::new(0.5, 1.5, 2.5, 3_000);
    let mut session = Session::demo();
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        snapshot.cpu.interrupts = Some(CpuInterruptSnapshot {
            total: None,
            per_logical_cpu: vec![100, 900, 200],
        });
        snapshot.pressure = Some(SystemPressureSnapshot {
            cpu: ScalarObservation::available(
                ResourcePressure::new(some_window, full_window),
                1_000,
            ),
            ..SystemPressureSnapshot::default()
        });
        snapshot.load_average = Some(load);
    });
    let snapshot = session
        .shell
        .projection()
        .snapshot
        .clone()
        .expect("demo snapshot");
    let detail = session.view_model().perf_detail.expect("cpu detail");
    assert_eq!(
        row_value(&detail.stats, "perf.stall"),
        Some(
            format!(
                "some {}",
                pressure_window_values_compact_summary(&some_window)
            )
            .as_str()
        ),
        "multi-window PSI some row renders the owner compact summary"
    );
    assert_eq!(
        row_value(&detail.stats, "perf.stall_full"),
        Some(pressure_window_values_compact_summary(&full_window).as_str()),
        "multi-window PSI full row renders the owner compact summary"
    );
    assert_eq!(
        row_value(&detail.stats, "system.load_normalized"),
        Some(load_average_values_compact_summary(&load).as_str()),
        "normalized load row renders the owner summary"
    );
    assert_eq!(
        row_value(&detail.stats, "cpu.interrupts"),
        cpu_interrupt_summary(&snapshot.cpu).as_deref(),
        "interrupt balance row renders the owner summary"
    );
}
