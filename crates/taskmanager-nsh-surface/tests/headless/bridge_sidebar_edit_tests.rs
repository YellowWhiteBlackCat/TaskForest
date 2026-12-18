use super::Session;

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
    assert!(
        session
            .config_snapshot
            .sidebar_order
            .iter()
            .any(|key| key == "disk:offline-fixture")
    );
}
