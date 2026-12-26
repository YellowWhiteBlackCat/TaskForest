//! Disk detail-page tests split from the shared detail test file by the
//! line guard.

use super::Session;

#[test]
fn disk_detail_renders_trim_discard_capability() {
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    let disk_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .expect("demo disk")
        .key
        .clone();
    session.select_device(&disk_key);
    let detail = session.view_model().perf_detail.expect("disk detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("disk.discard")).as_deref(),
        Some(t("disk.discard_supported")),
        "NVMe discard capability renders as supported"
    );
    assert!(
        row(t("disk.discard_granularity")).is_some_and(|value| value.contains("512")),
        "discard granularity renders beside the verdict: {:?}",
        row(t("disk.discard_granularity"))
    );
}

#[test]
fn disk_detail_renders_storage_io_stall_diagnosis() {
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    let disk_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .expect("demo disk")
        .key
        .clone();
    session.select_device(&disk_key);
    let detail = session.view_model().perf_detail.expect("disk detail");
    let row = |label: &str| {
        detail
            .stats
            .iter()
            .find(|row| row.label() == label)
            .and_then(|row| row.value().map(ToOwned::to_owned))
    };
    assert_eq!(
        row(t("disk.stall_queue_backlog")).as_deref(),
        Some("nvme0n1 3.25"),
        "queue backlog crossing threshold names the disk and observed depth"
    );
    assert_eq!(
        row(t("disk.stall_response_latency")).as_deref(),
        Some("nvme0n1 240.0 ms"),
        "response latency crossing threshold names the disk and observed ms"
    );
    assert_eq!(
        row(t("disk.metadata_lock_wait")),
        Some(format!("{:.1} ms", 240.0_f32 - 1.8_f32)),
        "derived metadata lock wait uses observed response minus service time"
    );
    assert_eq!(
        row(t("disk.inode_lock_wait")),
        Some(format!("{:.1} ms", 3.25_f32 * 1.8_f32)),
        "derived inode lock wait uses observed queue depth times service time"
    );
    let position = |label: &str| {
        detail
            .stats
            .iter()
            .position(|row| row.label() == label)
            .unwrap_or_else(|| panic!("missing detail row for {label}"))
    };
    assert!(
        position(t("disk.stall_queue_backlog")) < position(t("disk.capacity"))
            && position(t("disk.stall_response_latency")) < position(t("disk.capacity"))
            && position(t("disk.metadata_lock_wait")) < position(t("disk.capacity"))
            && position(t("disk.inode_lock_wait")) < position(t("disk.capacity")),
        "diagnosed and derived lock rows stay on the visible first screen above capacity"
    );
}
