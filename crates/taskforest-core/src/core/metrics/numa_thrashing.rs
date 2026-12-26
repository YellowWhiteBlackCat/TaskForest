//! NUMA remote-memory access anomaly diagnosis.
//!
//! The provider reports each CPU package's local NUMA hit ratio derived from
//! kernel `numastat` counters. This module owns the deterministic warning fold
//! over observed ratios; an absent, non-finite, or out-of-range ratio never
//! fabricates a warning.

use serde::{Deserialize, Serialize};

use super::CpuMetrics;

/// Remote-memory access percentage at or above which the fold warns.
pub const NUMA_REMOTE_ACCESS_WARNING_PCT: f32 = 10.0;

/// Maximum NUMA thrashing findings carried by one diagnosis.
pub const MAX_NUMA_THRASHING_FINDINGS: usize = 16;

/// One CPU package whose observed remote-memory access crossed the warning
/// threshold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NumaThrashingFinding {
    pub package_id: u32,
    pub numa_node_ids: Vec<u32>,
    /// Observed local hit ratio percentage.
    pub hit_ratio_pct: f32,
    /// Observed remote access percentage derived as `100 - hit_ratio_pct`.
    pub remote_access_pct: f32,
}

/// Diagnose NUMA thrashing warnings from packages whose local hit ratio is
/// below `100 - NUMA_REMOTE_ACCESS_WARNING_PCT`. Findings are ordered by
/// package id and bounded to [`MAX_NUMA_THRASHING_FINDINGS`].
#[must_use]
pub fn diagnose_numa_thrashing(cpu: &CpuMetrics) -> Vec<NumaThrashingFinding> {
    let mut findings: Vec<NumaThrashingFinding> = cpu
        .packages
        .iter()
        .filter_map(|package| {
            let ratio = package.numa_hit_ratio_pct?;
            if !ratio.is_finite() || !(0.0..=100.0).contains(&ratio) {
                return None;
            }
            let remote = 100.0 - ratio;
            if remote < NUMA_REMOTE_ACCESS_WARNING_PCT {
                return None;
            }
            let numa_node_ids = if package.numa_node_ids.is_empty() {
                package.numa_node_id.into_iter().collect()
            } else {
                package.numa_node_ids.clone()
            };
            Some(NumaThrashingFinding {
                package_id: package.package_id,
                numa_node_ids,
                hit_ratio_pct: ratio,
                remote_access_pct: remote,
            })
        })
        .collect();
    findings.sort_by_key(|finding| finding.package_id);
    findings.truncate(MAX_NUMA_THRASHING_FINDINGS);
    findings
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_metrics_numa_thrashing_tests.rs"]
mod tests;
