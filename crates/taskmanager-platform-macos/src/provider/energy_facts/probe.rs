//! Injectable probe seam for macOS energy and sensor facts (PLAT-0903).
//!
//! The seam carries typed fixture outcomes for each read-only source instead
//! of spawning a command or reading a file. Tests inject deterministic fixture
//! strings or typed failures; production composition would fill the same seam
//! from the approved read-only helper boundary (ADR-019). The assembly is pure:
//! it binds process rows to exact identities, attaches gap-aware power
//! aggregates, GPU history, sleep assertions, and cache facts, and preserves
//! distinct permission-denied, tool-unavailable, external-blocked, empty, and
//! malformed statuses.

use std::collections::BTreeMap;

use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::energy_facts::{
    CacheActivityFacts, EnergyFactsSnapshot, EnergyPlatform, GpuHistorySeries, PreventingSleepFact,
    TwelveHourPowerAggregate,
};

use super::cache::parse_cache_activity_fixture;
use super::history::{GpuHistoryParse, parse_power_history_fixture, parse_powermetrics_fixture};
use super::parsers::{
    EnergySourceStatus, EnergySourceStatusKind, parse_energy_table_fixture,
    parse_pmset_assertions_fixture, parse_ps_identity_fixture,
};

/// Injectable outcome for one read-only fixture source.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum EnergyProbeFixture {
    /// A bounded fixture string supplied by the caller.
    Text(String),
    /// The source refused access due to permissions.
    PermissionDenied,
    /// The source tool/binary is not installed.
    #[default]
    ToolUnavailable,
    /// An external dependency, timeout, or provider fault blocked the source.
    ExternalBlocked,
}

impl EnergyProbeFixture {
    /// Typed status for a failure outcome; `Text` is never a failure source.
    fn failure_status(&self) -> EnergySourceStatus {
        match self {
            Self::Text(_) => EnergySourceStatus::unavailable(EnergySourceStatusKind::Malformed),
            Self::PermissionDenied => {
                EnergySourceStatus::unavailable(EnergySourceStatusKind::PermissionDenied)
            }
            Self::ToolUnavailable => {
                EnergySourceStatus::unavailable(EnergySourceStatusKind::ToolUnavailable)
            }
            Self::ExternalBlocked => {
                EnergySourceStatus::unavailable(EnergySourceStatusKind::ExternalBlocked)
            }
        }
    }
}

/// Injectable probe seam with one fixture outcome per read-only source.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MacEnergyProbeSeam {
    /// Activity Monitor/top-style process energy table.
    pub process_table: EnergyProbeFixture,
    /// `ps`-style process identity fixture (PID -> start token fallback).
    pub process_identity: EnergyProbeFixture,
    /// Per-process power history fixture for 12-hour aggregation.
    pub power_history: EnergyProbeFixture,
    /// `powermetrics`-style GPU history fixture.
    pub gpu_history: EnergyProbeFixture,
    /// `pmset`-style sleep assertion fixture.
    pub sleep_assertions: EnergyProbeFixture,
    /// `sysctl`-style Cache / Content Caching fixture.
    pub system_settings: EnergyProbeFixture,
}

/// Typed result of one macOS energy probe pass.
#[derive(Debug, Clone, PartialEq)]
pub struct MacEnergyProbeResult {
    /// Normalized, bounded energy facts snapshot.
    pub snapshot: EnergyFactsSnapshot,
    /// Typed status of the process energy table source.
    pub process_table: EnergySourceStatus,
    /// Typed status of the process identity source.
    pub process_identity: EnergySourceStatus,
    /// Typed status of the power history source.
    pub power_history: EnergySourceStatus,
    /// Typed status of the GPU history source.
    pub gpu_history: EnergySourceStatus,
    /// Typed status of the sleep assertion source.
    pub sleep_assertions: EnergySourceStatus,
    /// Typed status of the system Cache / Content Caching source.
    pub system_settings: EnergySourceStatus,
}

fn failure_state(status: EnergySourceStatus) -> DiagnosticEvidenceState {
    status.diagnostic_state()
}

fn derive_process_state(
    table: EnergySourceStatus,
    identity: EnergySourceStatus,
) -> DiagnosticEvidenceState {
    match table.kind {
        EnergySourceStatusKind::Parsed => {
            if table.rows_parsed > 0 {
                DiagnosticEvidenceState::Observed
            } else {
                match identity.kind {
                    EnergySourceStatusKind::PermissionDenied => {
                        DiagnosticEvidenceState::PermissionDenied
                    }
                    EnergySourceStatusKind::ToolUnavailable
                    | EnergySourceStatusKind::ExternalBlocked => {
                        DiagnosticEvidenceState::ExternalBlocked
                    }
                    _ => DiagnosticEvidenceState::MissingObservation,
                }
            }
        }
        EnergySourceStatusKind::Empty | EnergySourceStatusKind::Malformed => {
            DiagnosticEvidenceState::MissingObservation
        }
        EnergySourceStatusKind::PermissionDenied => DiagnosticEvidenceState::PermissionDenied,
        EnergySourceStatusKind::ToolUnavailable | EnergySourceStatusKind::ExternalBlocked => {
            DiagnosticEvidenceState::ExternalBlocked
        }
    }
}

/// Probe the injected fixture seam and assemble a normalized snapshot.
///
/// `observed_at_ms` is both the observation timestamp and the end of the
/// 12-hour power aggregation window; core never reads a clock.
#[must_use]
pub fn probe_mac_energy_facts(
    seam: &MacEnergyProbeSeam,
    observed_at_ms: u64,
) -> MacEnergyProbeResult {
    let (identities, identity_status) = match &seam.process_identity {
        EnergyProbeFixture::Text(text) => {
            let parse = parse_ps_identity_fixture(text);
            (parse.identities, parse.status)
        }
        failure => (BTreeMap::new(), failure.failure_status()),
    };
    let (mut rows, table_status) = match &seam.process_table {
        EnergyProbeFixture::Text(text) => {
            let parse = parse_energy_table_fixture(text, observed_at_ms, &identities);
            (parse.rows, parse.status)
        }
        failure => (Vec::new(), failure.failure_status()),
    };
    let (aggregates, history_status) = match &seam.power_history {
        EnergyProbeFixture::Text(text) => {
            let parse = parse_power_history_fixture(text, observed_at_ms);
            (parse.aggregates, parse.status)
        }
        failure => (BTreeMap::new(), failure.failure_status()),
    };
    let history_fallback = if history_status.kind == EnergySourceStatusKind::Parsed {
        DiagnosticEvidenceState::MissingObservation
    } else {
        history_status.diagnostic_state()
    };
    for row in &mut rows {
        row.twelve_hour_power = match aggregates.get(&row.identity) {
            Some(aggregate) => aggregate.clone(),
            None => TwelveHourPowerAggregate::unavailable(history_fallback),
        };
    }

    let (assertions, sleep_status) = match &seam.sleep_assertions {
        EnergyProbeFixture::Text(text) => {
            let parse = parse_pmset_assertions_fixture(text);
            (parse.assertions, parse.status)
        }
        failure => (BTreeMap::new(), failure.failure_status()),
    };
    for row in &mut rows {
        if let Some(preventing_sleep) = assertions.get(&row.identity) {
            row.preventing_sleep = PreventingSleepFact::observed(*preventing_sleep);
        }
    }

    let (gpu_history, gpu_status) = match &seam.gpu_history {
        EnergyProbeFixture::Text(text) => {
            let GpuHistoryParse { series, status } = parse_powermetrics_fixture(text);
            (series, status)
        }
        failure => {
            let status = failure.failure_status();
            (GpuHistorySeries::unavailable(failure_state(status)), status)
        }
    };

    let (cache, cache_status) = match &seam.system_settings {
        EnergyProbeFixture::Text(text) => {
            let parse = parse_cache_activity_fixture(text, observed_at_ms);
            (parse.facts, parse.status)
        }
        failure => {
            let status = failure.failure_status();
            (
                CacheActivityFacts::unavailable(failure_state(status)),
                status,
            )
        }
    };

    let process_state = derive_process_state(table_status, identity_status);
    let snapshot = EnergyFactsSnapshot::bounded(
        EnergyPlatform::MacOs,
        observed_at_ms,
        process_state,
        rows,
        gpu_history,
        cache,
    );
    MacEnergyProbeResult {
        snapshot,
        process_table: table_status,
        process_identity: identity_status,
        power_history: history_status,
        gpu_history: gpu_status,
        sleep_assertions: sleep_status,
        system_settings: cache_status,
    }
}
