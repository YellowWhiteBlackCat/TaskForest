//! One bounded gap projection for persisted system and application series.

use std::sync::Arc;

use taskforest_core::core::history::HistoricalSample;

use crate::MAX_HISTORY_REPLAY_POINTS;
use crate::history_decimation::gap_preserving_envelope_positions;

/// Cadence from every neighboring pair in an accepted window. Selecting the
/// lower median avoids treating the one long pause in a short trace as its
/// normal interval. The absolute bound still breaks a two-point outage.
fn break_after_ms(times: impl Iterator<Item = u64>) -> u64 {
    let mut previous = None;
    let mut intervals: Vec<_> = times
        .filter_map(|current| {
            let prior = previous.replace(current)?;
            current.checked_sub(prior).filter(|interval| *interval > 0)
        })
        .collect();
    let nominal = if intervals.is_empty() {
        u64::MAX
    } else {
        let middle = (intervals.len() - 1) / 2;
        *intervals.select_nth_unstable(middle).1
    };
    let absolute = u64::try_from(crate::MAX_TELEMETRY_INTERVAL.as_millis()).unwrap_or(u64::MAX);
    nominal.min(absolute).saturating_mul(3)
}

fn needs_break(prior: u64, current: u64, break_after: u64) -> bool {
    current <= prior || current.saturating_sub(prior) > break_after
}

/// Publish the bounded curve and its paired completion stamps. Find
/// discontinuities before dropping any samples; the preview cannot recover
/// collection cadence from the positions selected by its peak envelope.
pub(crate) fn published_samples(raw: &[HistoricalSample]) -> (Arc<[f32]>, Arc<[u64]>) {
    let value = |sample: &HistoricalSample| sample.value.map_or(f32::NAN, |n| n as f32);
    if raw.len() <= MAX_HISTORY_REPLAY_POINTS {
        return (
            raw.iter().map(value).collect(),
            raw.iter().map(|sample| sample.completed_at_ms).collect(),
        );
    }

    let break_after = break_after_ms(raw.iter().map(|sample| sample.completed_at_ms));
    let mut values = Vec::with_capacity(raw.len());
    let mut times = Vec::with_capacity(raw.len());
    let mut previous: Option<(u64, f32)> = None;
    for point in raw {
        let at = point.completed_at_ms;
        let measured = value(point);
        if let Some((prior, prior_value)) = previous
            && prior_value.is_finite()
            && measured.is_finite()
            && needs_break(prior, at, break_after)
        {
            // An ink break only. Pair it with a real boundary completion;
            // there was no observation at an invented intermediate instant.
            values.push(f32::NAN);
            times.push(prior);
        }
        values.push(measured);
        times.push(at);
        previous = Some((at, measured));
    }

    let (values, times): (Vec<_>, Vec<_>) =
        gap_preserving_envelope_positions(&values, MAX_HISTORY_REPLAY_POINTS)
            .into_iter()
            .filter_map(|index| Some((*values.get(index)?, *times.get(index)?)))
            .unzip();
    (values.into(), times.into())
}

/// Project a curve and its paired completion times through the same bounded
/// gap-aware envelope. An inserted break marker carries its preceding real
/// completion, never an invented timestamp.
pub(crate) fn gap_aware_timeline(
    samples: &Arc<[f32]>,
    sample_times_ms: &[u64],
    observed: usize,
    gaps: usize,
) -> (Arc<[f32]>, Arc<[u64]>) {
    if samples.len() < 2
        || samples.len() != sample_times_ms.len()
        // A published coarse envelope already encodes raw-world gaps.
        // Re-estimating cadence from its arbitrarily spaced maxima both
        // misses real cuts and invents others.
        || observed.saturating_add(gaps) > samples.len()
    {
        return (Arc::clone(samples), Arc::from(sample_times_ms));
    }
    let break_after = break_after_ms(sample_times_ms.iter().copied());
    let mut projected = Vec::with_capacity(samples.len().saturating_mul(2));
    let mut projected_times = Vec::with_capacity(samples.len().saturating_mul(2));
    projected.push(samples[0]);
    projected_times.push(sample_times_ms[0]);
    for (pair, &value) in sample_times_ms.windows(2).zip(&samples[1..]) {
        if needs_break(pair[0], pair[1], break_after) {
            projected.push(f32::NAN);
            projected_times.push(pair[0]);
        }
        projected.push(value);
        projected_times.push(pair[1]);
    }
    if projected.len() <= MAX_HISTORY_REPLAY_POINTS {
        return (projected.into(), projected_times.into());
    }
    let positions = gap_preserving_envelope_positions(&projected, MAX_HISTORY_REPLAY_POINTS);
    let values: Arc<[f32]> = positions
        .iter()
        .filter_map(|&index| projected.get(index).copied())
        .collect();
    let times: Arc<[u64]> = positions
        .iter()
        .filter_map(|&index| projected_times.get(index).copied())
        .collect();
    (values, times)
}

pub(crate) fn gap_aware_samples(
    samples: &Arc<[f32]>,
    sample_times_ms: &[u64],
    observed: usize,
    gaps: usize,
) -> Arc<[f32]> {
    gap_aware_timeline(samples, sample_times_ms, observed, gaps).0
}

#[cfg(test)]
#[path = "../tests/headless/application_history_replay_samples_tests.rs"]
mod tests;
