//! Cumulative software-interrupt (`softirq`) counters and their typed
//! concentration diagnosis.
//!
//! `/proc/softirqs` exposes raw per-vector, per-CPU cumulative counts such as
//! `NET_RX` and `TIMER`. This module owns the provider-neutral read model and
//! the single rule that diagnoses whether one logical CPU is the softirq
//! bottleneck; frontends only render the typed result.

use serde::{Deserialize, Serialize};

/// One software-interrupt (`softirq`) vector from `/proc/softirqs`, such as
/// `NET_RX` or `TIMER`, with its cumulative count per logical CPU.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SoftirqVector {
    pub kind: String,
    pub per_logical_cpu: Vec<u64>,
}

/// Cumulative software-interrupt counters grouped by vector kind. These are
/// raw kernel counters, not rates; a missing snapshot means the source was
/// unavailable or exposed no parseable rows.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct CpuSoftirqSnapshot {
    pub per_kind: Vec<SoftirqVector>,
}

/// A logical CPU handles more than this share of all observed softirq events,
/// which diagnoses a single-CPU softirq bottleneck. An even 50/50 split is
/// balanced, not a bottleneck.
pub const SOFTIRQ_CONCENTRATION_THRESHOLD_PCT: f32 = 50.0;

/// Typed softirq-concentration diagnosis derived from cumulative
/// [`CpuSoftirqSnapshot`] counters. Shares describe the cumulative
/// distribution, never a rate.
#[derive(Debug, Clone, PartialEq)]
pub struct SoftirqSaturation {
    /// Sum of every softirq event across all vectors and logical CPUs.
    pub total: u64,
    /// Per-logical-CPU totals in CPU index order.
    pub per_logical_cpu: Vec<u64>,
    /// Busiest logical CPU index and its cumulative count, when any event was
    /// observed.
    pub busiest_cpu: Option<(usize, u64)>,
    /// Share of all softirq events handled by the busiest logical CPU.
    pub busiest_share_pct: Option<f32>,
    /// Vector kind with the highest cumulative count.
    pub dominant_kind: Option<String>,
    /// Share of all softirq events carried by the dominant vector.
    pub dominant_share_pct: Option<f32>,
    /// True when the busiest logical CPU carries more than
    /// [`SOFTIRQ_CONCENTRATION_THRESHOLD_PCT`] of all events: one CPU is the
    /// softirq bottleneck.
    pub concentrated: bool,
}

impl SoftirqSaturation {
    /// Whether no event was observed across any vector or CPU.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.total == 0
    }
}

/// Diagnose softirq CPU concentration from the cumulative per-vector,
/// per-CPU counters. Returns `None` when no event was observed or the vector
/// shapes disagree, so an unavailable or malformed source never fabricates a
/// bottleneck.
#[must_use]
pub fn diagnose_softirq_saturation(snapshot: &CpuSoftirqSnapshot) -> Option<SoftirqSaturation> {
    let first = snapshot.per_kind.first()?;
    let cpu_count = first.per_logical_cpu.len();
    if cpu_count == 0
        || snapshot
            .per_kind
            .iter()
            .any(|vector| vector.per_logical_cpu.len() != cpu_count)
    {
        return None;
    }
    let mut per_logical_cpu = vec![0_u64; cpu_count];
    let mut total = 0_u64;
    for vector in &snapshot.per_kind {
        for (total_cpu, value) in per_logical_cpu.iter_mut().zip(&vector.per_logical_cpu) {
            *total_cpu = total_cpu.saturating_add(*value);
            total = total.saturating_add(*value);
        }
    }
    if total == 0 {
        return None;
    }
    let mut busiest_cpu: Option<(usize, u64)> = None;
    for (index, count) in per_logical_cpu.iter().copied().enumerate() {
        if busiest_cpu.is_none_or(|(_, best)| count > best) {
            busiest_cpu = Some((index, count));
        }
    }
    let busiest_share_pct =
        busiest_cpu.map(|(_, count)| (count as f64 / total as f64 * 100.0) as f32);
    let dominant = snapshot
        .per_kind
        .iter()
        .map(|vector| {
            (
                vector.kind.clone(),
                vector
                    .per_logical_cpu
                    .iter()
                    .copied()
                    .fold(0_u64, u64::saturating_add),
            )
        })
        .max_by_key(|(_, count)| *count);
    let (dominant_kind, dominant_share_pct) = match dominant {
        Some((kind, count)) => (
            Some(kind),
            Some((count as f64 / total as f64 * 100.0) as f32),
        ),
        None => (None, None),
    };
    Some(SoftirqSaturation {
        total,
        per_logical_cpu,
        busiest_cpu,
        busiest_share_pct,
        dominant_kind,
        dominant_share_pct,
        concentrated: busiest_share_pct
            .is_some_and(|share| share > SOFTIRQ_CONCENTRATION_THRESHOLD_PCT),
    })
}
