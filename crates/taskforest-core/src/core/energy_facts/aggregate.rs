//! Gap-aware 12-hour power aggregation.
//!
//! Activity Monitor's `12 hr Power` column is an average over a 12-hour
//! history window. This module owns the pure aggregate: it requires a real
//! history window with enough observed samples and span, treats explicit gaps
//! (`power_w: None`) as gaps rather than zero, bounds the retained sample list,
//! and returns a typed missing observation with an explicit insufficiency
//! reason when history is insufficient.

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::metrics::ScalarObservation;

use super::model::{normalize_unavailable_state, unavailable_scalar};

/// Width of the 12-hour power aggregation window.
pub const TWELVE_HOUR_POWER_WINDOW_MS: u64 = 12 * 60 * 60 * 1_000;

/// Minimum number of observed (non-gap) samples required for an aggregate.
pub const TWELVE_HOUR_POWER_MIN_OBSERVED_SAMPLES: usize = 2;

/// Minimum observed time span required for an aggregate (half the window).
pub const TWELVE_HOUR_POWER_MIN_SPAN_MS: u64 = 6 * 60 * 60 * 1_000;

/// Hard ceiling on samples retained per 12-hour aggregate.
pub const MAX_TWELVE_HOUR_POWER_SAMPLES: usize = 1_024;

/// One power-history sample; `power_w: None` is an explicit gap.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnergyPowerSample {
    /// Measurement timestamp in milliseconds.
    pub measured_at_ms: u64,
    /// Observed power in watts, or `None` for an explicit gap.
    pub power_w: Option<f32>,
}

/// Why a 12-hour power aggregate is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TwelveHourPowerInsufficiency {
    /// No samples fell inside the 12-hour window.
    NoSamples,
    /// Samples existed but every value was a gap or invalid.
    NoObservedValues,
    /// Fewer than [`TWELVE_HOUR_POWER_MIN_OBSERVED_SAMPLES`] values observed.
    TooFewSamples,
    /// Observed samples did not span [`TWELVE_HOUR_POWER_MIN_SPAN_MS`].
    SpanTooShort,
}

/// Gap-aware 12-hour power aggregate with typed availability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TwelveHourPowerAggregate {
    /// Typed availability for the aggregate.
    pub state: DiagnosticEvidenceState,
    /// Inclusive window start timestamp.
    pub window_start_ms: u64,
    /// Inclusive window end timestamp.
    pub window_end_ms: u64,
    /// Average observed power in watts, unavailable when history is
    /// insufficient or the source is unavailable.
    pub average_power_w: ScalarObservation<f32>,
    /// Observed (non-gap) sample count retained in the window.
    pub observed_samples: usize,
    /// Explicit gap sample count retained in the window.
    pub gap_samples: usize,
    /// Samples ignored because they fell outside the window.
    pub out_of_window_samples: usize,
    /// In-window samples dropped by the hard sample bound (oldest dropped).
    pub truncated_samples: usize,
    /// Time span between the earliest and latest observed sample.
    pub observed_span_ms: u64,
    /// Explicit insufficiency reason when history was not sufficient.
    pub insufficiency: Option<TwelveHourPowerInsufficiency>,
}

impl Default for TwelveHourPowerAggregate {
    fn default() -> Self {
        Self::unavailable(DiagnosticEvidenceState::MissingObservation)
    }
}

impl TwelveHourPowerAggregate {
    /// A typed-unavailable aggregate with no fabricated average.
    #[must_use]
    pub fn unavailable(state: DiagnosticEvidenceState) -> Self {
        let state = normalize_unavailable_state(state);
        Self {
            state,
            window_start_ms: 0,
            window_end_ms: 0,
            average_power_w: unavailable_scalar(state),
            observed_samples: 0,
            gap_samples: 0,
            out_of_window_samples: 0,
            truncated_samples: 0,
            observed_span_ms: 0,
            insufficiency: None,
        }
    }

    /// Aggregate power over the 12 hours ending at `window_end_ms`.
    ///
    /// Gaps never enter the mean, invalid (non-finite or negative) values are
    /// treated as gaps, and an insufficient history window yields a typed
    /// `MissingObservation` with an explicit insufficiency reason.
    #[must_use]
    pub fn aggregate(samples: &[EnergyPowerSample], window_end_ms: u64) -> Self {
        let window_start_ms = window_end_ms.saturating_sub(TWELVE_HOUR_POWER_WINDOW_MS);
        let mut in_window = samples
            .iter()
            .copied()
            .filter(|sample| {
                sample.measured_at_ms >= window_start_ms && sample.measured_at_ms <= window_end_ms
            })
            .collect::<Vec<_>>();
        let out_of_window_samples = samples.len().saturating_sub(in_window.len());
        in_window.sort_by_key(|sample| sample.measured_at_ms);
        let excess = in_window
            .len()
            .saturating_sub(MAX_TWELVE_HOUR_POWER_SAMPLES);
        if excess > 0 {
            in_window.drain(..excess);
        }

        let mut observed_values = Vec::new();
        let mut earliest_observed: Option<u64> = None;
        let mut latest_observed: Option<u64> = None;
        let mut gap_samples = 0usize;
        for sample in &in_window {
            let value = sample
                .power_w
                .filter(|value| value.is_finite() && *value >= 0.0);
            match value {
                Some(value) => {
                    observed_values.push(value);
                    earliest_observed =
                        Some(earliest_observed.map_or(sample.measured_at_ms, |earliest| {
                            earliest.min(sample.measured_at_ms)
                        }));
                    latest_observed =
                        Some(latest_observed.map_or(sample.measured_at_ms, |latest| {
                            latest.max(sample.measured_at_ms)
                        }));
                }
                None => gap_samples += 1,
            }
        }

        let observed_samples = observed_values.len();
        let observed_span_ms = match (earliest_observed, latest_observed) {
            (Some(earliest), Some(latest)) => latest.saturating_sub(earliest),
            _ => 0,
        };
        let insufficiency = if in_window.is_empty() {
            Some(TwelveHourPowerInsufficiency::NoSamples)
        } else if observed_samples == 0 {
            Some(TwelveHourPowerInsufficiency::NoObservedValues)
        } else if observed_samples < TWELVE_HOUR_POWER_MIN_OBSERVED_SAMPLES {
            Some(TwelveHourPowerInsufficiency::TooFewSamples)
        } else if observed_span_ms < TWELVE_HOUR_POWER_MIN_SPAN_MS {
            Some(TwelveHourPowerInsufficiency::SpanTooShort)
        } else {
            None
        };

        let (state, average_power_w) = if insufficiency.is_some() {
            (
                DiagnosticEvidenceState::MissingObservation,
                unavailable_scalar(DiagnosticEvidenceState::MissingObservation),
            )
        } else {
            let sum: f64 = observed_values.iter().map(|value| f64::from(*value)).sum();
            let mean = sum / observed_samples as f64;
            let mean = mean as f32;
            if mean.is_finite() {
                let observed_at_ms = latest_observed.unwrap_or(window_end_ms);
                (
                    DiagnosticEvidenceState::Observed,
                    ScalarObservation::available(mean, observed_at_ms),
                )
            } else {
                (
                    DiagnosticEvidenceState::MissingObservation,
                    unavailable_scalar(DiagnosticEvidenceState::MissingObservation),
                )
            }
        };

        Self {
            state,
            window_start_ms,
            window_end_ms,
            average_power_w,
            observed_samples,
            gap_samples,
            out_of_window_samples,
            truncated_samples: excess,
            observed_span_ms,
            insufficiency,
        }
    }

    /// Current average power only when the aggregate is observed.
    #[must_use]
    pub fn current_average_power_w(&self) -> Option<f32> {
        self.average_power_w.current_value().copied()
    }
}

/// Pure 12-hour power aggregate over a bounded, gap-aware sample list.
#[must_use]
pub fn aggregate_twelve_hour_power(
    samples: &[EnergyPowerSample],
    window_end_ms: u64,
) -> TwelveHourPowerAggregate {
    TwelveHourPowerAggregate::aggregate(samples, window_end_ms)
}
