//! Typed structured-export tables over existing core projection types.
//!
//! These builders reuse core's current-value accessors so the CSV/JSONL
//! encoders never re-export a legacy compatibility zero as a measurement. A
//! current `None` becomes [`ExportCell::Missing`] with the typed unavailable
//! reason where the observation carries one, otherwise `missing_observation`.

use super::error::StructuredExportError;
use super::schema::{
    ExportCell, ExportColumn, ExportMissing, ExportTable, ExportUnit, ExportValueKind,
};
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::history::{ApplicationHistoryIdentity, HistoricalSeries, HistoryMetric};
use crate::core::metrics::ScalarObservation;
use crate::core::process::{ProcessItem, ProcessMetadataAvailability, ProcessMetadataFailure};
use crate::core::services::{ServiceItem, ServiceScope};
use crate::core::startup::{
    StartupControlPolicy, StartupEntry, StartupImpact, StartupImpactEvidence, StartupScope,
    StartupSource,
};

/// Build a process table for one observation instant.
pub fn processes_table(
    timestamp_ms: u64,
    processes: &[ProcessItem],
) -> Result<ExportTable, StructuredExportError> {
    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("pid", ExportUnit::Unitless, ExportValueKind::Unsigned),
        ExportColumn::new(
            "parent_pid",
            ExportUnit::Unitless,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new("name", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("cpu_percent", ExportUnit::Percent, ExportValueKind::Real),
        ExportColumn::new("memory_bytes", ExportUnit::Bytes, ExportValueKind::Unsigned),
        ExportColumn::new(
            "disk_read_bytes_per_sec",
            ExportUnit::BytesPerSecond,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new(
            "disk_write_bytes_per_sec",
            ExportUnit::BytesPerSecond,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new("threads", ExportUnit::Count, ExportValueKind::Unsigned),
        ExportColumn::new("status", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("user", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new(
            "executable_path",
            ExportUnit::Unitless,
            ExportValueKind::Text,
        ),
    ];
    let mut table = ExportTable::new(columns)?;
    for process in processes {
        let observations = process.scalar_observations();
        let metadata = process.metadata_observations();
        let row = vec![
            ExportCell::unsigned(timestamp_ms),
            ExportCell::unsigned(u64::from(process.pid)),
            optional_unsigned(process.parent_pid.map(u64::from)),
            ExportCell::text(process.name.as_str()),
            match process.current_cpu_percentage() {
                Some(value) if value.is_finite() => ExportCell::real(f64::from(value)),
                Some(_) => ExportCell::missing(ExportMissing::MISSING_OBSERVATION),
                None => ExportCell::missing(scalar_missing(&observations.cpu_percentage)),
            },
            optional_unsigned_with_reason(
                process.current_memory_bytes(),
                scalar_missing(&observations.memory_bytes),
            ),
            optional_unsigned_with_reason(
                process.current_disk_read_bytes_per_sec(),
                scalar_missing(&observations.disk_read_bytes_per_sec),
            ),
            optional_unsigned_with_reason(
                process.current_disk_write_bytes_per_sec(),
                scalar_missing(&observations.disk_write_bytes_per_sec),
            ),
            optional_unsigned_with_reason(
                process.current_threads().map(u64::from),
                scalar_missing(&observations.threads),
            ),
            ExportCell::text(process.status.as_str()),
            match process.current_user() {
                Some(user) => ExportCell::text(user),
                None => ExportCell::missing(metadata_missing(metadata.owner.availability())),
            },
            match process.current_exe_path() {
                Some(path) => ExportCell::text(path.to_string_lossy().into_owned()),
                None => {
                    ExportCell::missing(metadata_missing(metadata.executable_path.availability()))
                }
            },
        ];
        table.push_row(row)?;
    }
    Ok(table)
}

/// Build a service-inventory table for one observation instant.
pub fn services_table(
    timestamp_ms: u64,
    services: &[ServiceItem],
) -> Result<ExportTable, StructuredExportError> {
    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("service_id", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("name", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("status", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("description", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("load_state", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("active_state", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("sub_state", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("scope", ExportUnit::Unitless, ExportValueKind::Text),
    ];
    let mut table = ExportTable::new(columns)?;
    for service in services {
        let scope = match service.scope {
            Some(ServiceScope::System) => ExportCell::text("system"),
            Some(ServiceScope::User) => ExportCell::text("user"),
            None => ExportCell::missing(ExportMissing::MISSING_OBSERVATION),
        };
        let row = vec![
            ExportCell::unsigned(timestamp_ms),
            ExportCell::text(service.id.as_str()),
            ExportCell::text(service.name.as_str()),
            ExportCell::text(service.status.as_str()),
            ExportCell::text(service.description.as_str()),
            ExportCell::text(service.load_state.as_str()),
            ExportCell::text(service.active_state.as_str()),
            ExportCell::text(service.sub_state.as_str()),
            scope,
        ];
        table.push_row(row)?;
    }
    Ok(table)
}

/// Build a startup-entry table for one observation instant.
pub fn startup_table(
    timestamp_ms: u64,
    entries: &[StartupEntry],
) -> Result<ExportTable, StructuredExportError> {
    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("entry_id", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("name", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("exec", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("enabled", ExportUnit::Unitless, ExportValueKind::Bool),
        ExportColumn::new("source", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("scope", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("impact", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new(
            "control_policy",
            ExportUnit::Unitless,
            ExportValueKind::Text,
        ),
        ExportColumn::new(
            "impact_duration_ms",
            ExportUnit::UnixMillis,
            ExportValueKind::Unsigned,
        ),
    ];
    let mut table = ExportTable::new(columns)?;
    for entry in entries {
        let duration = match entry.impact_evidence {
            StartupImpactEvidence::Measured { duration_ms } => ExportCell::unsigned(duration_ms),
            StartupImpactEvidence::Unknown { .. } => {
                ExportCell::missing(ExportMissing::MISSING_OBSERVATION)
            }
        };
        let row = vec![
            ExportCell::unsigned(timestamp_ms),
            ExportCell::text(entry.id.as_str()),
            ExportCell::text(entry.name.as_str()),
            ExportCell::text(entry.exec.as_str()),
            ExportCell::boolean(entry.enabled),
            ExportCell::text(startup_source_code(entry.source)),
            ExportCell::text(startup_scope_code(entry.scope)),
            ExportCell::text(startup_impact_code(entry.impact)),
            ExportCell::text(startup_control_code(entry.control_policy)),
            duration,
        ];
        table.push_row(row)?;
    }
    Ok(table)
}

/// Build a long-form history-series table across persisted series.
///
/// `timestamp_ms` is the sample completion time; `measured_at_ms` stays a
/// separate column and is missing when the sample is an explicit gap. A missing
/// sample value is an empty/null cell, never zero.
pub fn history_table(series: &[HistoricalSeries]) -> Result<ExportTable, StructuredExportError> {
    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new(
            "measured_at_ms",
            ExportUnit::UnixMillis,
            ExportValueKind::Unsigned,
        ),
        ExportColumn::new("metric", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("unit", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("series_scope", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("value", ExportUnit::Unitless, ExportValueKind::Real),
    ];
    let mut table = ExportTable::new(columns)?;
    for entry in series {
        let key = &entry.key;
        let metric = key.metric();
        let unit = history_unit(metric);
        let scope = history_scope(key);
        for sample in &entry.samples {
            let row = vec![
                ExportCell::unsigned(sample.completed_at_ms),
                match sample.measured_at_ms {
                    Some(measured) => ExportCell::unsigned(measured),
                    None => ExportCell::missing(ExportMissing::MISSING_OBSERVATION),
                },
                ExportCell::text(metric.slug()),
                ExportCell::text(unit.code()),
                ExportCell::text(scope.clone()),
                match sample.value {
                    Some(value) if value.is_finite() => ExportCell::real(value),
                    Some(_) => ExportCell::missing(ExportMissing::MISSING_OBSERVATION),
                    None => ExportCell::missing(ExportMissing::MISSING_OBSERVATION),
                },
            ];
            table.push_row(row)?;
        }
    }
    Ok(table)
}

fn optional_unsigned(value: Option<u64>) -> ExportCell {
    match value {
        Some(value) => ExportCell::unsigned(value),
        None => ExportCell::missing(ExportMissing::MISSING_OBSERVATION),
    }
}

fn optional_unsigned_with_reason(value: Option<u64>, missing: ExportMissing) -> ExportCell {
    match value {
        Some(value) => ExportCell::unsigned(value),
        None => ExportCell::missing(missing),
    }
}

fn scalar_missing<T>(observation: &ScalarObservation<T>) -> ExportMissing {
    let Some(failure) = observation.availability().failure() else {
        return ExportMissing::MISSING_OBSERVATION;
    };
    ExportMissing::from_state(DiagnosticEvidenceState::from_failure_kind(failure))
        .unwrap_or(ExportMissing::MISSING_OBSERVATION)
}

fn metadata_missing(availability: ProcessMetadataAvailability) -> ExportMissing {
    let failure = match availability {
        ProcessMetadataAvailability::Partial(failure)
        | ProcessMetadataAvailability::Stale(failure)
        | ProcessMetadataAvailability::Unavailable(failure) => Some(failure),
        ProcessMetadataAvailability::Unknown
        | ProcessMetadataAvailability::Available
        | ProcessMetadataAvailability::Absent => None,
    };
    let Some(failure) = failure else {
        return ExportMissing::MISSING_OBSERVATION;
    };
    match failure {
        ProcessMetadataFailure::Unsupported => ExportMissing::UNSUPPORTED,
        ProcessMetadataFailure::PermissionDenied => ExportMissing::PERMISSION_DENIED,
        ProcessMetadataFailure::ProviderFault => ExportMissing::EXTERNAL_BLOCKED,
        ProcessMetadataFailure::NotFound | ProcessMetadataFailure::PidRace => {
            ExportMissing::MISSING_OBSERVATION
        }
    }
}

const fn startup_source_code(source: StartupSource) -> &'static str {
    match source {
        StartupSource::DesktopEntry => "desktop_entry",
        StartupSource::UserService => "user_service",
        StartupSource::SystemService => "system_service",
        StartupSource::RunLevel => "run_level",
        StartupSource::RegistryEntry => "registry_entry",
        StartupSource::ScheduledTask => "scheduled_task",
        StartupSource::LoginItem => "login_item",
        StartupSource::StartupFolder => "startup_folder",
        StartupSource::Other => "other",
    }
}

const fn startup_scope_code(scope: StartupScope) -> &'static str {
    match scope {
        StartupScope::User => "user",
        StartupScope::System => "system",
        StartupScope::Session => "session",
        StartupScope::Unknown => "unknown",
    }
}

const fn startup_impact_code(impact: StartupImpact) -> &'static str {
    match impact {
        StartupImpact::High => "high",
        StartupImpact::Medium => "medium",
        StartupImpact::Low => "low",
        StartupImpact::None => "none",
    }
}

const fn startup_control_code(policy: StartupControlPolicy) -> &'static str {
    match policy {
        StartupControlPolicy::Direct => "direct",
        StartupControlPolicy::UserOverride => "user_override",
        StartupControlPolicy::Unsupported => "unsupported",
    }
}

const fn history_unit(metric: HistoryMetric) -> ExportUnit {
    match metric {
        HistoryMetric::UptimeSecs => ExportUnit::Seconds,
        HistoryMetric::ProcessCount
        | HistoryMetric::ThreadCount
        | HistoryMetric::ApplicationProcessCount => ExportUnit::Count,
        HistoryMetric::CpuUsagePct
        | HistoryMetric::CpuCoreUsagePct
        | HistoryMetric::MemoryUsedPct
        | HistoryMetric::SwapUsedPct
        | HistoryMetric::StorageActivityPct
        | HistoryMetric::GpuUsagePct
        | HistoryMetric::BatteryCapacityPct
        | HistoryMetric::BatteryHealthPct
        | HistoryMetric::FanPwmPct
        | HistoryMetric::ApplicationCpuUsagePct => ExportUnit::Percent,
        HistoryMetric::CpuTemperatureC
        | HistoryMetric::GpuTemperatureC
        | HistoryMetric::FanTemperatureC => ExportUnit::Celsius,
        HistoryMetric::CpuFrequencyMhz | HistoryMetric::GpuFrequencyMhz => ExportUnit::Megahertz,
        HistoryMetric::CpuPowerW | HistoryMetric::GpuPowerW | HistoryMetric::BatteryPowerW => {
            ExportUnit::Watts
        }
        HistoryMetric::FanRpm => ExportUnit::Rpm,
        HistoryMetric::NetworkRateBps => ExportUnit::BytesPerSecond,
        HistoryMetric::ApplicationMemoryBytes => ExportUnit::Bytes,
    }
}

fn history_scope(key: &crate::core::history::HistorySeriesKey) -> String {
    if let Some(device) = key.device() {
        return format!("device:{}", device.as_str());
    }
    if let Some(core_index) = key.core_index() {
        return format!("core:{core_index}");
    }
    if let Some(application) = key.application() {
        let kind = match application {
            ApplicationHistoryIdentity::VerifiedLauncher(_) => "launcher",
            ApplicationHistoryIdentity::UnverifiedProcessName(_) => "process",
        };
        return format!("application:{kind}:{}", application.value());
    }
    "system".to_owned()
}
