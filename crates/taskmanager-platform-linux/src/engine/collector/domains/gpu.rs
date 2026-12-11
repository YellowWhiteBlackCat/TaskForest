//! GPU system-telemetry domain collector.
//!
//! Owns `LinuxGpuTelemetryCollector`, which holds the runtime-selected
//! all-hardware provider registry and GPU device lifecycle state.

use std::path::Path;
use std::time::Instant;

use taskforest_core::core::metrics::{GpuClientProcess, GpuLinkReadout, GpuResetReadout};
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

/// Upper bound on GPU reset readouts carried by one observation.
const MAX_GPU_RESETS: usize = 64;

/// Upper bound on GPU link readouts carried by one observation.
const MAX_GPU_LINKS: usize = 64;

/// Kernel reset-counter files probed per DRM card device directory.
const RESET_COUNTER_FILES: [&str; 3] = ["reset_count", "gpu_reset_count", "engine_reset_count"];

/// fdinfo memory keys in priority order (kernel DRM drivers differ).
const FDINFO_MEMORY_KEYS: [&str; 3] = ["drm-vram-memory", "drm-memory", "drm-gtt-memory"];

/// GPU-only collector owning the runtime-selected all-hardware provider
/// registry and GPU lifecycle state.
pub(crate) struct LinuxGpuTelemetryCollector {
    registry: GpuProviderRegistry,
    lifecycles: DeviceLifecycleRegistry,
    last_value: Option<(Vec<GpuMetrics>, u64)>,
    last_clients: Vec<GpuClientProcess>,
    last_resets: Vec<GpuResetReadout>,
    last_links: Vec<GpuLinkReadout>,
}

impl LinuxGpuTelemetryCollector {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            registry: GpuProviderRegistry::standard(),
            lifecycles: DeviceLifecycleRegistry::new(DEFAULT_DEVICE_ABSENCE_RETENTION_MS),
            last_value: None,
            last_clients: Vec::new(),
            last_resets: Vec::new(),
            last_links: Vec::new(),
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
        let resets = collect_gpu_resets(Path::new("/sys"));
        let links = collect_gpu_links(Path::new("/sys"));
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
                self.last_resets.clone_from(&resets);
                self.last_links.clone_from(&links);
                GpuTelemetryObservation::current(
                    metrics,
                    now_ms,
                    snapshot.sources,
                    snapshot.provider_states,
                    lifecycles,
                )
                .with_gpu_clients(clients)
                .with_gpu_resets(resets)
                .with_gpu_links(links)
            }
            SourceQuality::Partial(failure) => {
                self.last_value = Some((metrics.clone(), now_ms));
                self.last_clients.clone_from(&clients);
                self.last_resets.clone_from(&resets);
                self.last_links.clone_from(&links);
                GpuTelemetryObservation::partial(
                    metrics,
                    now_ms,
                    failure,
                    snapshot.sources,
                    snapshot.provider_states,
                    lifecycles,
                )
                .with_gpu_clients(clients)
                .with_gpu_resets(resets)
                .with_gpu_links(links)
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
                    .with_gpu_resets(self.last_resets.clone())
                    .with_gpu_links(self.last_links.clone())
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
                    .with_gpu_resets(self.last_resets.clone())
                    .with_gpu_links(self.last_links.clone())
                },
            ),
        }
    }
}

/// Read PCIe link speed/width from every DRM card device directory
/// under `<sys_root>/class/drm/card<N>/device`. Values are carried
/// verbatim (trimmed); a card exposing neither file contributes no
/// readout.
fn collect_gpu_links(sys_root: &Path) -> Vec<GpuLinkReadout> {
    let Ok(entries) = std::fs::read_dir(sys_root.join("class/drm")) else {
        return Vec::new();
    };
    let mut readouts = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(suffix) = name.strip_prefix("card") else {
            continue;
        };
        if suffix.is_empty() || !suffix.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let device_dir = entry.path().join("device");
        let read_trimmed = |file: &str| {
            std::fs::read_to_string(device_dir.join(file))
                .map(|text| text.trim().to_owned())
                .ok()
                .filter(|value| !value.is_empty())
        };
        let link_speed = read_trimmed("current_link_speed");
        let link_width = read_trimmed("current_link_width");
        let max_link_speed = read_trimmed("max_link_speed");
        let max_link_width = read_trimmed("max_link_width");
        if link_speed.is_some()
            || link_width.is_some()
            || max_link_speed.is_some()
            || max_link_width.is_some()
        {
            readouts.push(GpuLinkReadout {
                device: name,
                link_speed,
                link_width,
                max_link_speed,
                max_link_width,
            });
        }
    }
    readouts.sort_by(|left, right| left.device.cmp(&right.device));
    readouts.truncate(MAX_GPU_LINKS);
    readouts
}

/// Read kernel reset counters from every DRM card device directory
/// under `<sys_root>/class/drm/card<N>/device`: the known counter
/// files plus the i915 `error` file's `Reset count:` line when
/// readable. Drivers without counters contribute no readout.
fn collect_gpu_resets(sys_root: &Path) -> Vec<GpuResetReadout> {
    let Ok(entries) = std::fs::read_dir(sys_root.join("class/drm")) else {
        return Vec::new();
    };
    let mut readouts = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(suffix) = name.strip_prefix("card") else {
            continue;
        };
        if suffix.is_empty() || !suffix.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let device_dir = entry.path().join("device");
        for source in RESET_COUNTER_FILES {
            let Ok(text) = std::fs::read_to_string(device_dir.join(source)) else {
                continue;
            };
            if let Some(count) = text
                .split_whitespace()
                .next()
                .and_then(|token| token.parse::<u64>().ok())
            {
                readouts.push(GpuResetReadout {
                    device: name.clone(),
                    source: source.to_owned(),
                    count,
                });
            }
        }
        if let Ok(text) = std::fs::read_to_string(device_dir.join("error"))
            && let Some(count) = parse_i915_reset_count(&text)
        {
            readouts.push(GpuResetReadout {
                device: name,
                source: "error".to_owned(),
                count,
            });
        }
    }
    readouts
        .sort_by(|left, right| (&left.device, &left.source).cmp(&(&right.device, &right.source)));
    readouts.truncate(MAX_GPU_RESETS);
    readouts
}

/// The i915 error file carries a `Reset count: N` line among its
/// hang-record dump; absent or unreadable means no readout.
fn parse_i915_reset_count(text: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let value = line.trim().strip_prefix("Reset count:")?;
        value.trim().parse::<u64>().ok()
    })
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
