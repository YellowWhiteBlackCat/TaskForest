//! Pure fixture parsers for macOS energy and sensor facts (PLAT-0903).
//!
//! These parsers emulate the read-only sources Activity Monitor and the macOS
//! energy tooling expose (Activity Monitor/top energy table, `ps`-style
//! process identity, `pmset`-style sleep assertions, `powermetrics`-style GPU
//! samples, and `sysctl`-style key/value settings). Every parser consumes a
//! bounded fixture string supplied by the caller; none spawns a command, reads
//! a file, or reads a clock. Malformed, empty, permission-denied, and
//! tool-unavailable sources stay typed and distinct, and missing values never
//! become zero.

use std::collections::BTreeMap;

use taskforest_core::ProcessLiveKey;
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::energy_facts::{
    AppNapFact, EnergyImpactBasis, EnergyImpactFact, EnergyImpactUnit, MAX_ENERGY_PROCESS_ROWS,
    PreventingSleepFact, ProcessEnergyFacts, TwelveHourPowerAggregate, WakeupFact,
    sanitize_process_name,
};

/// Hard byte bound applied to every fixture input.
pub const MAX_ENERGY_FIXTURE_BYTES: usize = 256 * 1024;
/// Hard row bound applied to the process energy table and identity fixtures.
pub const MAX_ENERGY_TABLE_ROWS: usize = MAX_ENERGY_PROCESS_ROWS;
/// Hard row bound applied to one sleep-assertion fixture.
pub const MAX_SLEEP_ASSERTION_ROWS: usize = MAX_ENERGY_TABLE_ROWS;

/// Typed status kind for one fixture source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnergySourceStatusKind {
    /// The fixture was parsed and produced at least one usable row/sample.
    Parsed,
    /// The fixture was empty or contained only comments/headers.
    Empty,
    /// The fixture was present but malformed.
    Malformed,
    /// Reading the source was refused by permissions.
    PermissionDenied,
    /// The source tool/binary is not installed.
    ToolUnavailable,
    /// An external dependency, timeout, or provider fault blocked the source.
    ExternalBlocked,
}

/// Typed status for one fixture source, including bounded-input counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnergySourceStatus {
    /// Typed status kind.
    pub kind: EnergySourceStatusKind,
    /// Rows or samples successfully parsed.
    pub rows_parsed: usize,
    /// Rows skipped as malformed.
    pub rows_skipped: usize,
    /// Rows dropped after the hard row bound.
    pub rows_truncated: usize,
    /// True when the fixture input exceeded [`MAX_ENERGY_FIXTURE_BYTES`].
    pub input_truncated: bool,
}

impl EnergySourceStatus {
    /// Construct a status with no skipped/truncated counters.
    #[must_use]
    pub const fn new(kind: EnergySourceStatusKind, rows_parsed: usize) -> Self {
        Self {
            kind,
            rows_parsed,
            rows_skipped: 0,
            rows_truncated: 0,
            input_truncated: false,
        }
    }

    /// Construct an unavailable status for the supplied kind.
    #[must_use]
    pub const fn unavailable(kind: EnergySourceStatusKind) -> Self {
        Self::new(kind, 0)
    }

    /// Map this source status to the shared evidence-state vocabulary.
    #[must_use]
    pub const fn diagnostic_state(self) -> DiagnosticEvidenceState {
        match self.kind {
            EnergySourceStatusKind::Parsed => {
                if self.rows_parsed > 0 {
                    DiagnosticEvidenceState::Observed
                } else {
                    DiagnosticEvidenceState::MissingObservation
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
}

/// Parsed Activity Monitor/top-style energy table rows.
#[derive(Debug, Clone, PartialEq)]
pub struct EnergyTableParse {
    /// Parsed per-process rows in input order (snapshot construction sorts).
    pub rows: Vec<ProcessEnergyFacts>,
    /// Typed parser status and bounds counters.
    pub status: EnergySourceStatus,
}

/// Parsed `ps`-style process identity fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PsIdentityParse {
    /// PID -> provider start token map.
    pub identities: BTreeMap<u32, u64>,
    /// Typed parser status and bounds counters.
    pub status: EnergySourceStatus,
}

/// Parsed `pmset`-style sleep assertion fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SleepAssertionParse {
    /// Exact process identity -> Preventing Sleep boolean.
    pub assertions: BTreeMap<ProcessLiveKey, bool>,
    /// Typed parser status and bounds counters.
    pub status: EnergySourceStatus,
}

pub(super) fn bounded_text(fixture: &str, max_bytes: usize) -> (&str, bool) {
    if fixture.len() <= max_bytes {
        return (fixture, false);
    }
    let mut end = max_bytes;
    while end > 0 && !fixture.is_char_boundary(end) {
        end -= 1;
    }
    (&fixture[..end], true)
}

pub(super) fn split_fields(line: &str) -> Vec<&str> {
    if line.contains('|') {
        line.split('|').map(str::trim).collect()
    } else {
        line.split_whitespace().collect()
    }
}

pub(super) fn normalize_column(raw: &str) -> String {
    raw.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

pub(super) fn normalize_token(raw: &str) -> String {
    raw.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

fn column_index(header: &[String], aliases: &[&str]) -> Option<usize> {
    header
        .iter()
        .position(|column| aliases.iter().any(|alias| column == alias))
}

pub(super) fn parse_u32(raw: &str) -> Option<u32> {
    let value = raw.trim().parse::<u32>().ok()?;
    (value > 0).then_some(value)
}

pub(super) fn parse_u64(raw: &str) -> Option<u64> {
    let value = raw.trim().parse::<u64>().ok()?;
    (value > 0).then_some(value)
}

pub(super) fn parse_nonnegative_f32(raw: &str) -> Option<f32> {
    let value = raw.trim().parse::<f32>().ok()?;
    (value.is_finite() && value >= 0.0).then_some(value)
}

fn parse_bool_token(raw: &str) -> Option<bool> {
    match normalize_token(raw).as_str() {
        "true" | "yes" | "1" => Some(true),
        "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

fn parse_app_nap(raw: &str) -> AppNapFact {
    match normalize_token(raw).as_str() {
        "active" | "no" | "false" | "0" => AppNapFact::active(),
        "appnap" | "yes" | "true" | "1" => AppNapFact::app_nap(),
        "unsupported" => AppNapFact::unsupported(),
        _ => AppNapFact::unknown(),
    }
}

fn parse_energy_impact(score_raw: &str, unit_raw: &str, observed_at_ms: u64) -> EnergyImpactFact {
    let unit = match normalize_token(unit_raw).as_str() {
        "score" | "composite" | "compositeindex" | "index" => EnergyImpactUnit::CompositeScore,
        "w" | "watt" | "watts" => EnergyImpactUnit::Watt,
        _ => EnergyImpactUnit::Unspecified,
    };
    match parse_nonnegative_f32(score_raw) {
        Some(score) => EnergyImpactFact::observed(
            score,
            unit,
            EnergyImpactBasis::ActivityMonitorTable,
            observed_at_ms,
        ),
        None => EnergyImpactFact::unavailable(DiagnosticEvidenceState::MissingObservation, unit),
    }
}

pub(super) fn field<'a>(fields: &'a [&'a str], index: Option<usize>) -> &'a str {
    index
        .and_then(|index| fields.get(index).copied())
        .unwrap_or("")
}

/// Parse a bounded Activity Monitor/top-style energy table fixture.
///
/// The header is pipe-delimited (or whitespace-delimited for simple rows) and
/// must include `pid`, `name`, `energy_impact`, `energy_unit`,
/// `wakeups_per_second`, `wakeup_count`, `app_nap`, and `preventing_sleep`;
/// `start_token` is optional and falls back to `identities` keyed by PID. A
/// `-` cell is an explicit missing observation, never zero.
#[must_use]
pub fn parse_energy_table_fixture(
    fixture: &str,
    observed_at_ms: u64,
    identities: &BTreeMap<u32, u64>,
) -> EnergyTableParse {
    let (text, input_truncated) = bounded_text(fixture, MAX_ENERGY_FIXTURE_BYTES);
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let Some(header_line) = lines.next() else {
        let mut status = EnergySourceStatus::unavailable(EnergySourceStatusKind::Empty);
        status.input_truncated = input_truncated;
        return EnergyTableParse {
            rows: Vec::new(),
            status,
        };
    };
    let header = split_fields(header_line)
        .iter()
        .map(|column| normalize_column(column))
        .collect::<Vec<_>>();
    let pid_idx = column_index(&header, &["pid"]);
    let name_idx = column_index(&header, &["name", "process", "processname", "command"]);
    let impact_idx = column_index(&header, &["energyimpact"]);
    let unit_idx = column_index(&header, &["energyunit", "unit"]);
    let rate_idx = column_index(&header, &["wakeupspersecond", "wakeuprate"]);
    let count_idx = column_index(&header, &["wakeupcount", "wakeups"]);
    let nap_idx = column_index(&header, &["appnap"]);
    let sleep_idx = column_index(&header, &["preventingsleep"]);
    let token_idx = column_index(&header, &["starttoken"]);
    let missing_column = pid_idx.is_none()
        || name_idx.is_none()
        || impact_idx.is_none()
        || unit_idx.is_none()
        || rate_idx.is_none()
        || count_idx.is_none()
        || nap_idx.is_none()
        || sleep_idx.is_none();
    if missing_column {
        let mut status = EnergySourceStatus::unavailable(EnergySourceStatusKind::Malformed);
        status.input_truncated = input_truncated;
        return EnergyTableParse {
            rows: Vec::new(),
            status,
        };
    }

    let mut rows = Vec::new();
    let mut data_rows = 0usize;
    let mut rows_skipped = 0usize;
    let mut identity_skips = 0usize;
    let mut rows_truncated = 0usize;
    for line in lines {
        if data_rows >= MAX_ENERGY_TABLE_ROWS {
            rows_truncated += 1;
            continue;
        }
        data_rows += 1;
        let fields = split_fields(line);
        let Some(pid) = parse_u32(field(&fields, pid_idx)) else {
            rows_skipped += 1;
            continue;
        };
        let token = token_idx
            .and_then(|index| parse_u64(field(&fields, Some(index))))
            .or_else(|| identities.get(&pid).copied());
        let Some(identity) = token.and_then(|token| ProcessLiveKey::new(pid, token)) else {
            rows_skipped += 1;
            identity_skips += 1;
            continue;
        };
        let name = sanitize_process_name(field(&fields, name_idx));
        let energy_impact = parse_energy_impact(
            field(&fields, impact_idx),
            field(&fields, unit_idx),
            observed_at_ms,
        );
        let rate = parse_nonnegative_f32(field(&fields, rate_idx));
        let count = field(&fields, count_idx).trim().parse::<u64>().ok();
        let wakeups = WakeupFact::observed(rate, count, observed_at_ms);
        let app_nap = parse_app_nap(field(&fields, nap_idx));
        let preventing_sleep = match parse_bool_token(field(&fields, sleep_idx)) {
            Some(value) => PreventingSleepFact::observed(value),
            None => PreventingSleepFact::unavailable(DiagnosticEvidenceState::MissingObservation),
        };
        rows.push(ProcessEnergyFacts {
            identity,
            name,
            observed_at_ms,
            energy_impact,
            wakeups,
            twelve_hour_power: TwelveHourPowerAggregate::unavailable(
                DiagnosticEvidenceState::MissingObservation,
            ),
            app_nap,
            preventing_sleep,
        });
    }
    let kind = if !rows.is_empty() {
        EnergySourceStatusKind::Parsed
    } else if data_rows == 0 {
        EnergySourceStatusKind::Empty
    } else if identity_skips > 0 && identity_skips == rows_skipped {
        // Header was valid but identities were missing; the caller's identity
        // source status supplies the typed reason instead of calling this
        // fixture malformed.
        EnergySourceStatusKind::Parsed
    } else {
        EnergySourceStatusKind::Malformed
    };
    EnergyTableParse {
        status: EnergySourceStatus {
            kind,
            rows_parsed: rows.len(),
            rows_skipped,
            rows_truncated,
            input_truncated,
        },
        rows,
    }
}

/// Parse a bounded `ps`-style process identity fixture (`pid | start_token` or
/// whitespace-separated tokens; an optional `pid ...` header is skipped).
#[must_use]
pub fn parse_ps_identity_fixture(fixture: &str) -> PsIdentityParse {
    let (text, input_truncated) = bounded_text(fixture, MAX_ENERGY_FIXTURE_BYTES);
    let mut identities = BTreeMap::new();
    let mut data_rows = 0usize;
    let mut rows_skipped = 0usize;
    let mut rows_truncated = 0usize;
    for line in text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let fields = split_fields(line);
        if fields
            .first()
            .is_some_and(|first| normalize_column(first) == "pid")
        {
            continue;
        }
        if data_rows >= MAX_ENERGY_TABLE_ROWS {
            rows_truncated += 1;
            continue;
        }
        data_rows += 1;
        let Some(pid) = fields.first().and_then(|raw| parse_u32(raw)) else {
            rows_skipped += 1;
            continue;
        };
        let Some(token) = fields.get(1).and_then(|raw| parse_u64(raw)) else {
            rows_skipped += 1;
            continue;
        };
        identities.entry(pid).or_insert(token);
    }
    let kind = if identities.is_empty() {
        if data_rows == 0 {
            EnergySourceStatusKind::Empty
        } else {
            EnergySourceStatusKind::Malformed
        }
    } else {
        EnergySourceStatusKind::Parsed
    };
    PsIdentityParse {
        status: EnergySourceStatus {
            kind,
            rows_parsed: identities.len(),
            rows_skipped,
            rows_truncated,
            input_truncated,
        },
        identities,
    }
}

/// Parse a bounded `pmset`-style sleep assertion fixture.
///
/// Each assertion line is whitespace-separated `key=value` pairs with `pid`,
/// `start_token`, and `preventing_sleep` (for example
/// `pid=101 start_token=778899 preventing_sleep=true`). An `Assertion status:`
/// header is skipped.
#[must_use]
pub fn parse_pmset_assertions_fixture(fixture: &str) -> SleepAssertionParse {
    let (text, input_truncated) = bounded_text(fixture, MAX_ENERGY_FIXTURE_BYTES);
    let mut assertions = BTreeMap::new();
    let mut data_rows = 0usize;
    let mut rows_parsed = 0usize;
    let mut rows_skipped = 0usize;
    let mut rows_truncated = 0usize;
    for line in text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        if normalize_column(line) == "assertionstatus" {
            continue;
        }
        if data_rows >= MAX_SLEEP_ASSERTION_ROWS {
            rows_truncated += 1;
            continue;
        }
        data_rows += 1;
        let mut pid = None;
        let mut token = None;
        let mut preventing_sleep = None;
        for part in line.split_whitespace() {
            let Some((key, value)) = part.split_once('=') else {
                continue;
            };
            match normalize_column(key).as_str() {
                "pid" => pid = parse_u32(value),
                "starttoken" => token = parse_u64(value),
                "preventingsleep" => preventing_sleep = parse_bool_token(value),
                _ => {}
            }
        }
        let (Some(pid), Some(token), Some(preventing_sleep)) = (pid, token, preventing_sleep)
        else {
            rows_skipped += 1;
            continue;
        };
        let Some(identity) = ProcessLiveKey::new(pid, token) else {
            rows_skipped += 1;
            continue;
        };
        rows_parsed += 1;
        assertions.insert(identity, preventing_sleep);
    }
    let kind = if assertions.is_empty() {
        if data_rows == 0 {
            EnergySourceStatusKind::Empty
        } else {
            EnergySourceStatusKind::Malformed
        }
    } else {
        EnergySourceStatusKind::Parsed
    };
    SleepAssertionParse {
        status: EnergySourceStatus {
            kind,
            rows_parsed,
            rows_skipped,
            rows_truncated,
            input_truncated,
        },
        assertions,
    }
}
