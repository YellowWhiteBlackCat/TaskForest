use super::Session;
use crate::bridge::SidebarReadingLine;
use taskmanager_application::i18n::t;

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

/// The demo topology is a long-tail device list: the five aggregate/primary
/// devices plus a second disk, a wired adapter, a battery and a fan channel.
/// Every key is the owner's `family:` prefix plus the device's own identity,
/// and a demo device identity already carries its family prefix, so the
/// single `DeviceFamily` icon mapping covers all nine rows.
#[test]
fn sidebar_devices_cover_the_long_tail_demo_topology() {
    let session = Session::demo();
    let rows = &session.view_model().sidebar_devices;
    let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "cpu",
            "memory",
            "disk:disk:demo:nvme0",
            "disk:disk:demo:sata",
            "network:network:demo:wlan0",
            "network:network:demo:eth0",
            "gpu:gpu:demo:xe",
            "battery:BAT0",
            "fan:cpu_fan",
        ],
        "the long-tail demo device list follows the owner's canonical order"
    );
    assert_eq!(rows.len(), 9, "nine devices fit the rail's 9-row budget");
    for row in rows {
        assert!(
            row.key.starts_with("cpu")
                || row.key.starts_with("memory")
                || row.key.starts_with("disk:")
                || row.key.starts_with("network:")
                || row.key.starts_with("gpu:")
                || row.key.starts_with("battery:")
                || row.key.starts_with("fan:"),
            "{} does not carry a known family prefix",
            row.key
        );
        assert!(
            !row.spark.is_empty(),
            "{} carries a deterministic history sparkline",
            row.key
        );
    }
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

/// Every device row names its PRIMARY READING on the line the owner marked,
/// and the reading carries the number a reader scans for.
///
/// The aggregate channels read on their second caption, the concrete
/// devices on their first: a renderer that guessed would truncate the
/// measurement itself.
#[test]
fn every_device_row_names_its_primary_reading() {
    let session = Session::demo();
    let model = session.view_model();
    let row = |prefix: &str| {
        model
            .sidebar_devices
            .iter()
            .find(|row| row.key.starts_with(prefix))
            .unwrap_or_else(|| panic!("{prefix} row"))
            .clone()
    };
    let cpu = row("cpu");
    assert!(
        cpu.reading.contains('%'),
        "the CPU reads on its percentage: {}",
        cpu.reading
    );
    assert_eq!(
        cpu.reading_line,
        SidebarReadingLine::Second,
        "the CPU reads on its second caption"
    );
    assert!(
        cpu.cap1.contains("Core(TM)"),
        "the CPU names itself on the brand line: {}",
        cpu.cap1
    );

    let memory = row("memory");
    assert!(
        memory.reading.contains('%'),
        "the memory reads on its percentage: {}",
        memory.reading
    );
    assert_eq!(memory.reading_line, SidebarReadingLine::Second);

    let disk = row("disk:");
    assert!(
        disk.reading.contains('%'),
        "the disk reads on its activity: {}",
        disk.reading
    );
    assert_eq!(disk.reading_line, SidebarReadingLine::First);
    assert!(
        disk.cap2.starts_with("nvme0n1"),
        "the disk names itself on its bus: {}",
        disk.cap2
    );

    let net = row("network:");
    assert!(
        net.reading.contains(t("sidebar.send_label")),
        "the link reads on its rates: {}",
        net.reading
    );
    assert_eq!(net.reading_line, SidebarReadingLine::First);

    let gpu = row("gpu:");
    assert!(
        gpu.reading.contains('%'),
        "the GPU reads on its utilization: {}",
        gpu.reading
    );
    assert_eq!(gpu.reading_line, SidebarReadingLine::Second);
}

/// The reading is the owner's own measurement, not a re-parse of a
/// formatted caption: it is exactly the caption it belongs to, minus the
/// trailing qualifier the owner appends after it.
#[test]
fn the_reading_is_the_marked_caption_without_its_qualifier() {
    let session = Session::demo();
    let model = session.view_model();
    for row in &model.sidebar_devices {
        let marked = match row.reading_line {
            SidebarReadingLine::First => &row.cap1,
            SidebarReadingLine::Second => &row.cap2,
        };
        assert!(
            marked.starts_with(&row.reading) || row.reading.starts_with(marked.as_str()),
            "the reading of {} is not its marked caption: {row:?}",
            row.key
        );
        assert!(
            row.reading.len() <= marked.len(),
            "the reading of {} grew past its caption: {row:?}",
            row.key
        );
    }
}

/// The reading never carries a trailing qualifier: the CPU's per-core
/// temperature spread is a SECOND measurement, and it must not push the
/// primary reading out of the row's line.
#[test]
fn the_reading_keeps_only_the_primary_measurement() {
    let session = Session::demo();
    let model = session.view_model();
    let cpu = model
        .sidebar_devices
        .iter()
        .find(|row| row.key == "cpu")
        .expect("cpu row");
    assert!(
        cpu.reading.contains('%') && cpu.reading.contains("GHz"),
        "the CPU keeps its usage and clock: {}",
        cpu.reading
    );
    assert!(
        !cpu.reading.contains("cores"),
        "the core spread is a qualifier, not the reading: {}",
        cpu.reading
    );
    assert!(
        cpu.cap2.contains("cores"),
        "the owner still projects the core spread on the caption: {}",
        cpu.cap2
    );
}
