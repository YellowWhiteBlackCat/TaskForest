//! Typed structured-export tables and history record references for container
//! inventory and container alert facts.
//!
//! Every builder is a pure function over core values. The tables reuse the
//! shared structured-export schema so CSV and JSONL encoders emit the same
//! typed missing states (`missing_observation`, `permission_denied`,
//! `unsupported`, `external_blocked`) instead of zero placeholders.

use serde::{Deserialize, Serialize};

use crate::core::alerts::AlertSeverity;
use crate::core::diagnostic_workbench::DiagnosticSchema;
use crate::core::structured_export::{
    ExportCell, ExportColumn, ExportMissing, ExportTable, ExportUnit, ExportValueKind,
    StructuredExportError,
};

use super::alert::{ContainerAlertFact, ContainerAlertObservation};
use super::model::{
    ContainerField, ContainerInventoryEntry, ContainerInventoryIdentity, container_runtime_code,
};
use super::snapshot::ContainerInventorySnapshot;

/// Stable schema id of the container inventory table export.
pub const CONTAINER_INVENTORY_SCHEMA_ID: &str = "taskforest.container-inventory.v1";
/// Revision of the container inventory table export.
pub const CONTAINER_INVENTORY_SCHEMA_VERSION: u32 = 1;
/// Stable schema id of the container alert-facts table export.
pub const CONTAINER_ALERT_FACTS_SCHEMA_ID: &str = "taskforest.container-alert-facts.v1";
/// Revision of the container alert-facts table export.
pub const CONTAINER_ALERT_FACTS_SCHEMA_VERSION: u32 = 1;

/// Schema descriptor for the container inventory table export.
pub const CONTAINER_INVENTORY_SCHEMA: DiagnosticSchema = DiagnosticSchema::new(
    CONTAINER_INVENTORY_SCHEMA_ID,
    CONTAINER_INVENTORY_SCHEMA_VERSION,
);
/// Schema descriptor for the container alert-facts table export.
pub const CONTAINER_ALERT_FACTS_SCHEMA: DiagnosticSchema = DiagnosticSchema::new(
    CONTAINER_ALERT_FACTS_SCHEMA_ID,
    CONTAINER_ALERT_FACTS_SCHEMA_VERSION,
);

/// Hard ceiling on history references produced from one snapshot.
pub const MAX_CONTAINER_HISTORY_REFS: usize = 4_096;

/// Container metric series that can be referenced by history/export records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerHistoryMetric {
    CpuUsagePercent,
    MemoryUsageBytes,
    NetworkRxBytes,
    NetworkTxBytes,
    BlockReadBytes,
    BlockWriteBytes,
    RestartCount,
}

impl ContainerHistoryMetric {
    /// Every history metric, in declaration order.
    pub const ALL: [Self; 7] = [
        Self::CpuUsagePercent,
        Self::MemoryUsageBytes,
        Self::NetworkRxBytes,
        Self::NetworkTxBytes,
        Self::BlockReadBytes,
        Self::BlockWriteBytes,
        Self::RestartCount,
    ];

    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::CpuUsagePercent => "container-cpu-usage-pct",
            Self::MemoryUsageBytes => "container-memory-usage-bytes",
            Self::NetworkRxBytes => "container-network-rx-bytes",
            Self::NetworkTxBytes => "container-network-tx-bytes",
            Self::BlockReadBytes => "container-block-read-bytes",
            Self::BlockWriteBytes => "container-block-write-bytes",
            Self::RestartCount => "container-restart-count",
        }
    }

    #[must_use]
    pub const fn export_unit(self) -> ExportUnit {
        match self {
            Self::CpuUsagePercent => ExportUnit::Percent,
            Self::RestartCount => ExportUnit::Count,
            Self::MemoryUsageBytes
            | Self::NetworkRxBytes
            | Self::NetworkTxBytes
            | Self::BlockReadBytes
            | Self::BlockWriteBytes => ExportUnit::Bytes,
        }
    }

    #[must_use]
    pub const fn export_value_kind(self) -> ExportValueKind {
        match self {
            Self::CpuUsagePercent => ExportValueKind::Real,
            Self::MemoryUsageBytes
            | Self::NetworkRxBytes
            | Self::NetworkTxBytes
            | Self::BlockReadBytes
            | Self::BlockWriteBytes
            | Self::RestartCount => ExportValueKind::Unsigned,
        }
    }
}

/// Stable reference to one container metric series at a sample instant.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ContainerHistoryRecordRef {
    pub identity: ContainerInventoryIdentity,
    pub metric: ContainerHistoryMetric,
    pub observed_at_ms: u64,
}

impl ContainerHistoryRecordRef {
    /// Stable series reference key independent of the sample timestamp.
    #[must_use]
    pub fn stable_key(&self) -> String {
        format!("{}:{}", self.identity.stable_key(), self.metric.slug())
    }
}

/// Build deterministic history record references for the observed entries.
///
/// The result is sorted by identity then metric and bounded by
/// [`MAX_CONTAINER_HISTORY_REFS`]. References carry identity and metric only;
/// a missing field remains a gap in history rather than a fabricated value.
#[must_use]
pub fn container_history_refs(
    observed_at_ms: u64,
    entries: &[ContainerInventoryEntry],
) -> Vec<ContainerHistoryRecordRef> {
    let mut refs = Vec::new();
    'entries: for entry in entries {
        for metric in ContainerHistoryMetric::ALL {
            if refs.len() >= MAX_CONTAINER_HISTORY_REFS {
                break 'entries;
            }
            refs.push(ContainerHistoryRecordRef {
                identity: entry.identity.clone(),
                metric,
                observed_at_ms,
            });
        }
    }
    refs.sort();
    refs
}

/// Build the typed structured-export table for one inventory snapshot.
///
/// Missing/unavailable fields become typed missing cells with their honest
/// availability reason; they are never encoded as zero.
pub fn container_inventory_table(
    snapshot: &ContainerInventorySnapshot,
) -> Result<ExportTable, StructuredExportError> {
    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("host_scope", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("runtime", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("container_id", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("name", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("state", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new(
            "restart_policy",
            ExportUnit::Unitless,
            ExportValueKind::Text,
        ),
        ExportColumn::new("owning_app", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("cpu_percent", ExportUnit::Percent, ExportValueKind::Real),
        ExportColumn::new(
            "memory_usage_bytes",
            ExportUnit::Bytes,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new(
            "memory_limit_bytes",
            ExportUnit::Bytes,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new(
            "network_rx_bytes",
            ExportUnit::Bytes,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new(
            "network_tx_bytes",
            ExportUnit::Bytes,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new(
            "block_read_bytes",
            ExportUnit::Bytes,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new(
            "block_write_bytes",
            ExportUnit::Bytes,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new(
            "restart_count",
            ExportUnit::Count,
            ExportValueKind::Unsigned,
        ),
    ];
    let mut table = ExportTable::new(columns)?;
    for entry in &snapshot.containers {
        let row = vec![
            ExportCell::unsigned(snapshot.observed_at_ms),
            ExportCell::text(entry.identity.host_scope.as_str()),
            ExportCell::text(container_runtime_code(entry.identity.runtime)),
            ExportCell::text(entry.identity.container_id.as_str()),
            text_option(entry.identity.name.as_deref()),
            text_field(&entry.state, |state| state.stable_code().to_owned()),
            text_field(&entry.restart_policy, |policy| policy.stable_code()),
            text_field(&entry.owning_app, |app| match &app.name {
                Some(name) => format!("{} ({name})", app.id),
                None => app.id.clone(),
            }),
            real_field(&entry.facts.cpu_percent),
            unsigned_field(&entry.facts.memory_usage_bytes),
            unsigned_field(&entry.facts.memory_limit_bytes),
            unsigned_field(&entry.facts.network_rx_bytes),
            unsigned_field(&entry.facts.network_tx_bytes),
            unsigned_field(&entry.facts.block_read_bytes),
            unsigned_field(&entry.facts.block_write_bytes),
            unsigned_field(&entry.facts.restart_count),
        ];
        table.push_row(row)?;
    }
    Ok(table)
}

/// Build the typed structured-export table for evaluated alert facts.
pub fn container_alert_facts_table(
    facts: &[ContainerAlertFact],
) -> Result<ExportTable, StructuredExportError> {
    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("rule_id", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("severity", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("metric", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("host_scope", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("runtime", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("container_id", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("name", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new(
            "observed_percent",
            ExportUnit::Percent,
            ExportValueKind::Real,
        ),
        ExportColumn::new(
            "threshold_percent",
            ExportUnit::Percent,
            ExportValueKind::Real,
        ),
        ExportColumn::new(
            "observed_count",
            ExportUnit::Count,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new(
            "threshold_count",
            ExportUnit::Count,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new(
            "observed_state",
            ExportUnit::Unitless,
            ExportValueKind::Text,
        ),
    ];
    let mut table = ExportTable::new(columns)?;
    for fact in facts {
        let (observed_percent, threshold_percent, observed_count, threshold_count, observed_state) =
            match &fact.observation {
                ContainerAlertObservation::CpuUsagePercent {
                    observed_percent,
                    threshold_percent,
                }
                | ContainerAlertObservation::MemoryUsagePercent {
                    observed_percent,
                    threshold_percent,
                } => (
                    real_cell(*observed_percent),
                    real_cell(*threshold_percent),
                    missing_cell(),
                    missing_cell(),
                    missing_cell(),
                ),
                ContainerAlertObservation::RestartCount {
                    observed_count,
                    threshold,
                } => (
                    missing_cell(),
                    missing_cell(),
                    ExportCell::unsigned(*observed_count),
                    ExportCell::unsigned(*threshold),
                    missing_cell(),
                ),
                ContainerAlertObservation::NotRunning { observed_state } => (
                    missing_cell(),
                    missing_cell(),
                    missing_cell(),
                    missing_cell(),
                    ExportCell::text(observed_state.stable_code()),
                ),
            };
        let row = vec![
            ExportCell::unsigned(fact.observed_at_ms),
            ExportCell::text(fact.rule_id.as_str()),
            ExportCell::text(severity_code(fact.severity)),
            ExportCell::text(fact.metric().stable_code()),
            ExportCell::text(fact.identity.host_scope.as_str()),
            ExportCell::text(container_runtime_code(fact.identity.runtime)),
            ExportCell::text(fact.identity.container_id.as_str()),
            text_option(fact.identity.name.as_deref()),
            observed_percent,
            threshold_percent,
            observed_count,
            threshold_count,
            observed_state,
        ];
        table.push_row(row)?;
    }
    Ok(table)
}

fn missing_cell() -> ExportCell {
    ExportCell::missing(ExportMissing::MISSING_OBSERVATION)
}

fn real_cell(value: f32) -> ExportCell {
    if value.is_finite() {
        ExportCell::real(f64::from(value))
    } else {
        missing_cell()
    }
}

fn text_option(value: Option<&str>) -> ExportCell {
    match value {
        Some(text) => ExportCell::text(text),
        None => missing_cell(),
    }
}

fn text_field<T>(field: &ContainerField<T>, render: impl FnOnce(&T) -> String) -> ExportCell {
    match field.value() {
        Some(value) => ExportCell::text(render(value)),
        None => ExportCell::missing(field.availability().to_export_missing()),
    }
}

fn real_field(field: &ContainerField<f32>) -> ExportCell {
    match field.value() {
        Some(value) if value.is_finite() => ExportCell::real(f64::from(*value)),
        Some(_) => missing_cell(),
        None => ExportCell::missing(field.availability().to_export_missing()),
    }
}

fn unsigned_field(field: &ContainerField<u64>) -> ExportCell {
    match field.value() {
        Some(value) => ExportCell::unsigned(*value),
        None => ExportCell::missing(field.availability().to_export_missing()),
    }
}

const fn severity_code(severity: AlertSeverity) -> &'static str {
    match severity {
        AlertSeverity::Info => "info",
        AlertSeverity::Warning => "warning",
        AlertSeverity::Critical => "critical",
    }
}
