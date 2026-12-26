//! System telemetry assembly: the six independently scheduled domains
//! (host, cpu, memory, storage, network, gpu), per-provider runtime state,
//! and the legacy `SystemSnapshot` compatibility read model.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

mod cpu;
mod domain;
mod gpu;
mod host;
mod memory;
mod network;
mod storage;

pub use cpu::CpuTelemetryObservation;
pub use domain::SystemObservationState;
pub use gpu::GpuTelemetryObservation;
pub use host::{HostRuntimeFacts, HostRuntimeObservation};
pub use memory::MemoryTelemetryObservation;
pub use network::NetworkTelemetryObservation;
pub use storage::StorageTelemetryObservation;

use super::cpu::CpuMetrics;
use super::disk::DiskMetrics;
use super::gpu::GpuMetrics;
use super::memory::{MemoryMetrics, PosixShmSegment, SysvShmSegment};
use super::network::{ListeningSocket, NetworkMetrics};
use super::{
    DiskDiscardReadout, FdPoolReadout, FileLockReadout, GpuClientProcess, GpuLinkReadout,
    GpuResetReadout, MessageQueueInventory, SemaphoreInventory, SharedMemoryCrossAudit,
};
use crate::core::device_state::{DeviceLifecycle, DeviceStatus};
use crate::core::power::{DisplayBacklightAudit, SleepInhibitAudit, UsbRuntimePmAudit};
use crate::core::system_health::{HealthScoreInput, SystemHealthScore};
use crate::core::{ProviderId, SourceStatus};

/// Runtime health of one independently selectable telemetry implementation.
///
/// This is separate from device presence: a provider may be missing while a
/// different provider still supplies a healthy baseline for the same device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderRuntimeState {
    pub provider: ProviderId,
    pub status: DeviceStatus,
    pub last_success_ms: Option<u64>,
}

/// The six independently scheduled system telemetry domains.
///
/// This bundle is a projection input, not a completion barrier. Every field
/// retains its own observation time and source outcomes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemTelemetryDomains {
    pub host: HostRuntimeObservation,
    pub cpu: CpuTelemetryObservation,
    pub memory: MemoryTelemetryObservation,
    pub storage: StorageTelemetryObservation,
    pub network: NetworkTelemetryObservation,
    pub gpu: GpuTelemetryObservation,
}

/// Compatibility read model assembled from independently sampled domains.
///
/// Native providers must publish the six domain observations instead of
/// producing this aggregate. `timestamp_ms` is the greatest current domain
/// observation time; it does not prove that the fields were sampled atomically.
#[derive(Debug, Clone, Default)]
pub struct SystemSnapshot {
    /// Compatibility projection watermark, not a common sampling instant.
    pub timestamp_ms: u64,
    pub cpu: CpuMetrics,
    pub memory: MemoryMetrics,
    pub disks: Vec<DiskMetrics>,
    pub networks: Vec<NetworkMetrics>,
    pub gpu: Vec<GpuMetrics>,
    /// Per-domain source outcomes for the current telemetry assembly. This is
    /// distinct from device lifecycle and from provider registry health:
    /// authoritative empty, partial data, and unavailable collection remain
    /// distinguishable for every top-level domain.
    pub telemetry_sources: Vec<SourceStatus>,
    /// Partial-source status for runtime provider registries. Successful
    /// device data remains present even when one enhancement provider fails.
    pub provider_states: Vec<ProviderRuntimeState>,
    /// Lifecycle sidecar keyed by stable device identity. It retains confirmed
    /// absent devices for the bounded grace period and distinguishes absence
    /// from an unavailable discovery provider.
    pub device_lifecycles: HashMap<String, DeviceLifecycle>,
    /// Native system uptime in seconds.
    pub uptime_secs: u64,
    /// Provider-observed process count and optional execution-thread count.
    ///
    /// Windows can read the process count through the normal safe `sysinfo`
    /// path while a separate native performance query may be unavailable. A
    /// missing thread count is therefore `None`, never a fabricated zero.
    pub processes: usize,
    pub threads: Option<usize>,
    /// System-wide Pressure Stall Information (PSI / memory / IO pressure).
    pub pressure: Option<super::SystemPressureSnapshot>,
    /// Raw and logical-processor-normalized host load averages.
    pub load_average: Option<super::SystemLoadAverage>,
    /// Listening-socket inventory from the network domain observation:
    /// bound TCP listeners and bound UDP sockets with owning-process
    /// attribution when the provider could establish it. Empty when the
    /// provider collected no inventory — absence is not zero sockets
    /// proven, it is simply uncollected.
    pub listening_sockets: Vec<ListeningSocket>,
    /// System V shared-memory inventory from the memory domain
    /// observation: kernel segments with owners and attachment
    /// counts. Empty when the provider collected no inventory.
    pub sysv_shm_segments: Vec<SysvShmSegment>,
    /// POSIX shared-memory objects from the memory domain observation:
    /// `/dev/shm` entries with permission mode and size. Empty when the
    /// provider collected no inventory.
    pub posix_shm_segments: Vec<PosixShmSegment>,
    /// GPU client-process inventory from the GPU domain observation:
    /// processes holding contexts on render devices with attributed
    /// memory when the provider could read it. Empty when the
    /// provider collected no inventory.
    pub gpu_clients: Vec<GpuClientProcess>,
    /// Kernel GPU reset-counter readouts from the GPU domain
    /// observation. Empty when the provider collected none.
    pub gpu_resets: Vec<GpuResetReadout>,
    /// PCIe link readouts from the GPU domain observation. Empty
    /// when the provider collected none.
    pub gpu_links: Vec<GpuLinkReadout>,
    /// File-descriptor pool occupancy from the memory domain
    /// observation. `None` when the provider collected none.
    pub fd_pool: Option<FdPoolReadout>,
    /// Per-device discard (TRIM) capability readouts from the
    /// storage domain observation. Empty when uncollected.
    pub disk_discards: Vec<DiskDiscardReadout>,
    /// Message-queue inventory from the memory domain observation.
    /// Empty when uncollected.
    pub msg_queues: MessageQueueInventory,
    /// Named-semaphore inventory from the memory domain
    /// observation. Empty when uncollected.
    pub semaphores: SemaphoreInventory,
    /// Active kernel file locks from the memory domain
    /// observation. Empty when uncollected.
    pub file_locks: Vec<FileLockReadout>,
    /// Shared-memory segment references correlated across observed
    /// process boundaries from the memory domain observation.
    /// Empty when uncollected.
    pub shared_memory_cross_audit: SharedMemoryCrossAudit,
    /// Active sleep/suspend inhibitor locks reported by the host power
    /// service. `None` when the host source is uncollected or unavailable.
    pub sleep_inhibitors: Option<SleepInhibitAudit>,
    /// USB runtime power-management audit from the host sysfs view. `None`
    /// when the host source is uncollected or unavailable.
    pub usb_runtime_pm: Option<UsbRuntimePmAudit>,
    /// Display backlight brightness and power-state observations. `None` when
    /// the host source is uncollected or unavailable.
    pub display_backlights: Option<DisplayBacklightAudit>,
}

impl SystemSnapshot {
    /// Aggregate the observed pressure, swap, and thermal facts into the
    /// shared health score. Missing evidence stays `None`; the same score
    /// rules serve every frontend and history diff surface.
    #[must_use]
    pub fn health_score(&self) -> Option<SystemHealthScore> {
        let pressure = self.pressure.as_ref();
        let swap_used_pct = self
            .memory
            .current_swap_used_bytes()
            .zip(self.memory.current_swap_total_bytes())
            .filter(|(_, total)| *total > 0)
            .map(|(used, total)| used as f32 / total as f32 * 100.0);
        let thermal_throttled = if self.cpu.packages.is_empty() {
            None
        } else {
            Some(
                self.cpu
                    .packages
                    .iter()
                    .any(|package| package.is_currently_throttled()),
            )
        };
        SystemHealthScore::calculate(HealthScoreInput {
            cpu_some_avg10: pressure
                .and_then(|value| value.cpu.current_value())
                .map(|value| value.some.avg10),
            memory_some_avg10: pressure
                .and_then(|value| value.memory.current_value())
                .map(|value| value.some.avg10),
            memory_full_avg10: pressure
                .and_then(|value| value.memory.current_value())
                .and_then(|value| value.full)
                .map(|value| value.avg10),
            io_some_avg10: pressure
                .and_then(|value| value.io.current_value())
                .map(|value| value.some.avg10),
            swap_used_pct,
            thermal_throttled,
        })
    }

    /// Build the strict legacy read model only when every domain and host
    /// scalar has a current value.
    ///
    /// A usable partial observation is current, but stale and unavailable
    /// values are rejected. Host scalars are checked independently so unknown
    /// uptime or counts cannot become zero in the compatibility snapshot.
    #[must_use]
    pub fn from_current_domains(domains: &SystemTelemetryDomains) -> Option<Self> {
        Self::assemble(domains, false)
    }

    /// Build the frontend compatibility model from the independently current
    /// core domains. Optional facets (host threads and GPU) do not block the
    /// model: their absence remains visible through `threads == None` and the
    /// GPU source status carried in `telemetry_sources`.
    #[must_use]
    pub fn from_available_domains(domains: &SystemTelemetryDomains) -> Option<Self> {
        Self::assemble(domains, true)
    }

    fn assemble(domains: &SystemTelemetryDomains, allow_optional_facets: bool) -> Option<Self> {
        let host = domains.host.current_value()?;
        let cpu = domains.cpu.current_value()?;
        let memory = domains.memory.current_value()?;
        let disks = domains
            .storage
            .current_value()?
            .iter()
            .cloned()
            .map(|mut disk| {
                disk.project_partition_lifecycle();
                disk
            })
            .collect();
        let networks = domains.network.current_value()?;
        let gpu: &[GpuMetrics] = match domains.gpu.current_value() {
            Some(gpu) => gpu,
            None if allow_optional_facets
                && matches!(
                    domains.gpu.state(),
                    SystemObservationState::Unavailable { .. }
                ) =>
            {
                &[]
            }
            None => return None,
        };

        let uptime_secs = *host.uptime_secs.current_value()?;
        let processes = usize::try_from(*host.processes.current_value()?).ok()?;
        let threads = host
            .threads
            .current_value()
            .and_then(|value| usize::try_from(*value).ok());
        if !allow_optional_facets && threads.is_none() {
            return None;
        }
        let timestamp_ms = [
            domains.host.state().observed_at_ms()?,
            domains.cpu.state().observed_at_ms()?,
            domains.memory.state().observed_at_ms()?,
            domains.storage.state().observed_at_ms()?,
            domains.network.state().observed_at_ms()?,
        ]
        .into_iter()
        .chain(domains.gpu.state().observed_at_ms())
        .max()?;

        let mut telemetry_sources = Vec::new();
        telemetry_sources.extend_from_slice(domains.host.sources());
        telemetry_sources.extend_from_slice(domains.cpu.sources());
        telemetry_sources.extend_from_slice(domains.memory.sources());
        telemetry_sources.extend_from_slice(domains.storage.sources());
        telemetry_sources.extend_from_slice(domains.network.sources());
        telemetry_sources.extend_from_slice(domains.gpu.sources());
        telemetry_sources.sort_by(|left, right| left.provider.cmp(&right.provider));

        let mut provider_states = Vec::new();
        provider_states.extend_from_slice(domains.storage.provider_states());
        provider_states.extend_from_slice(domains.network.provider_states());
        provider_states.extend_from_slice(domains.gpu.provider_states());
        provider_states = sorted_provider_states(provider_states);

        let mut device_lifecycles = HashMap::new();
        for domain_lifecycles in [
            domains.storage.device_lifecycles(),
            domains.network.device_lifecycles(),
            domains.gpu.device_lifecycles(),
        ] {
            for (device_id, lifecycle) in domain_lifecycles {
                if device_lifecycles
                    .insert(device_id.as_str().to_owned(), *lifecycle)
                    .is_some()
                {
                    return None;
                }
            }
        }

        Some(Self {
            timestamp_ms,
            cpu: cpu.clone(),
            memory: memory.clone(),
            disks,
            networks: networks.to_vec(),
            gpu: gpu.to_vec(),
            telemetry_sources,
            provider_states,
            device_lifecycles,
            uptime_secs,
            processes,
            threads,
            pressure: host.pressure.current_value().copied(),
            load_average: host.load_average.current_value().copied(),
            listening_sockets: domains.network.listening_sockets().to_vec(),
            sysv_shm_segments: domains.memory.sysv_shm_segments().to_vec(),
            posix_shm_segments: domains.memory.posix_shm_segments().to_vec(),
            gpu_clients: domains.gpu.gpu_clients().to_vec(),
            gpu_resets: domains.gpu.gpu_resets().to_vec(),
            gpu_links: domains.gpu.gpu_links().to_vec(),
            fd_pool: domains.memory.fd_pool(),
            disk_discards: domains.storage.disk_discards().to_vec(),
            msg_queues: domains.memory.msg_queues().clone(),
            semaphores: domains.memory.semaphores().clone(),
            file_locks: domains.memory.file_locks().to_vec(),
            shared_memory_cross_audit: domains.memory.shared_memory_cross_audit().clone(),
            sleep_inhibitors: host.sleep_inhibitors.current_value().cloned(),
            usb_runtime_pm: host.usb_runtime_pm.current_value().cloned(),
            display_backlights: host.display_backlights.current_value().cloned(),
        })
    }
}

fn sorted_provider_states(
    mut provider_states: Vec<ProviderRuntimeState>,
) -> Vec<ProviderRuntimeState> {
    provider_states.sort_by(|left, right| left.provider.cmp(&right.provider));
    provider_states
}

#[cfg(test)]
#[path = "../../../tests/headless/metrics/system.rs"]
mod tests;
