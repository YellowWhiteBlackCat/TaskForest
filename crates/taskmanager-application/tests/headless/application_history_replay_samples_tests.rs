//! Boundary tests for the bounded gap-projection helpers.
//!
//! Each `<=`/`>`/`||` guard is driven on both sides of its boundary so a
//! mutation of the comparison is observable.

use std::sync::Arc;

use crate::MAX_HISTORY_REPLAY_POINTS;
use crate::history_replay_samples::{gap_aware_timeline, published_samples};
use taskforest_core::core::history::HistoricalSample;

fn sample(at_ms: u64, value: Option<f64>) -> HistoricalSample {
    HistoricalSample {
        revision: 1,
        completed_at_ms: at_ms,
        measured_at_ms: Some(at_ms),
        value,
    }
}

/// `published_samples` returns the raw curve when the input fits the bound,
/// and only runs the break-detection path when it overflows it. The boundary
/// is driven on both sides: at exactly `MAX` points the early return fires,
/// and the break path is only entered beyond it.
#[test]
fn published_samples_boundary_is_enforced_on_both_sides() {
    let bound = MAX_HISTORY_REPLAY_POINTS;

    // At exactly the bound, the early return fires: every point is published
    // verbatim, no break markers are inserted.
    let exact: Vec<_> = (0..bound)
        .map(|i| sample(1_000 * i as u64, Some(i as f64)))
        .collect();
    let (values, times) = published_samples(&exact);
    assert_eq!(values.len(), bound);
    assert_eq!(times.len(), bound);
    assert!(values.iter().all(|value| value.is_finite()));
    assert_eq!(times[0], 0);
    assert_eq!(times[bound - 1], 1_000 * (bound - 1) as u64);

    // One point beyond the bound takes the break-detection path. A long gap
    // between the last two samples is a real discontinuity, so a NaN break
    // marker is inserted before the final point.
    let mut overflow: Vec<_> = (0..bound)
        .map(|i| sample(1_000 * i as u64, Some(i as f64)))
        .collect();
    overflow.push(sample(1_000 * (bound - 1) as u64 + 60_000, Some(999.0)));
    let (values, times) = published_samples(&overflow);
    // The break path inserts one NaN marker before the final sample.
    assert!(
        values.iter().any(|value| !value.is_finite()),
        "an overflowing curve with a long final gap must carry a break marker"
    );
    assert_eq!(times.len(), values.len());

    // Equal consecutive completion times are a break: `current <= prior`
    // must fire. With `>` it would not, so a curve with a repeated stamp
    // would silently lose its break. The curve must overflow the bound so
    // the break-detection path actually runs, and the repeated stamp must be
    // the ONLY break so the assertion is unambiguous.
    let mut with_repeat: Vec<_> = (0..bound + 1)
        .map(|i| sample(1_000 * i as u64, Some(i as f64)))
        .collect();
    with_repeat[1].completed_at_ms = with_repeat[0].completed_at_ms;
    let (values, _) = published_samples(&with_repeat);
    assert!(
        values.iter().any(|value| !value.is_finite()),
        "equal consecutive completion stamps are a real break"
    );

    // A strictly increasing, uniformly sampled curve that overflows the bound
    // has NO discontinuity: `current <= prior` is false for every pair, and
    // the gap never exceeds `break_after`. A `needs_break` mutant that used
    // `current > prior` would treat every increasing pair as a break and
    // insert a marker per sample — this assertion pins that down.
    let uniform: Vec<_> = (0..bound + 1)
        .map(|i| sample(1_000 * i as u64, Some(i as f64)))
        .collect();
    let (values, _) = published_samples(&uniform);
    assert!(
        values.iter().all(|value| value.is_finite()),
        "a uniform increasing curve must carry no break marker"
    );
}

/// `gap_aware_timeline` returns the input unchanged when the guards hold.
/// Each guard is driven so that exactly one of the three is true, AND the
/// projection path would visibly differ from the early return — otherwise a
/// `||` -> `&&` mutation would be unobservable.
#[test]
fn gap_aware_timeline_early_return_fires_when_any_guard_holds() {
    let samples: Arc<[f32]> = Arc::from([1.0, 2.0, 3.0]);
    let times = [1_000u64, 2_000, 3_000];

    // Guard 1: fewer than two samples.
    let one: Arc<[f32]> = Arc::from([1.0]);
    let (values, returned_times) = gap_aware_timeline(&one, &[1_000], 1, 0);
    assert_eq!(values, one);
    assert_eq!(returned_times.as_ref(), &[1_000u64][..]);

    // Guard 2: the sample count and the time count disagree.
    let (values, returned_times) = gap_aware_timeline(&samples, &times[..2], 3, 0);
    assert_eq!(values, samples);
    assert_eq!(returned_times.as_ref(), &times[..2]);

    // Guard 3: observed plus gaps exceed the sample count. The projection
    // path would insert a NaN break for the long final gap, so the early
    // return is observably different from running the projection.
    let long_gap_times = [1_000u64, 2_000, 60_000];
    let (values, returned_times) = gap_aware_timeline(&samples, &long_gap_times, 3, 1);
    assert_eq!(
        values, samples,
        "guard 3 must short-circuit to the raw curve"
    );
    assert_eq!(returned_times.as_ref(), &long_gap_times[..]);

    // With none of the guards holding, the gap projection runs: a long gap
    // between the last two samples inserts a NaN break marker.
    let (values, returned_times) = gap_aware_timeline(&samples, &long_gap_times, 3, 0);
    assert!(
        values.iter().any(|value| !value.is_finite()),
        "a long gap inside the bound must insert a break marker"
    );
    // The break marker carries the preceding real completion time.
    assert!(returned_times.as_ref().contains(&2_000));

    // Equal consecutive stamps are a break under `<=`, not under `>`.
    let equal_times = [1_000u64, 1_000, 2_000];
    let (values, _) = gap_aware_timeline(&samples, &equal_times, 3, 0);
    assert!(
        values.iter().any(|value| !value.is_finite()),
        "equal consecutive stamps are a real break"
    );
}
