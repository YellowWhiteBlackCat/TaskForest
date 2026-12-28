//! Pure behavior for full-system snapshot differentials.

use crate::core::DiagnosticSourceIdentity;
use crate::core::ScalarObservation;
use crate::core::metrics::{
    DiskMetrics, DiskScalarObservations, GpuMetrics, GpuScalarObservations, NetworkAdapterType,
    NetworkMetrics, NetworkScalarObservations, NetworkWirelessObservations, PressureWindow,
    ResourcePressure, SystemPressureSnapshot, SystemSnapshot,
};
use crate::core::process::{ProcessItem, ProcessScalarObservations};
use crate::core::services::{ServiceItem, ServiceStatus};
use crate::core::snapshot_diff::{
    MAX_SNAPSHOT_DIFF_PROCESS_ROWS, SNAPSHOT_DIFF_SCHEMA_ID, SNAPSHOT_DIFF_SCHEMA_VERSION,
    SnapshotDiffDocument, SnapshotEndpoint, SnapshotGroupDelta, SnapshotMetricGroup,
    SnapshotObservationState, SnapshotProcessDeltaKind, SnapshotResourceMetric,
    SnapshotServiceDeltaKind, SystemSnapshotDiff, diff_system_snapshots,
};
use serde_json::Value;

fn source(host: &str) -> DiagnosticSourceIdentity {
    DiagnosticSourceIdentity::new(host, "taskforest-test")
}

fn process(pid: u32, token: u64, name: &str, cpu: f32, memory: u64) -> ProcessItem {
    let mut item = ProcessItem::new(pid, name);
    item.apply_scalar_observations(ProcessScalarObservations {
        start_token: ScalarObservation::available(token, 1),
        cpu_percentage: ScalarObservation::available(cpu, 1),
        memory_bytes: ScalarObservation::available(memory, 1),
        ..ProcessScalarObservations::default()
    });
    item
}

fn pid_only_process(pid: u32, name: &str, cpu: f32, memory: u64) -> ProcessItem {
    let mut item = ProcessItem::new(pid, name);
    item.apply_scalar_observations(ProcessScalarObservations {
        cpu_percentage: ScalarObservation::available(cpu, 1),
        memory_bytes: ScalarObservation::available(memory, 1),
        ..ProcessScalarObservations::default()
    });
    item
}

fn snapshot(
    timestamp_ms: u64,
    cpu: Option<f32>,
    memory: Option<u64>,
    processes: usize,
) -> SystemSnapshot {
    let mut snapshot = SystemSnapshot {
        timestamp_ms,
        processes,
        threads: Some(processes * 2),
        ..SystemSnapshot::default()
    };
    if let Some(cpu) = cpu {
        snapshot.cpu.set_global_usage(cpu, 1);
    }
    if let Some(memory) = memory {
        snapshot.memory.set_used_and_total(memory, 16_000, 1);
    }
    snapshot
}

fn rich_snapshot(timestamp_ms: u64, scale: f32) -> SystemSnapshot {
    let mut snapshot = snapshot(
        timestamp_ms,
        Some(10.0 * scale),
        Some((1_000.0 * scale) as u64),
        2,
    );
    let mut disk = DiskMetrics::new("nvme0n1");
    disk.device_id = "disk-nvme0".to_owned();
    disk.apply_scalar_observations(DiskScalarObservations {
        read_bytes_per_sec: ScalarObservation::available((100.0 * scale) as u64, 1),
        write_bytes_per_sec: ScalarObservation::available((50.0 * scale) as u64, 1),
        active_time_pct: ScalarObservation::available(5.0 * scale, 1),
        ..DiskScalarObservations::default()
    });
    snapshot.disks.push(disk);
    let mut network = NetworkMetrics::new("eth0");
    network.device_id = "net-eth0".into();
    network.apply_observations(
        NetworkAdapterType::Ethernet,
        NetworkScalarObservations {
            rx_bytes_per_sec: ScalarObservation::available((10.0 * scale) as u64, 1),
            tx_bytes_per_sec: ScalarObservation::available((20.0 * scale) as u64, 1),
            utilization_pct: ScalarObservation::available(2.0 * scale, 1),
            ..NetworkScalarObservations::default()
        },
        NetworkWirelessObservations::default(),
    );
    snapshot.networks.push(network);
    let mut gpu = GpuMetrics::new("gpu0", "brand");
    gpu.apply_scalar_observations(GpuScalarObservations {
        utilization_pct: ScalarObservation::available(30.0 * scale, 1),
        memory_used_bytes: ScalarObservation::available((200.0 * scale) as u64, 1),
        temperature_c: ScalarObservation::available(40.0 * scale, 1),
        ..GpuScalarObservations::default()
    });
    snapshot.gpu.push(gpu);
    snapshot
}

fn service(id: &str, name: &str, status: ServiceStatus, active_state: &str) -> ServiceItem {
    ServiceItem::from_inventory(
        id,
        name,
        status,
        "description",
        "loaded",
        active_state,
        "running",
    )
}

fn resource<'a>(
    diff: &'a SystemSnapshotDiff,
    metric: SnapshotResourceMetric,
    subject: Option<&str>,
) -> &'a crate::core::snapshot_diff::SnapshotResourceDelta {
    diff.resources
        .iter()
        .find(|row| row.metric == metric && row.subject.as_deref() == subject)
        .unwrap_or_else(|| panic!("resource row {metric:?} {subject:?}"))
}

fn group(diff: &SystemSnapshotDiff, group: SnapshotMetricGroup) -> &SnapshotGroupDelta {
    diff.groups
        .iter()
        .find(|row| row.group == group)
        .expect("group row")
}

#[test]
fn same_host_two_timestamps_cover_every_group_and_keep_missing_deltas_honest() {
    let base_source = source("host-a");
    let target_source = source("host-a");
    let base = rich_snapshot(1_000, 1.0);
    let target = rich_snapshot(2_000, 2.0);
    let base_processes = [
        process(10, 100, "kept", 5.0, 100),
        process(20, 200, "grows", 10.0, 200),
        process(30, 300, "exits", 1.0, 50),
    ];
    let target_processes = [
        process(10, 100, "kept", 5.0, 100),
        process(20, 200, "grows", 15.0, 250),
        process(40, 400, "arrives", 7.0, 70),
    ];
    let base_services = [
        service("svc-a", "nginx", ServiceStatus::Active, "active"),
        service("svc-b", "cron", ServiceStatus::Active, "active"),
        service("svc-c", "old", ServiceStatus::Inactive, "inactive"),
    ];
    let target_services = [
        service("svc-a", "nginx", ServiceStatus::Failed, "failed"),
        service("svc-b", "cron", ServiceStatus::Active, "active"),
        service("svc-d", "new", ServiceStatus::Active, "active"),
    ];
    let base_endpoint =
        SnapshotEndpoint::new(&base_source, &base, &base_processes, Some(&base_services));
    let target_endpoint = SnapshotEndpoint::new(
        &target_source,
        &target,
        &target_processes,
        Some(&target_services),
    );
    let diff = diff_system_snapshots(&base_endpoint, &target_endpoint);

    assert_eq!(diff.base_timestamp_ms, 1_000);
    assert_eq!(diff.target_timestamp_ms, 2_000);
    assert!(!diff.cross_host);
    assert_eq!(diff.added_processes, 1);
    assert_eq!(diff.removed_processes, 1);
    assert_eq!(diff.changed_processes, 1);
    assert_eq!(diff.identity_changed_processes, 0);
    assert_eq!(diff.process_rows.len(), 3);
    let changed = diff
        .process_rows
        .iter()
        .find(|row| row.kind == SnapshotProcessDeltaKind::Changed)
        .expect("changed process");
    assert_eq!((changed.pid, changed.name.as_str()), (20, "grows"));
    assert_eq!(changed.host, "host-a");
    assert_eq!(changed.previous_name, None);
    assert_eq!(changed.base_cpu_pct, Some(10.0));
    assert_eq!(changed.target_cpu_pct, Some(15.0));

    let cpu = resource(&diff, SnapshotResourceMetric::CpuUsagePct, None);
    assert_eq!(
        (cpu.group, cpu.base, cpu.target, cpu.delta),
        (SnapshotMetricGroup::Cpu, Some(10.0), Some(20.0), Some(10.0))
    );
    let disk_read = resource(
        &diff,
        SnapshotResourceMetric::DiskReadBytesPerSec,
        Some("nvme0n1"),
    );
    assert_eq!(
        (
            disk_read.group,
            disk_read.base,
            disk_read.target,
            disk_read.delta
        ),
        (
            SnapshotMetricGroup::Disk,
            Some(100.0),
            Some(200.0),
            Some(100.0)
        )
    );
    let net_rx = resource(
        &diff,
        SnapshotResourceMetric::NetworkRxBytesPerSec,
        Some("eth0"),
    );
    assert_eq!(
        (net_rx.base, net_rx.target, net_rx.delta),
        (Some(10.0), Some(20.0), Some(10.0))
    );
    let gpu_util = resource(
        &diff,
        SnapshotResourceMetric::GpuUtilizationPct,
        Some("brand"),
    );
    assert_eq!(
        (gpu_util.base, gpu_util.target, gpu_util.delta),
        (Some(30.0), Some(60.0), Some(30.0))
    );

    assert_eq!(diff.added_services, 1);
    assert_eq!(diff.removed_services, 1);
    assert_eq!(diff.changed_services, 1);
    assert_eq!(diff.service_rows.len(), 3);
    assert!(diff.service_rows.iter().any(|row| {
        row.kind == SnapshotServiceDeltaKind::Changed
            && row.name == "nginx"
            && row.base_status.as_deref() == Some("Active")
            && row.target_status.as_deref() == Some("Failed")
    }));
    for metric_group in [
        SnapshotMetricGroup::Cpu,
        SnapshotMetricGroup::Disk,
        SnapshotMetricGroup::Network,
        SnapshotMetricGroup::Gpu,
        SnapshotMetricGroup::Process,
        SnapshotMetricGroup::Service,
    ] {
        let summary = group(&diff, metric_group);
        assert_eq!(summary.base_state, SnapshotObservationState::Observed);
        assert_eq!(summary.target_state, SnapshotObservationState::Observed);
    }
    let memory = group(&diff, SnapshotMetricGroup::Memory);
    assert_eq!(memory.base_state, SnapshotObservationState::Partial);
    assert_eq!(memory.target_state, SnapshotObservationState::Partial);
    assert_eq!(
        group(&diff, SnapshotMetricGroup::Health).base_state,
        SnapshotObservationState::Missing
    );
}

#[test]
fn two_hosts_at_the_same_time_keep_host_attribution_and_never_match_process_identity() {
    let base_source = source("host-a");
    let target_source = source("host-b");
    let base = rich_snapshot(5_000, 1.0);
    let target = rich_snapshot(5_000, 2.0);
    let base_processes = [process(42, 100, "worker-a", 1.0, 10)];
    let target_processes = [process(42, 200, "worker-b", 2.0, 20)];
    let base_services = [service("svc-a", "nginx", ServiceStatus::Active, "active")];
    let target_services = [service("svc-b", "sshd", ServiceStatus::Active, "active")];
    let base_endpoint =
        SnapshotEndpoint::new(&base_source, &base, &base_processes, Some(&base_services));
    let target_endpoint = SnapshotEndpoint::new(
        &target_source,
        &target,
        &target_processes,
        Some(&target_services),
    );
    let diff = diff_system_snapshots(&base_endpoint, &target_endpoint);

    assert!(diff.cross_host);
    assert_eq!(diff.base_source.host, "host-a");
    assert_eq!(diff.target_source.host, "host-b");
    assert_eq!(diff.added_processes, 1);
    assert_eq!(diff.removed_processes, 1);
    assert_eq!(diff.changed_processes, 0);
    assert_eq!(diff.identity_changed_processes, 0);
    assert!(diff.process_rows.iter().any(|row| {
        row.kind == SnapshotProcessDeltaKind::Removed
            && row.host == "host-a"
            && row.name == "worker-a"
    }));
    assert!(diff.process_rows.iter().any(|row| {
        row.kind == SnapshotProcessDeltaKind::Added
            && row.host == "host-b"
            && row.name == "worker-b"
    }));
    assert_eq!(diff.added_services, 1);
    assert_eq!(diff.removed_services, 1);
    assert_eq!(diff.changed_services, 0);
    assert_eq!(
        resource(&diff, SnapshotResourceMetric::CpuUsagePct, None).delta,
        Some(10.0)
    );
    let summary = crate::core::snapshot_diff::snapshot_diff_summary_text(&diff);
    assert!(summary.contains("host-a@5000ms -> host-b@5000ms (cross-host)"));
}

#[test]
fn missing_observations_stay_none_and_mark_groups_missing_or_partial() {
    let base_source = source("host-a");
    let target_source = source("host-a");
    let empty_base = SystemSnapshot {
        timestamp_ms: 1_000,
        ..SystemSnapshot::default()
    };
    let empty_target = SystemSnapshot {
        timestamp_ms: 2_000,
        ..SystemSnapshot::default()
    };
    let base_endpoint = SnapshotEndpoint::new(&base_source, &empty_base, &[], None);
    let target_endpoint = SnapshotEndpoint::new(&target_source, &empty_target, &[], None);
    let unavailable = diff_system_snapshots(&base_endpoint, &target_endpoint);
    for metric in [
        SnapshotResourceMetric::CpuUsagePct,
        SnapshotResourceMetric::MemoryUsedBytes,
        SnapshotResourceMetric::SwapUsedBytes,
        SnapshotResourceMetric::ThreadCount,
        SnapshotResourceMetric::HealthScore,
    ] {
        let row = resource(&unavailable, metric, None);
        assert_eq!(row.base, None, "{metric:?}");
        assert_eq!(row.target, None, "{metric:?}");
        assert_eq!(row.delta, None, "{metric:?}");
    }
    for metric_group in [
        SnapshotMetricGroup::Cpu,
        SnapshotMetricGroup::Memory,
        SnapshotMetricGroup::Disk,
        SnapshotMetricGroup::Network,
        SnapshotMetricGroup::Gpu,
        SnapshotMetricGroup::Service,
        SnapshotMetricGroup::Health,
    ] {
        let summary = group(&unavailable, metric_group);
        assert_eq!(summary.base_state, SnapshotObservationState::Missing);
        assert_eq!(summary.target_state, SnapshotObservationState::Missing);
    }

    let partial_target = rich_snapshot(2_000, 1.0);
    let partial_endpoint = SnapshotEndpoint::new(&target_source, &partial_target, &[], None);
    let partial = diff_system_snapshots(&base_endpoint, &partial_endpoint);
    let disk = group(&partial, SnapshotMetricGroup::Disk);
    assert_eq!(disk.base_state, SnapshotObservationState::Missing);
    assert_eq!(disk.target_state, SnapshotObservationState::Observed);
    let disk_read = resource(
        &partial,
        SnapshotResourceMetric::DiskReadBytesPerSec,
        Some("nvme0n1"),
    );
    assert_eq!(disk_read.base, None);
    assert_eq!(disk_read.target, Some(100.0));
    assert_eq!(disk_read.delta, None);
    let cpu = resource(&partial, SnapshotResourceMetric::CpuUsagePct, None);
    assert_eq!((cpu.base, cpu.target, cpu.delta), (None, Some(10.0), None));
}

#[test]
fn recycled_live_pid_is_marked_as_an_identity_change_not_remove_plus_add() {
    let base_source = source("host-a");
    let target_source = source("host-a");
    let base = snapshot(1_000, None, None, 1);
    let target = snapshot(2_000, None, None, 1);
    let base_processes = [process(42, 100, "old", 1.0, 10)];
    let target_processes = [process(42, 101, "new", 2.0, 20)];
    let base_endpoint = SnapshotEndpoint::new(&base_source, &base, &base_processes, None);
    let target_endpoint = SnapshotEndpoint::new(&target_source, &target, &target_processes, None);
    let diff = diff_system_snapshots(&base_endpoint, &target_endpoint);
    assert_eq!(diff.added_processes, 0);
    assert_eq!(diff.removed_processes, 0);
    assert_eq!(diff.changed_processes, 0);
    assert_eq!(diff.identity_changed_processes, 1);
    assert_eq!(diff.process_rows.len(), 1);
    let row = &diff.process_rows[0];
    assert_eq!(row.kind, SnapshotProcessDeltaKind::IdentityChanged);
    assert_eq!(row.name, "new");
    assert_eq!(row.previous_name.as_deref(), Some("old"));
    assert_eq!(
        (row.base_cpu_pct, row.target_cpu_pct),
        (Some(1.0), Some(2.0))
    );

    // Missing start tokens cannot prove a recycled identity; the honest
    // result stays remove + add instead of claiming an identity change.
    let unproven_base_processes = [pid_only_process(42, "old", 1.0, 10)];
    let unproven_target_processes = [process(42, 101, "new", 2.0, 20)];
    let base_endpoint = SnapshotEndpoint::new(&base_source, &base, &unproven_base_processes, None);
    let target_endpoint =
        SnapshotEndpoint::new(&target_source, &target, &unproven_target_processes, None);
    let unproven = diff_system_snapshots(&base_endpoint, &target_endpoint);
    assert_eq!(unproven.identity_changed_processes, 0);
    assert_eq!(unproven.added_processes, 1);
    assert_eq!(unproven.removed_processes, 1);
}

#[test]
fn health_score_diff_uses_the_shared_score_authority() {
    let base_source = source("host-a");
    let target_source = source("host-a");
    let mut base = snapshot(1_000, Some(10.0), Some(1_000), 4);
    let mut target = snapshot(2_000, Some(80.0), Some(1_500), 4);
    base.pressure = Some(SystemPressureSnapshot {
        cpu: ScalarObservation::available(
            ResourcePressure::some_only(PressureWindow::new(10.0, 0.0, 0.0, 0)),
            1,
        ),
        ..SystemPressureSnapshot::default()
    });
    target.pressure = Some(SystemPressureSnapshot {
        cpu: ScalarObservation::available(
            ResourcePressure::some_only(PressureWindow::new(70.0, 0.0, 0.0, 0)),
            1,
        ),
        ..SystemPressureSnapshot::default()
    });
    let base_score = base.health_score().expect("base score");
    let target_score = target.health_score().expect("target score");
    assert!(target_score.score < base_score.score);
    let base_endpoint = SnapshotEndpoint::new(&base_source, &base, &[], None);
    let target_endpoint = SnapshotEndpoint::new(&target_source, &target, &[], None);
    let diff = diff_system_snapshots(&base_endpoint, &target_endpoint);
    let health = resource(&diff, SnapshotResourceMetric::HealthScore, None);
    assert_eq!(health.base, Some(f64::from(base_score.score)));
    assert_eq!(health.target, Some(f64::from(target_score.score)));
    assert_eq!(
        health.delta,
        Some(f64::from(target_score.score) - f64::from(base_score.score))
    );
}

#[test]
fn exported_document_carries_schema_summary_and_parseable_diff() {
    let base_source = source("host-a");
    let target_source = source("host-a");
    let base = rich_snapshot(1_000, 1.0);
    let target = rich_snapshot(2_000, 2.0);
    let base_endpoint = SnapshotEndpoint::new(&base_source, &base, &[], None);
    let target_endpoint = SnapshotEndpoint::new(&target_source, &target, &[], None);
    let diff = diff_system_snapshots(&base_endpoint, &target_endpoint);
    let summary_text = crate::core::snapshot_diff::snapshot_diff_summary_text(&diff);
    assert!(summary_text.contains("same-host"));
    assert!(summary_text.contains("unobserved"));
    let document = SnapshotDiffDocument::from_diff(diff);
    let encoded = document.encode_json().expect("encode snapshot diff");
    let json: Value = serde_json::from_str(&encoded).expect("external JSON parse");
    assert_eq!(json["schema"], SNAPSHOT_DIFF_SCHEMA_ID);
    assert_eq!(json["schema_version"], SNAPSHOT_DIFF_SCHEMA_VERSION);
    assert!(
        json["summary"]
            .as_str()
            .is_some_and(|text| text.contains("same-host"))
    );
    assert_eq!(json["diff"]["base_source"]["host"], "host-a");
    assert_eq!(json["diff"]["cross_host"], false);
    assert_eq!(json["diff"]["groups"].as_array().map(Vec::len), Some(8));
    assert!(json["diff"]["resources"].as_array().is_some_and(|rows| {
        rows.iter()
            .any(|row| row["metric"] == "disk_read_bytes_per_sec" && row["subject"] == "nvme0n1")
    }));
}

#[test]
fn process_and_service_rows_are_bounded_while_totals_remain_complete() {
    let base_source = source("host-a");
    let target_source = source("host-a");
    let base = snapshot(1_000, None, None, 0);
    let target = snapshot(2_000, None, None, 0);
    let processes: Vec<_> = (0..(MAX_SNAPSHOT_DIFF_PROCESS_ROWS + 10))
        .map(|index| process(index as u32 + 1, index as u64 + 1, "worker", 1.0, 10))
        .collect();
    let services: Vec<_> = (0..64)
        .map(|index| {
            service(
                &format!("svc-{index}"),
                "worker",
                ServiceStatus::Active,
                "active",
            )
        })
        .collect();
    let base_endpoint = SnapshotEndpoint::new(&base_source, &base, &[], Some(&[]));
    let target_endpoint =
        SnapshotEndpoint::new(&target_source, &target, &processes, Some(&services));
    let diff = diff_system_snapshots(&base_endpoint, &target_endpoint);
    assert_eq!(diff.added_processes, processes.len());
    assert_eq!(diff.process_rows.len(), MAX_SNAPSHOT_DIFF_PROCESS_ROWS);
    assert_eq!(diff.added_services, services.len());
    assert_eq!(
        diff.service_rows.len(),
        crate::core::snapshot_diff::MAX_SNAPSHOT_DIFF_SERVICE_ROWS
    );
    assert!(diff.truncated);
}
