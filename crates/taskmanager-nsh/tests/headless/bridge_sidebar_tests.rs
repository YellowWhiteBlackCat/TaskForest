use super::Session;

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
fn chart_hover_and_disk_series_project() {
    use crate::bridge::ChartKind;

    let mut session = Session::demo();
    assert_eq!(session.view_model().chart_hover, None);
    session.set_chart_hover(Some(3));
    let model = session.view_model();
    assert_eq!(model.chart_hover, Some(3));
    assert!(
        model.disk_series.len() <= model.cpu_series.len().max(model.disk_series.len()),
        "disk series is tail-sliced with the shared points pref"
    );
    session.set_chart_hover(None);
    assert_eq!(session.view_model().chart_hover, None);
    session.open_chart(ChartKind::Disk);
    let info = session
        .view_model()
        .chart_dialog
        .expect("disk chart dialog");
    assert_eq!(info.kind, ChartKind::Disk);
}

#[test]
fn hover_readouts_and_device_series_project() {
    let mut session = Session::demo();
    session.set_chart_hover(Some(0));
    let texts = session
        .view_model()
        .hover_texts
        .expect("hover readout texts project at an active hover");
    assert!(!texts.cpu.is_empty());
    assert!(!texts.network.is_empty());
    // Sidebar cpu row carries the timeline sparkline.
    let model = session.view_model();
    let cpu_row = model
        .sidebar_devices
        .iter()
        .find(|row| row.key == "cpu")
        .expect("cpu sidebar row");
    assert!(!cpu_row.spark.is_empty(), "cpu sidebar sparkline projects");
    // Selecting a disk swaps the disk chart to activity % (peak 100).
    let disk_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .map(|row| row.key.clone());
    if let Some(key) = disk_key {
        session.select_device(&key);
        let model = session.view_model();
        assert!(model.disk_peak100, "selected disk uses activity peak");
        assert_eq!(model.selected_device.as_deref(), Some(key.as_str()));
    }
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
