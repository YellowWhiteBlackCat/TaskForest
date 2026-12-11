//! GPU system-telemetry domain collector.
//!
//! Owns `LinuxGpuTelemetryCollector`, which holds the runtime-selected
//! all-hardware provider registry and GPU device lifecycle state.

use std::path::Path;
use std::time::Instant;

use taskforest_core::core::metrics::GpuClientProcess;
use taskforest_core::{
    DEFAULT_DEVICE_ABSENCE_RETENTION_MS, DeviceLifecycleRegistry, DeviceRefreshOutcome,
    DeviceStatus, GpuMetrics, GpuTelemetryObservation,
};

use super::{LinuxSystemDomainCollector, SourceQuality, device_quality, lifecycle_snapshot};
use crate::engine::collector::lifecycle::reconcile_devices;
use crate::engine::hardware::GpuProviderRegistry;
use taskforest_core::FailureKind;
use taskforest_core::SourceOutcome;

/// Upper bound on GPU client rows carried by one observation.
const MAX_GPU_CLIENTS: usize = 256;

/// fdinfo memory keys in priority order (kernel DRM drivers differ).
const FDINFO_MEMORY_KEYS: [&str; 3] = ["drm-vram-memory", "drm-memory", "drm-gtt-memory"];

/// GPU-only collector owning the runtime-selected all-hardware provider
/// registry and GPU lifecycle state.
pub(crate) struct LinuxGpuTelemetryCollector {
    registry: GpuProviderRegistry,
    lifecycles: DeviceLifecycleRegistry,
    last_value: Option<(Vec<GpuMetrics>, u64)>,
    last_clients: Vec<GpuClientProcess>,
}

impl LinuxGpuTelemetryCollector {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            registry: GpuProviderRegistry::standard(),
            lifecycles: DeviceLifecycleRegistry::new(DEFAULT_DEVICE_ABSENCE_RETENTION_MS),
            last_value: None,
            last_clients: Vec::new(),
        }
    }

    pub(crate) fn observe(&mut self, now: Instant, now_ms: u64) -> GpuTelemetryObservation {
        <Self as LinuxSystemDomainCollector>::observe(self, now, now_ms)
    }
}

impl Default for LinuxGpuTelemetryCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxSystemDomainCollector for LinuxGpuTelemetryCollector {
    type Observation = GpuTelemetryObservation;

    fn observe(&mut self, now: Instant, now_ms: u64) -> Self::Observation {
        let snapshot = self.registry.collect(now, now_ms);
        let refresh = snapshot
            .authoritative_refresh
            .unwrap_or(DeviceRefreshOutcome::Unavailable(DeviceStatus::Stale));
        let mut metrics = snapshot.metrics;
        let lifecycle_delta =
            reconcile_devices(&mut self.lifecycles, &mut metrics, refresh, now_ms);
        self.registry
            .prune_generations(&lifecycle_delta.newly_absent);
        self.registry.prune_generations(&lifecycle_delta.expired);

        let lifecycles = lifecycle_snapshot(&self.lifecycles);
        let clients = collect_gpu_clients(Path::new("/proc"));
        let quality = device_quality(
            match refresh {
                DeviceRefreshOutcome::Complete => SourceOutcome::Available,
                DeviceRefreshOutcome::Unavailable(status) => SourceOutcome::Unavailable(
                    status.failure().unwrap_or(FailureKind::ProviderFault),
                ),
            },
            !metrics.is_empty(),
            &snapshot.sources,
        );
        match quality {
            SourceQuality::Current => {
                self.last_value = Some((metrics.clone(), now_ms));
                self.last_clients.clone_from(&clients);
                GpuTelemetryObservation::current(
                    metrics,
                    now_ms,
                    snapshot.sources,
                    snapshot.provider_states,
                    lifecycles,
                )
                .with_gpu_clients(clients)
            }
            SourceQuality::Partial(failure) => {
                self.last_value = Some((metrics.clone(), now_ms));
                self.last_clients.clone_from(&clients);
                GpuTelemetryObservation::partial(
                    metrics,
                    now_ms,
                    failure,
                    snapshot.sources,
                    snapshot.provider_states,
                    lifecycles,
                )
                .with_gpu_clients(clients)
            }
            SourceQuality::Unavailable(failure) => self.last_value.as_ref().map_or_else(
                || {
                    GpuTelemetryObservation::unavailable(
                        failure,
                        snapshot.sources.clone(),
                        snapshot.provider_states.clone(),
                        lifecycles.clone(),
                    )
                    .with_gpu_clients(self.last_clients.clone())
                },
                |(last_value, last_success_ms)| {
                    GpuTelemetryObservation::stale(
                        last_value.clone(),
                        *last_success_ms,
                        failure,
                        snapshot.sources.clone(),
                        snapshot.provider_states.clone(),
                        lifecycles.clone(),
                    )
                    .with_gpu_clients(self.last_clients.clone())
                },
            ),
        }
    }
}

/// Enumerate GPU client processes by scanning proc fd tables for
/// `/dev/dri/*` device fds and reading the matching fdinfo. One row
/// per open device fd (context handle); unreadable pid/fd dirs are
/// skipped rather than failing the scan. Sorted by (pid, device,
/// client id) and capped deterministically.
fn collect_gpu_clients(proc_root: &Path) -> Vec<GpuClientProcess> {
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return Vec::new();
    };
    let mut clients = Vec::new();
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let pid_dir = entry.path();
        let Ok(fds) = std::fs::read_dir(pid_dir.join("fd")) else {
            continue;
        };
        let process_name = std::fs::read_to_string(pid_dir.join("comm"))
            .map(|text| text.trim().to_owned())
            .ok()
            .filter(|name| !name.is_empty());
        for fd in fds.flatten() {
            let Ok(target) = std::fs::read_link(fd.path()) else {
                continue;
            };
            let device = target.to_string_lossy();
            if !device.starts_with("/dev/dri/") {
                continue;
            }
            let fdinfo = std::fs::read_to_string(pid_dir.join("fdinfo").join(fd.file_name()))
                .unwrap_or_default();
            let (client_id, memory_bytes) = parse_drm_fdinfo(&fdinfo);
            clients.push(GpuClientProcess {
                pid,
                process_name: process_name.clone(),
                device: Some(device.into_owned()),
                client_id,
                memory_bytes,
            });
        }
    }
    clients.sort_by(|left, right| {
        (left.pid, &left.device, &left.client_id).cmp(&(right.pid, &right.device, &right.client_id))
    });
    clients.truncate(MAX_GPU_CLIENTS);
    clients
}

/// Extract `(drm-client-id, resident memory)` from one fdinfo text.
/// Memory uses the first present key of [`FDINFO_MEMORY_KEYS`]; the
/// numeric token is taken exactly as the kernel reports it.
fn parse_drm_fdinfo(text: &str) -> (Option<String>, Option<u64>) {
    let mut client_id = None;
    let mut memory_by_key: [Option<u64>; 3] = [None; 3];
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key == "drm-client-id" {
            client_id = (!value.is_empty()).then(|| value.to_owned());
        } else if let Some(slot) = FDINFO_MEMORY_KEYS.iter().position(|name| *name == key)
            && let Some(parsed) = value
                .split_whitespace()
                .next()
                .and_then(|token| token.parse::<u64>().ok())
            && memory_by_key[slot].is_none()
        {
            memory_by_key[slot] = Some(parsed);
        }
    }
    let memory_bytes = memory_by_key.into_iter().find_map(|value| value);
    (client_id, memory_bytes)
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_collector_domains_gpu_tests.rs"]
mod tests;
