//! Power-history and GPU-history fixture parsers (PLAT-0903).
//!
//! Pure, bounded parsers for per-process 12-hour power history samples and
//! powermetrics-style GPU utilization blocks. They never spawn a command,
//! read a file, or read a clock; explicit gaps stay gaps and insufficient
//! history stays typed missing observation.

use std::collections::BTreeMap;

use taskforest_core::ProcessLiveKey;
use taskforest_core::core::energy_facts::{
    EnergyPowerSample, GpuHistorySample, GpuHistorySeries, MAX_GPU_HISTORY_SAMPLES,
    TwelveHourPowerAggregate, aggregate_twelve_hour_power,
};

use super::parsers::{
    EnergySourceStatus, EnergySourceStatusKind, MAX_ENERGY_FIXTURE_BYTES, bounded_text, field,
    normalize_column, normalize_token, parse_nonnegative_f32, parse_u32, parse_u64, split_fields,
};

/// Hard row bound applied to one power-history fixture.
pub const MAX_POWER_HISTORY_ROWS: usize = 4_096;
/// Hard sample bound applied to one powermetrics GPU fixture.
pub const MAX_GPU_HISTORY_ROWS: usize = MAX_GPU_HISTORY_SAMPLES * 2;

/// Parsed power-history fixture grouped into per-process aggregates.
#[derive(Debug, Clone, PartialEq)]
pub struct PowerHistoryParse {
    /// Exact process identity -> 12-hour power aggregate.
    pub aggregates: BTreeMap<ProcessLiveKey, TwelveHourPowerAggregate>,
    /// Typed parser status and bounds counters.
    pub status: EnergySourceStatus,
}

/// Parsed powermetrics-style GPU history fixture.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuHistoryParse {
    /// Bounded gap-aware GPU history series.
    pub series: GpuHistorySeries,
    /// Typed parser status and bounds counters.
    pub status: EnergySourceStatus,
}

/// Parse a bounded power-history fixture with rows
/// `pid | start_token | measured_at_ms | power_w` (whitespace or `|`).
///
/// `-`, `gap`, `none`, or an empty cell is an explicit gap sample. Samples are
/// grouped by exact process identity and aggregated over the 12-hour window
/// ending at `window_end_ms`.
#[must_use]
pub fn parse_power_history_fixture(fixture: &str, window_end_ms: u64) -> PowerHistoryParse {
    let (text, input_truncated) = bounded_text(fixture, MAX_ENERGY_FIXTURE_BYTES);
    let mut samples = BTreeMap::<ProcessLiveKey, Vec<EnergyPowerSample>>::new();
    let mut data_rows = 0usize;
    let mut rows_parsed = 0usize;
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
        if data_rows >= MAX_POWER_HISTORY_ROWS {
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
        let Some(measured_at_ms) = fields.get(2).and_then(|raw| raw.trim().parse::<u64>().ok())
        else {
            rows_skipped += 1;
            continue;
        };
        let Some(identity) = ProcessLiveKey::new(pid, token) else {
            rows_skipped += 1;
            continue;
        };
        let raw_power = field(&fields, Some(3));
        let power_w = match normalize_token(raw_power).as_str() {
            "" | "gap" | "none" => None,
            _ => match parse_nonnegative_f32(raw_power) {
                Some(value) => Some(value),
                None => {
                    rows_skipped += 1;
                    continue;
                }
            },
        };
        rows_parsed += 1;
        samples
            .entry(identity)
            .or_default()
            .push(EnergyPowerSample {
                measured_at_ms,
                power_w,
            });
    }
    let aggregates = samples
        .into_iter()
        .map(|(identity, samples)| {
            (
                identity,
                aggregate_twelve_hour_power(&samples, window_end_ms),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let kind = if aggregates.is_empty() {
        if data_rows == 0 {
            EnergySourceStatusKind::Empty
        } else {
            EnergySourceStatusKind::Malformed
        }
    } else {
        EnergySourceStatusKind::Parsed
    };
    PowerHistoryParse {
        status: EnergySourceStatus {
            kind,
            rows_parsed,
            rows_skipped,
            rows_truncated,
            input_truncated,
        },
        aggregates,
    }
}

/// Parse a bounded powermetrics-style GPU history fixture.
///
/// Sample blocks use `timestamp_ms: <ms>` and `gpu_utilization_pct: <pct>`
/// lines; `-`, `gap`, or an empty value is an explicit gap. Other
/// powermetrics keys and `***` sample banners are ignored.
#[must_use]
pub fn parse_powermetrics_fixture(fixture: &str) -> GpuHistoryParse {
    let (text, input_truncated) = bounded_text(fixture, MAX_ENERGY_FIXTURE_BYTES);
    let mut samples = Vec::new();
    let mut current_timestamp: Option<u64> = None;
    let mut saw_content = false;
    let mut rows_skipped = 0usize;
    let mut rows_truncated = 0usize;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line.starts_with("***") {
            continue;
        }
        saw_content = true;
        let Some((key, value)) = line.split_once(':') else {
            rows_skipped += 1;
            continue;
        };
        let key = normalize_column(key);
        let value = value.trim();
        if key == "timestampms" {
            match value.parse::<u64>().ok() {
                Some(timestamp) => current_timestamp = Some(timestamp),
                None => {
                    current_timestamp = None;
                    rows_skipped += 1;
                }
            }
            continue;
        }
        if key == "gpuutilizationpct" || key == "gpuutilization" {
            if samples.len() >= MAX_GPU_HISTORY_ROWS {
                rows_truncated += 1;
                continue;
            }
            let Some(timestamp) = current_timestamp else {
                rows_skipped += 1;
                continue;
            };
            let normalized = normalize_token(value);
            let utilization_pct = if value == "-" || matches!(normalized.as_str(), "" | "gap") {
                None
            } else {
                match parse_nonnegative_f32(value) {
                    Some(value) => Some(value),
                    None => {
                        rows_skipped += 1;
                        continue;
                    }
                }
            };
            samples.push(GpuHistorySample::new(timestamp, utilization_pct));
        }
    }
    let kind = if !samples.is_empty() {
        EnergySourceStatusKind::Parsed
    } else if !saw_content {
        EnergySourceStatusKind::Empty
    } else {
        EnergySourceStatusKind::Malformed
    };
    let rows_parsed = samples.len();
    GpuHistoryParse {
        series: GpuHistorySeries::from_samples(samples),
        status: EnergySourceStatus {
            kind,
            rows_parsed,
            rows_skipped,
            rows_truncated,
            input_truncated,
        },
    }
}
