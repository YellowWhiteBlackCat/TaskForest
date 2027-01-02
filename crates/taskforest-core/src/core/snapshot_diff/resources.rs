//! CPU, memory, disk, network, GPU, and health resource rows plus per-group
//! observation completeness for snapshot differentials.

use std::collections::{BTreeMap, BTreeSet};

use crate::core::metrics::{DiskMetrics, GpuMetrics, NetworkMetrics, SystemSnapshot};
use crate::core::services::ServiceItem;

use super::types::{
    MAX_SNAPSHOT_DIFF_DEVICE_ROWS, SnapshotEndpoint, SnapshotGroupDelta, SnapshotMetricGroup,
    SnapshotObservationState, SnapshotResourceDelta, SnapshotResourceMetric,
};

fn resource_delta(
    metric: SnapshotResourceMetric,
    subject: Option<String>,
    base: Option<f64>,
    target: Option<f64>,
) -> SnapshotResourceDelta {
    let delta = match (base, target) {
        (Some(base), Some(target)) if base.is_finite() && target.is_finite() => Some(target - base),
        _ => None,
    };
    SnapshotResourceDelta {
        group: metric.group(),
        metric,
        subject,
        base,
        target,
        delta,
    }
}

fn push_resource(
    resources: &mut Vec<SnapshotResourceDelta>,
    metric: SnapshotResourceMetric,
    subject: Option<String>,
    base: Option<f64>,
    target: Option<f64>,
) {
    resources.push(resource_delta(metric, subject, base, target));
}

pub(super) fn system_resource_rows(
    base: &SystemSnapshot,
    target: &SystemSnapshot,
    resources: &mut Vec<SnapshotResourceDelta>,
) {
    let base_health = base.health_score().map(|score| f64::from(score.score));
    let target_health = target.health_score().map(|score| f64::from(score.score));
    push_resource(
        resources,
        SnapshotResourceMetric::CpuUsagePct,
        None,
        base.cpu.current_global_usage_pct().map(f64::from),
        target.cpu.current_global_usage_pct().map(f64::from),
    );
    push_resource(
        resources,
        SnapshotResourceMetric::MemoryUsedBytes,
        None,
        base.memory.current_used_bytes().map(|bytes| bytes as f64),
        target.memory.current_used_bytes().map(|bytes| bytes as f64),
    );
    push_resource(
        resources,
        SnapshotResourceMetric::SwapUsedBytes,
        None,
        base.memory
            .current_swap_used_bytes()
            .map(|bytes| bytes as f64),
        target
            .memory
            .current_swap_used_bytes()
            .map(|bytes| bytes as f64),
    );
    push_resource(
        resources,
        SnapshotResourceMetric::ProcessCount,
        None,
        Some(base.processes as f64),
        Some(target.processes as f64),
    );
    push_resource(
        resources,
        SnapshotResourceMetric::ThreadCount,
        None,
        base.threads.map(|threads| threads as f64),
        target.threads.map(|threads| threads as f64),
    );
    push_resource(
        resources,
        SnapshotResourceMetric::HealthScore,
        None,
        base_health,
        target_health,
    );
}

fn disk_key(disk: &DiskMetrics) -> String {
    if disk.device_id.is_empty() {
        disk.name.clone()
    } else {
        disk.device_id.clone()
    }
}

fn disk_label(disk: &DiskMetrics) -> String {
    if disk.name.is_empty() {
        disk_key(disk)
    } else {
        disk.name.clone()
    }
}

fn disk_any_observed(disk: &DiskMetrics) -> bool {
    disk.current_read_bytes_per_sec().is_some()
        || disk.current_write_bytes_per_sec().is_some()
        || disk.current_active_time_pct().is_some()
}

fn network_key(network: &NetworkMetrics) -> String {
    if network.device_id.is_empty() {
        network.interface_name.to_string()
    } else {
        network.device_id.to_string()
    }
}

fn network_label(network: &NetworkMetrics) -> String {
    if network.interface_name.is_empty() {
        network_key(network)
    } else {
        network.interface_name.to_string()
    }
}

fn network_any_observed(network: &NetworkMetrics) -> bool {
    network.current_rx_bytes_per_sec().is_some()
        || network.current_tx_bytes_per_sec().is_some()
        || network.current_utilization_pct().is_some()
}

fn gpu_key(gpu: &GpuMetrics) -> String {
    if gpu.device_id.is_empty() {
        gpu.brand.clone()
    } else {
        gpu.device_id.clone()
    }
}

fn gpu_label(gpu: &GpuMetrics) -> String {
    if gpu.brand.is_empty() {
        gpu_key(gpu)
    } else {
        gpu.brand.clone()
    }
}

fn gpu_any_observed(gpu: &GpuMetrics) -> bool {
    gpu.current_utilization_pct().is_some()
        || gpu.current_memory_used_bytes().is_some()
        || gpu.current_temperature_c().is_some()
}

fn device_state(any_observed: bool, observed: usize, total: usize) -> SnapshotObservationState {
    if total == 0 || observed == 0 {
        SnapshotObservationState::Missing
    } else if any_observed && observed == total {
        SnapshotObservationState::Observed
    } else {
        SnapshotObservationState::Partial
    }
}

fn cpu_state(snapshot: &SystemSnapshot) -> SnapshotObservationState {
    if snapshot.cpu.current_global_usage_pct().is_some() {
        SnapshotObservationState::Observed
    } else {
        SnapshotObservationState::Missing
    }
}

fn memory_state(snapshot: &SystemSnapshot) -> SnapshotObservationState {
    let observed = usize::from(snapshot.memory.current_used_bytes().is_some())
        + usize::from(snapshot.memory.current_swap_used_bytes().is_some());
    match observed {
        2 => SnapshotObservationState::Observed,
        1 => SnapshotObservationState::Partial,
        _ => SnapshotObservationState::Missing,
    }
}

fn disk_state(snapshot: &SystemSnapshot) -> SnapshotObservationState {
    let observed = snapshot
        .disks
        .iter()
        .filter(|disk| disk_any_observed(disk))
        .count();
    device_state(!snapshot.disks.is_empty(), observed, snapshot.disks.len())
}

fn network_state(snapshot: &SystemSnapshot) -> SnapshotObservationState {
    let observed = snapshot
        .networks
        .iter()
        .filter(|network| network_any_observed(network))
        .count();
    device_state(
        !snapshot.networks.is_empty(),
        observed,
        snapshot.networks.len(),
    )
}

fn gpu_state(snapshot: &SystemSnapshot) -> SnapshotObservationState {
    let observed = snapshot
        .gpu
        .iter()
        .filter(|gpu| gpu_any_observed(gpu))
        .count();
    device_state(!snapshot.gpu.is_empty(), observed, snapshot.gpu.len())
}

fn service_state(services: Option<&[ServiceItem]>) -> SnapshotObservationState {
    if services.is_some() {
        SnapshotObservationState::Observed
    } else {
        SnapshotObservationState::Missing
    }
}

fn health_state(snapshot: &SystemSnapshot) -> SnapshotObservationState {
    if snapshot.health_score().is_some() {
        SnapshotObservationState::Observed
    } else {
        SnapshotObservationState::Missing
    }
}

pub(super) fn group_rows(
    base: &SnapshotEndpoint<'_>,
    target: &SnapshotEndpoint<'_>,
) -> Vec<SnapshotGroupDelta> {
    let states = [
        (
            SnapshotMetricGroup::Cpu,
            cpu_state(base.snapshot),
            cpu_state(target.snapshot),
        ),
        (
            SnapshotMetricGroup::Memory,
            memory_state(base.snapshot),
            memory_state(target.snapshot),
        ),
        (
            SnapshotMetricGroup::Disk,
            disk_state(base.snapshot),
            disk_state(target.snapshot),
        ),
        (
            SnapshotMetricGroup::Network,
            network_state(base.snapshot),
            network_state(target.snapshot),
        ),
        (
            SnapshotMetricGroup::Gpu,
            gpu_state(base.snapshot),
            gpu_state(target.snapshot),
        ),
        (
            SnapshotMetricGroup::Process,
            SnapshotObservationState::Observed,
            SnapshotObservationState::Observed,
        ),
        (
            SnapshotMetricGroup::Service,
            service_state(base.services),
            service_state(target.services),
        ),
        (
            SnapshotMetricGroup::Health,
            health_state(base.snapshot),
            health_state(target.snapshot),
        ),
    ];
    states
        .into_iter()
        .map(|(group, base_state, target_state)| SnapshotGroupDelta {
            group,
            base_state,
            target_state,
        })
        .collect()
}

pub(super) fn disk_rows(
    base: &SystemSnapshot,
    target: &SystemSnapshot,
    resources: &mut Vec<SnapshotResourceDelta>,
    truncated: &mut bool,
) {
    let base_map: BTreeMap<String, &DiskMetrics> = base
        .disks
        .iter()
        .map(|disk| (disk_key(disk), disk))
        .collect();
    let target_map: BTreeMap<String, &DiskMetrics> = target
        .disks
        .iter()
        .map(|disk| (disk_key(disk), disk))
        .collect();
    let keys: Vec<String> = base_map
        .keys()
        .chain(target_map.keys())
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if keys.len() > MAX_SNAPSHOT_DIFF_DEVICE_ROWS {
        *truncated = true;
    }
    for key in keys.iter().take(MAX_SNAPSHOT_DIFF_DEVICE_ROWS) {
        let base_disk = base_map.get(key).copied();
        let target_disk = target_map.get(key).copied();
        let subject = target_disk
            .map(disk_label)
            .or_else(|| base_disk.map(disk_label))
            .unwrap_or_else(|| key.clone());
        push_resource(
            resources,
            SnapshotResourceMetric::DiskReadBytesPerSec,
            Some(subject.clone()),
            base_disk
                .and_then(|disk| disk.current_read_bytes_per_sec())
                .map(|value| value as f64),
            target_disk
                .and_then(|disk| disk.current_read_bytes_per_sec())
                .map(|value| value as f64),
        );
        push_resource(
            resources,
            SnapshotResourceMetric::DiskWriteBytesPerSec,
            Some(subject.clone()),
            base_disk
                .and_then(|disk| disk.current_write_bytes_per_sec())
                .map(|value| value as f64),
            target_disk
                .and_then(|disk| disk.current_write_bytes_per_sec())
                .map(|value| value as f64),
        );
        push_resource(
            resources,
            SnapshotResourceMetric::DiskActiveTimePct,
            Some(subject),
            base_disk
                .and_then(|disk| disk.current_active_time_pct())
                .map(f64::from),
            target_disk
                .and_then(|disk| disk.current_active_time_pct())
                .map(f64::from),
        );
    }
}

pub(super) fn network_rows(
    base: &SystemSnapshot,
    target: &SystemSnapshot,
    resources: &mut Vec<SnapshotResourceDelta>,
    truncated: &mut bool,
) {
    let base_map: BTreeMap<String, &NetworkMetrics> = base
        .networks
        .iter()
        .map(|network| (network_key(network), network))
        .collect();
    let target_map: BTreeMap<String, &NetworkMetrics> = target
        .networks
        .iter()
        .map(|network| (network_key(network), network))
        .collect();
    let keys: Vec<String> = base_map
        .keys()
        .chain(target_map.keys())
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if keys.len() > MAX_SNAPSHOT_DIFF_DEVICE_ROWS {
        *truncated = true;
    }
    for key in keys.iter().take(MAX_SNAPSHOT_DIFF_DEVICE_ROWS) {
        let base_network = base_map.get(key).copied();
        let target_network = target_map.get(key).copied();
        let subject = target_network
            .map(network_label)
            .or_else(|| base_network.map(network_label))
            .unwrap_or_else(|| key.clone());
        push_resource(
            resources,
            SnapshotResourceMetric::NetworkRxBytesPerSec,
            Some(subject.clone()),
            base_network
                .and_then(|network| network.current_rx_bytes_per_sec())
                .map(|value| value as f64),
            target_network
                .and_then(|network| network.current_rx_bytes_per_sec())
                .map(|value| value as f64),
        );
        push_resource(
            resources,
            SnapshotResourceMetric::NetworkTxBytesPerSec,
            Some(subject.clone()),
            base_network
                .and_then(|network| network.current_tx_bytes_per_sec())
                .map(|value| value as f64),
            target_network
                .and_then(|network| network.current_tx_bytes_per_sec())
                .map(|value| value as f64),
        );
        push_resource(
            resources,
            SnapshotResourceMetric::NetworkUtilizationPct,
            Some(subject),
            base_network
                .and_then(|network| network.current_utilization_pct())
                .map(f64::from),
            target_network
                .and_then(|network| network.current_utilization_pct())
                .map(f64::from),
        );
    }
}

pub(super) fn gpu_rows(
    base: &SystemSnapshot,
    target: &SystemSnapshot,
    resources: &mut Vec<SnapshotResourceDelta>,
    truncated: &mut bool,
) {
    let base_map: BTreeMap<String, &GpuMetrics> =
        base.gpu.iter().map(|gpu| (gpu_key(gpu), gpu)).collect();
    let target_map: BTreeMap<String, &GpuMetrics> =
        target.gpu.iter().map(|gpu| (gpu_key(gpu), gpu)).collect();
    let keys: Vec<String> = base_map
        .keys()
        .chain(target_map.keys())
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if keys.len() > MAX_SNAPSHOT_DIFF_DEVICE_ROWS {
        *truncated = true;
    }
    for key in keys.iter().take(MAX_SNAPSHOT_DIFF_DEVICE_ROWS) {
        let base_gpu = base_map.get(key).copied();
        let target_gpu = target_map.get(key).copied();
        let subject = target_gpu
            .map(gpu_label)
            .or_else(|| base_gpu.map(gpu_label))
            .unwrap_or_else(|| key.clone());
        push_resource(
            resources,
            SnapshotResourceMetric::GpuUtilizationPct,
            Some(subject.clone()),
            base_gpu
                .and_then(|gpu| gpu.current_utilization_pct())
                .map(f64::from),
            target_gpu
                .and_then(|gpu| gpu.current_utilization_pct())
                .map(f64::from),
        );
        push_resource(
            resources,
            SnapshotResourceMetric::GpuMemoryUsedBytes,
            Some(subject.clone()),
            base_gpu
                .and_then(|gpu| gpu.current_memory_used_bytes())
                .map(|value| value as f64),
            target_gpu
                .and_then(|gpu| gpu.current_memory_used_bytes())
                .map(|value| value as f64),
        );
        push_resource(
            resources,
            SnapshotResourceMetric::GpuTemperatureC,
            Some(subject),
            base_gpu
                .and_then(|gpu| gpu.current_temperature_c())
                .map(f64::from),
            target_gpu
                .and_then(|gpu| gpu.current_temperature_c())
                .map(f64::from),
        );
    }
}
