use crate::core::metrics::{
    DiskMetrics, DiskScalarObservations, FILESYSTEM_LOCK_WAIT_WARNING_MS,
    MAX_FILESYSTEM_LOCK_FINDINGS, ScalarObservation, diagnose_filesystem_lock_latency,
};

fn disk(
    name: &str,
    response_time_ms: Option<f32>,
    service_time_ms: Option<f32>,
    average_queue_depth: Option<f32>,
) -> DiskMetrics {
    let observation = |value: Option<f32>| match value {
        Some(value) => ScalarObservation::available(value, 1),
        None => ScalarObservation::default(),
    };
    let mut disk = DiskMetrics::new(name);
    disk.apply_scalar_observations(DiskScalarObservations {
        response_time_ms: observation(response_time_ms),
        service_time_ms: observation(service_time_ms),
        average_queue_depth: observation(average_queue_depth),
        ..DiskScalarObservations::default()
    });
    disk
}

#[test]
fn derives_metadata_and_inode_lock_waits_from_observed_counters() {
    let disks = vec![disk("nvme0n1", Some(240.0), Some(1.8), Some(3.25))];
    let findings = diagnose_filesystem_lock_latency(&disks);
    assert_eq!(findings.len(), 1);
    let finding = &findings[0];
    assert_eq!(finding.device, "nvme0n1");
    assert!(finding.is_contended());
    assert!((finding.metadata_lock_wait_ms.expect("metadata wait") - 238.2).abs() < 1e-3);
    assert!((finding.inode_lock_wait_ms.expect("inode wait") - 5.85).abs() < 1e-3);
}

#[test]
fn contention_requires_an_observed_wait_at_or_above_threshold() {
    let clean = vec![disk("sda", Some(6.0), Some(2.0), Some(1.0))];
    assert!(diagnose_filesystem_lock_latency(&clean).is_empty());

    let threshold = vec![disk(
        "sdb",
        Some(FILESYSTEM_LOCK_WAIT_WARNING_MS + 1.0),
        Some(1.0),
        None,
    )];
    let findings = diagnose_filesystem_lock_latency(&threshold);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].inode_lock_wait_ms, None);
    assert_eq!(
        findings[0].metadata_lock_wait_ms,
        Some(FILESYSTEM_LOCK_WAIT_WARNING_MS)
    );
}

#[test]
fn invalid_or_unobserved_counters_never_fabricate_a_wait() {
    let disks = vec![
        disk("sda", None, Some(2.0), Some(1.0)),
        disk("sdb", Some(f32::NAN), Some(2.0), Some(1.0)),
        disk("sdc", Some(5.0), Some(-1.0), Some(-3.0)),
        disk("sdd", Some(3.0), Some(5.0), Some(0.0)),
    ];
    assert!(diagnose_filesystem_lock_latency(&disks).is_empty());
}

#[test]
fn findings_are_bounded_in_provider_order() {
    let disks: Vec<DiskMetrics> = (0..(MAX_FILESYSTEM_LOCK_FINDINGS + 3))
        .map(|index| disk(&format!("disk{index}"), Some(50.0), Some(1.0), Some(2.0)))
        .collect();
    let findings = diagnose_filesystem_lock_latency(&disks);
    assert_eq!(findings.len(), MAX_FILESYSTEM_LOCK_FINDINGS);
    assert_eq!(findings[0].device, "disk0");
    assert_eq!(
        findings.last().expect("bounded finding").device,
        format!("disk{}", MAX_FILESYSTEM_LOCK_FINDINGS - 1)
    );
}
