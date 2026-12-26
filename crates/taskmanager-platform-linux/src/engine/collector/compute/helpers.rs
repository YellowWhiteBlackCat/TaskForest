//! Shared scalar and counter helpers for CPU and memory collection.

use super::*;

/// Used by the memory MB/s rate. RAPL power keeps its wrap-aware arithmetic in
/// `collect_cpu`; disk and network rates have different counter semantics.
pub(crate) fn delta_rate(
    prev: Option<(u64, Instant)>,
    curr: u64,
    now: Instant,
) -> (Option<f64>, Option<(u64, Instant)>) {
    let new_prev = Some((curr, now));
    let Some((prev_val, prev_t)) = prev else {
        return (None, new_prev);
    };
    let dt = now.duration_since(prev_t).as_secs_f32() as f64;
    let rate = (dt > 0.0).then_some((curr as f64 - prev_val as f64) / dt);
    (rate, new_prev)
}

#[derive(Clone, Copy)]
pub(crate) struct SwapActivitySample {
    in_pages: u64,
    out_pages: u64,
    at: Instant,
}

/// Read cumulative swap page counters. Occupancy alone cannot identify
/// thrashing: a full swap can remain at the same size while pages churn in
/// and out on every sample.
pub(crate) fn read_swap_activity() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/vmstat").ok()?;
    parse_swap_activity(&text)
}

pub(crate) fn parse_swap_activity(text: &str) -> Option<(u64, u64)> {
    let mut input = None;
    let mut output = None;
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        let Some(name) = fields.next() else {
            continue;
        };
        let Some(value) = fields.next().and_then(|value| value.parse::<u64>().ok()) else {
            continue;
        };
        match name {
            "pswpin" => input = Some(value),
            "pswpout" => output = Some(value),
            _ => {}
        }
    }
    Some((input?, output?))
}

#[cfg(target_os = "linux")]
pub(crate) fn linux_page_size() -> Option<u64> {
    sysconf(SysconfVar::PAGE_SIZE)
        .ok()
        .flatten()
        .and_then(|value| u64::try_from(value).ok())
        .filter(|value| *value > 0)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn linux_page_size() -> Option<u64> {
    None
}

pub(crate) fn swap_rate(
    previous: Option<SwapActivitySample>,
    current: Option<(u64, u64)>,
    now: Instant,
    now_ms: u64,
    page_size: Option<u64>,
    select: impl Fn((u64, u64)) -> u64,
) -> (ScalarObservation<u64>, Option<SwapActivitySample>) {
    let Some((in_pages, out_pages)) = current else {
        return (
            ScalarObservation::unavailable(FailureKind::Unsupported),
            previous,
        );
    };
    let next = Some(SwapActivitySample {
        in_pages,
        out_pages,
        at: now,
    });
    let Some(previous) = previous else {
        return (
            ScalarObservation::unavailable(FailureKind::TemporarilyUnavailable),
            next,
        );
    };
    let Some(page_size) = page_size else {
        return (
            ScalarObservation::unavailable(FailureKind::Unsupported),
            next,
        );
    };
    let elapsed_ms = u64::try_from(now.duration_since(previous.at).as_millis())
        .ok()
        .filter(|value| *value > 0);
    let current_value = select((in_pages, out_pages));
    let previous_value = select((previous.in_pages, previous.out_pages));
    let Some(elapsed_ms) = elapsed_ms else {
        return (
            ScalarObservation::unavailable(FailureKind::TemporarilyUnavailable),
            next,
        );
    };
    if current_value < previous_value {
        return (
            ScalarObservation::unavailable(FailureKind::ProviderFault),
            next,
        );
    }
    let bytes = current_value
        .saturating_sub(previous_value)
        .saturating_mul(page_size);
    let per_second = bytes.saturating_mul(1_000) / elapsed_ms;
    (ScalarObservation::available(per_second, now_ms), next)
}

#[derive(Clone, Copy)]
pub(crate) struct VmstatCounterSample {
    value: u64,
    at: Instant,
}

/// Read one cumulative `/proc/vmstat` counter by name. Direct
/// reclaim (`pgscan_direct`) surging while memory is scarce is the
/// kernel-side signature of allocation stalls on the way to OOM;
/// `compact_stall` and `thp_fault_alloc` ride the same derivation.
pub(crate) fn read_vmstat_counter(name: &str) -> Option<u64> {
    let text = std::fs::read_to_string("/proc/vmstat").ok()?;
    parse_vmstat_counter(&text, name)
}

pub(crate) fn parse_vmstat_counter(text: &str, name: &str) -> Option<u64> {
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        if fields.next() == Some(name) {
            return fields.next().and_then(|value| value.parse::<u64>().ok());
        }
    }
    None
}

pub(crate) fn vmstat_counter_rate(
    previous: Option<VmstatCounterSample>,
    current: Option<u64>,
    now: Instant,
    now_ms: u64,
) -> (ScalarObservation<u64>, Option<VmstatCounterSample>) {
    let Some(value) = current else {
        return (
            ScalarObservation::unavailable(FailureKind::Unsupported),
            previous,
        );
    };
    let next = Some(VmstatCounterSample { value, at: now });
    let Some(previous) = previous else {
        return (
            ScalarObservation::unavailable(FailureKind::TemporarilyUnavailable),
            next,
        );
    };
    let elapsed_ms = u64::try_from(now.duration_since(previous.at).as_millis())
        .ok()
        .filter(|value| *value > 0);
    let Some(elapsed_ms) = elapsed_ms else {
        return (
            ScalarObservation::unavailable(FailureKind::TemporarilyUnavailable),
            next,
        );
    };
    if value < previous.value {
        return (
            ScalarObservation::unavailable(FailureKind::ProviderFault),
            next,
        );
    }
    let per_second = value.saturating_sub(previous.value).saturating_mul(1_000) / elapsed_ms;
    (ScalarObservation::available(per_second, now_ms), next)
}

pub(crate) fn observed_sysinfo_frequency_mhz(frequency_mhz: u64) -> Option<u64> {
    // sysinfo documents zero as unavailable on platforms/providers that cannot
    // report frequency. Keep a real cpufreq-file zero distinct, but never wrap
    // this compatibility sentinel in `Some`.
    (frequency_mhz > 0).then_some(frequency_mhz)
}

/// Build the per-core usage group from raw sysinfo percentages.
///
/// Idle-phantom-spike guard (Mission Center v1.2.0 !484 class): sysinfo can
/// surface non-finite, negative, or impossible `> 100%` percentages on some
/// hosts and ticks while the system is actually idle. Every raw percentage
/// passes the core-owned [`cpu_usage_pct_observation`] gate so a phantom
/// slot becomes a typed per-slot gap (degrading the group to an honest
/// `Partial`) instead of a full-scale spike that poisons graphs and rolling
/// histories. Healthy slots stay current; a fully healthy refresh stays
/// `Available` with measured zeros preserved.
pub(crate) fn usage_group_from_percentages(
    usages: &[f32],
    now_ms: u64,
) -> ScalarObservationGroup<f32> {
    let observations = usages
        .iter()
        .map(|&usage| cpu_usage_pct_observation(usage, now_ms))
        .collect::<Vec<_>>();
    if observations
        .iter()
        .all(|observation| observation.availability() == ScalarAvailability::Available)
    {
        ScalarObservationGroup::available(
            observations
                .into_iter()
                .filter_map(ScalarObservation::into_last_known_value)
                .collect(),
            now_ms,
        )
    } else {
        ScalarObservationGroup::partial(
            current_refresh_slots(observations),
            now_ms,
            FailureKind::ProviderFault,
        )
    }
}

pub(crate) fn scalar_from_source<T>(
    value: Option<T>,
    source: &SourceStatus,
    now_ms: u64,
) -> ScalarObservation<T> {
    match (value, source.outcome) {
        (Some(value), SourceOutcome::Available) => ScalarObservation::available(value, now_ms),
        (Some(value), SourceOutcome::Partial(failure)) => {
            ScalarObservation::partial(value, now_ms, failure)
        }
        (Some(value), SourceOutcome::Empty | SourceOutcome::Unavailable(_)) => {
            ScalarObservation::partial(value, now_ms, FailureKind::ProviderFault)
        }
        (None, SourceOutcome::Partial(failure) | SourceOutcome::Unavailable(failure)) => {
            ScalarObservation::unavailable(failure)
        }
        (None, SourceOutcome::Available | SourceOutcome::Empty) => {
            ScalarObservation::unavailable(FailureKind::Unsupported)
        }
    }
}

pub(crate) fn scalar_group_from_source<T>(
    observations: Vec<ScalarObservation<T>>,
    source: &SourceStatus,
    now_ms: u64,
) -> ScalarObservationGroup<T> {
    match source.outcome {
        SourceOutcome::Available
            if observations
                .iter()
                .all(|observation| observation.availability() == ScalarAvailability::Available) =>
        {
            ScalarObservationGroup::available(
                observations
                    .into_iter()
                    .filter_map(ScalarObservation::into_last_known_value)
                    .collect(),
                now_ms,
            )
        }
        SourceOutcome::Available => ScalarObservationGroup::partial(
            current_refresh_slots(observations),
            now_ms,
            FailureKind::ProviderFault,
        ),
        SourceOutcome::Empty if observations.is_empty() => {
            ScalarObservationGroup::available(Vec::new(), now_ms)
        }
        SourceOutcome::Empty => ScalarObservationGroup::partial(
            current_refresh_slots(observations),
            now_ms,
            FailureKind::ProviderFault,
        ),
        SourceOutcome::Partial(failure) => {
            ScalarObservationGroup::partial(current_refresh_slots(observations), now_ms, failure)
        }
        SourceOutcome::Unavailable(failure) => {
            let slot_failures = observations
                .iter()
                .map(|observation| observation.availability().failure().unwrap_or(failure))
                .collect();
            ScalarObservationGroup::unavailable_slots(slot_failures, failure)
        }
    }
}

pub(crate) fn current_refresh_slots<T>(
    observations: Vec<ScalarObservation<T>>,
) -> Vec<ScalarObservationSlot<T>> {
    observations
        .into_iter()
        .map(|observation| {
            let availability = observation.availability();
            match (availability, observation.into_last_known_value()) {
                (ScalarAvailability::Available, Some(value)) => {
                    ScalarObservationSlot::Current(value)
                }
                (ScalarAvailability::Partial(failure), Some(value)) => {
                    ScalarObservationSlot::Partial(value, failure)
                }
                (availability, _) => ScalarObservationSlot::Unavailable(
                    availability.failure().unwrap_or(FailureKind::ProviderFault),
                ),
            }
        })
        .collect()
}

pub(crate) fn optional_from_source<T>(
    value: Option<T>,
    source: &SourceStatus,
    now_ms: u64,
) -> OptionalObservation<T> {
    match (value, source.outcome) {
        (Some(value), SourceOutcome::Available) => OptionalObservation::present(value, now_ms),
        (Some(value), SourceOutcome::Partial(failure) | SourceOutcome::Unavailable(failure)) => {
            OptionalObservation::partial_present(value, now_ms, failure)
        }
        (Some(value), SourceOutcome::Empty) => {
            OptionalObservation::partial_present(value, now_ms, FailureKind::ProviderFault)
        }
        (None, SourceOutcome::Partial(failure) | SourceOutcome::Unavailable(failure)) => {
            OptionalObservation::unavailable(failure)
        }
        (None, SourceOutcome::Available | SourceOutcome::Empty) => {
            OptionalObservation::absent(now_ms)
        }
    }
}

pub(crate) fn observe_rapl_power(
    energy_uj: Option<u64>,
    previous: &mut Option<(u64, Instant)>,
    max_energy_uj: u64,
    now: Instant,
    now_ms: u64,
    source: &SourceStatus,
) -> ScalarObservation<f32> {
    let power_w = match (energy_uj, *previous) {
        (Some(current_uj), Some((previous_uj, previous_at))) => {
            let elapsed = now.duration_since(previous_at).as_secs_f32();
            if elapsed > 0.0 {
                let delta_uj = if current_uj >= previous_uj {
                    current_uj - previous_uj
                } else {
                    max_energy_uj
                        .saturating_sub(previous_uj)
                        .saturating_add(current_uj)
                };
                Some((delta_uj as f32 / 1_000_000.0) / elapsed)
            } else {
                None
            }
        }
        _ => None,
    };
    *previous = energy_uj.map(|energy| (energy, now));

    power_w.map_or_else(
        || {
            if energy_uj.is_some() {
                ScalarObservation::unavailable(FailureKind::TemporarilyUnavailable)
            } else {
                scalar_from_source(None, source, now_ms)
            }
        },
        |power| scalar_from_source(Some(power), source, now_ms),
    )
}
