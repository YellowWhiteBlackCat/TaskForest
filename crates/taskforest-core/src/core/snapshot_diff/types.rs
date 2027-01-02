//! Typed vocabulary, diagnostics rows, endpoints, and document schema for
//! full-system snapshot differentials.

use serde::Serialize;

use crate::core::diagnostic_source::DiagnosticSourceIdentity;
use crate::core::metrics::SystemSnapshot;
use crate::core::process::ProcessItem;
use crate::core::services::ServiceItem;

use super::summary::snapshot_diff_summary_text;

/// Stable identifier of the exported snapshot-differential JSON schema.
pub const SNAPSHOT_DIFF_SCHEMA_ID: &str = "taskforest.snapshot-diff.v1";
/// Numeric schema revision mirrored into the exported document header.
pub const SNAPSHOT_DIFF_SCHEMA_VERSION: u32 = 1;
/// Maximum process delta rows retained in one rendered diff. Counts still
/// report every added, removed, changed, and identity-changed process.
pub const MAX_SNAPSHOT_DIFF_PROCESS_ROWS: usize = 48;
/// Maximum service delta rows retained in one rendered diff.
pub const MAX_SNAPSHOT_DIFF_SERVICE_ROWS: usize = 48;
/// Maximum device subjects retained per hardware group.
pub const MAX_SNAPSHOT_DIFF_DEVICE_ROWS: usize = 32;

/// One diagnostic group represented in a snapshot differential.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotMetricGroup {
    Cpu,
    Memory,
    Disk,
    Network,
    Gpu,
    Process,
    Service,
    Health,
}

impl SnapshotMetricGroup {
    /// Stable order for every group summary row.
    pub const ALL: [Self; 8] = [
        Self::Cpu,
        Self::Memory,
        Self::Disk,
        Self::Network,
        Self::Gpu,
        Self::Process,
        Self::Service,
        Self::Health,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::Disk => "disk",
            Self::Network => "network",
            Self::Gpu => "gpu",
            Self::Process => "process",
            Self::Service => "service",
            Self::Health => "health",
        }
    }

    /// Locale-catalog key owned by this vocabulary.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Cpu => "snapshot_diff.group.cpu",
            Self::Memory => "snapshot_diff.group.memory",
            Self::Disk => "snapshot_diff.group.disk",
            Self::Network => "snapshot_diff.group.network",
            Self::Gpu => "snapshot_diff.group.gpu",
            Self::Process => "snapshot_diff.group.process",
            Self::Service => "snapshot_diff.group.service",
            Self::Health => "snapshot_diff.group.health",
        }
    }
}

/// One resource metric compared between two snapshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotResourceMetric {
    CpuUsagePct,
    MemoryUsedBytes,
    SwapUsedBytes,
    DiskReadBytesPerSec,
    DiskWriteBytesPerSec,
    DiskActiveTimePct,
    NetworkRxBytesPerSec,
    NetworkTxBytesPerSec,
    NetworkUtilizationPct,
    GpuUtilizationPct,
    GpuMemoryUsedBytes,
    GpuTemperatureC,
    ProcessCount,
    ThreadCount,
    HealthScore,
}

impl SnapshotResourceMetric {
    /// Stable display order for every resource row (system rows first, then
    /// per-device disk, network, and GPU rows).
    pub const ALL: [Self; 15] = [
        Self::CpuUsagePct,
        Self::MemoryUsedBytes,
        Self::SwapUsedBytes,
        Self::ProcessCount,
        Self::ThreadCount,
        Self::HealthScore,
        Self::DiskReadBytesPerSec,
        Self::DiskWriteBytesPerSec,
        Self::DiskActiveTimePct,
        Self::NetworkRxBytesPerSec,
        Self::NetworkTxBytesPerSec,
        Self::NetworkUtilizationPct,
        Self::GpuUtilizationPct,
        Self::GpuMemoryUsedBytes,
        Self::GpuTemperatureC,
    ];

    /// Diagnostic group owned by this metric.
    #[must_use]
    pub const fn group(self) -> SnapshotMetricGroup {
        match self {
            Self::CpuUsagePct => SnapshotMetricGroup::Cpu,
            Self::MemoryUsedBytes | Self::SwapUsedBytes => SnapshotMetricGroup::Memory,
            Self::DiskReadBytesPerSec | Self::DiskWriteBytesPerSec | Self::DiskActiveTimePct => {
                SnapshotMetricGroup::Disk
            }
            Self::NetworkRxBytesPerSec
            | Self::NetworkTxBytesPerSec
            | Self::NetworkUtilizationPct => SnapshotMetricGroup::Network,
            Self::GpuUtilizationPct | Self::GpuMemoryUsedBytes | Self::GpuTemperatureC => {
                SnapshotMetricGroup::Gpu
            }
            Self::ProcessCount | Self::ThreadCount => SnapshotMetricGroup::Process,
            Self::HealthScore => SnapshotMetricGroup::Health,
        }
    }

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::CpuUsagePct => "cpu_usage_pct",
            Self::MemoryUsedBytes => "memory_used_bytes",
            Self::SwapUsedBytes => "swap_used_bytes",
            Self::DiskReadBytesPerSec => "disk_read_bytes_per_sec",
            Self::DiskWriteBytesPerSec => "disk_write_bytes_per_sec",
            Self::DiskActiveTimePct => "disk_active_time_pct",
            Self::NetworkRxBytesPerSec => "network_rx_bytes_per_sec",
            Self::NetworkTxBytesPerSec => "network_tx_bytes_per_sec",
            Self::NetworkUtilizationPct => "network_utilization_pct",
            Self::GpuUtilizationPct => "gpu_utilization_pct",
            Self::GpuMemoryUsedBytes => "gpu_memory_used_bytes",
            Self::GpuTemperatureC => "gpu_temperature_c",
            Self::ProcessCount => "process_count",
            Self::ThreadCount => "thread_count",
            Self::HealthScore => "health_score",
        }
    }

    /// Locale-catalog key owned by this vocabulary.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::CpuUsagePct => "snapshot_diff.cpu",
            Self::MemoryUsedBytes => "snapshot_diff.memory",
            Self::SwapUsedBytes => "snapshot_diff.swap",
            Self::DiskReadBytesPerSec => "snapshot_diff.disk_read",
            Self::DiskWriteBytesPerSec => "snapshot_diff.disk_write",
            Self::DiskActiveTimePct => "snapshot_diff.disk_active",
            Self::NetworkRxBytesPerSec => "snapshot_diff.net_rx",
            Self::NetworkTxBytesPerSec => "snapshot_diff.net_tx",
            Self::NetworkUtilizationPct => "snapshot_diff.net_util",
            Self::GpuUtilizationPct => "snapshot_diff.gpu_util",
            Self::GpuMemoryUsedBytes => "snapshot_diff.gpu_memory",
            Self::GpuTemperatureC => "snapshot_diff.gpu_temp",
            Self::ProcessCount => "snapshot_diff.processes",
            Self::ThreadCount => "snapshot_diff.threads",
            Self::HealthScore => "snapshot_diff.health",
        }
    }
}

/// One endpoint comparison for a resource metric. `subject` names the device
/// or interface for per-device rows and stays absent for system-wide rows.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SnapshotResourceDelta {
    pub group: SnapshotMetricGroup,
    pub metric: SnapshotResourceMetric,
    pub subject: Option<String>,
    pub base: Option<f64>,
    pub target: Option<f64>,
    pub delta: Option<f64>,
}

/// How completely one group was observed at one endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotObservationState {
    Observed,
    Partial,
    Missing,
}

impl SnapshotObservationState {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::Partial => "partial",
            Self::Missing => "missing",
        }
    }
}

/// Observation completeness of one group at both endpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SnapshotGroupDelta {
    pub group: SnapshotMetricGroup,
    pub base_state: SnapshotObservationState,
    pub target_state: SnapshotObservationState,
}

/// How one process participated in a snapshot differential.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotProcessDeltaKind {
    Added,
    Removed,
    Changed,
    IdentityChanged,
}

impl SnapshotProcessDeltaKind {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Changed => "changed",
            Self::IdentityChanged => "identity_changed",
        }
    }

    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Added => "snapshot_diff.added",
            Self::Removed => "snapshot_diff.removed",
            Self::Changed => "snapshot_diff.changed",
            Self::IdentityChanged => "snapshot_diff.identity_changed",
        }
    }
}

/// One bounded process-set change row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SnapshotProcessDelta {
    pub kind: SnapshotProcessDeltaKind,
    pub host: String,
    pub pid: u32,
    pub name: String,
    /// Base name when a changed or recycled identity carried a different name.
    pub previous_name: Option<String>,
    pub base_cpu_pct: Option<f32>,
    pub target_cpu_pct: Option<f32>,
    pub base_memory_bytes: Option<u64>,
    pub target_memory_bytes: Option<u64>,
}

/// How one service participated in a snapshot differential.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotServiceDeltaKind {
    Added,
    Removed,
    Changed,
}

/// One bounded service-set change row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SnapshotServiceDelta {
    pub kind: SnapshotServiceDeltaKind,
    pub host: String,
    pub service_id: String,
    pub name: String,
    pub base_status: Option<String>,
    pub target_status: Option<String>,
}

/// Complete differential between two recorded system observations.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SystemSnapshotDiff {
    pub base_source: DiagnosticSourceIdentity,
    pub target_source: DiagnosticSourceIdentity,
    pub base_timestamp_ms: u64,
    pub target_timestamp_ms: u64,
    pub cross_host: bool,
    pub added_processes: usize,
    pub removed_processes: usize,
    pub changed_processes: usize,
    pub identity_changed_processes: usize,
    pub process_rows: Vec<SnapshotProcessDelta>,
    pub added_services: usize,
    pub removed_services: usize,
    pub changed_services: usize,
    pub service_rows: Vec<SnapshotServiceDelta>,
    pub resources: Vec<SnapshotResourceDelta>,
    pub groups: Vec<SnapshotGroupDelta>,
    pub truncated: bool,
}

/// One observation endpoint fed into [`diff_system_snapshots`].
#[derive(Clone, Copy, Debug)]
pub struct SnapshotEndpoint<'a> {
    pub source: &'a DiagnosticSourceIdentity,
    pub timestamp_ms: u64,
    pub snapshot: &'a SystemSnapshot,
    pub processes: &'a [ProcessItem],
    /// `None` means the service inventory was not observed; `Some(empty)`
    /// means it was observed and contained no services.
    pub services: Option<&'a [ServiceItem]>,
}

impl<'a> SnapshotEndpoint<'a> {
    #[must_use]
    pub const fn new(
        source: &'a DiagnosticSourceIdentity,
        snapshot: &'a SystemSnapshot,
        processes: &'a [ProcessItem],
        services: Option<&'a [ServiceItem]>,
    ) -> Self {
        Self {
            source,
            timestamp_ms: snapshot.timestamp_ms,
            snapshot,
            processes,
            services,
        }
    }
}

/// Exported snapshot-differential document carrying schema identity and a
/// deterministic human-readable summary beside the structured diff.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SnapshotDiffDocument {
    pub schema: &'static str,
    pub schema_version: u32,
    pub summary: String,
    pub diff: SystemSnapshotDiff,
}

impl SnapshotDiffDocument {
    #[must_use]
    pub fn from_diff(diff: SystemSnapshotDiff) -> Self {
        Self {
            schema: SNAPSHOT_DIFF_SCHEMA_ID,
            schema_version: SNAPSHOT_DIFF_SCHEMA_VERSION,
            summary: snapshot_diff_summary_text(&diff),
            diff,
        }
    }

    pub fn encode_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}
