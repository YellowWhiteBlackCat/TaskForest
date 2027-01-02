//! Deterministic cost estimate and hard ceilings for resident monitoring.
//!
//! The estimate is a pure arithmetic projection over the configured cadence,
//! selected metric/surface counts and chart style. It lets hosts budget wakeups
//! and retained points before starting a resident surface.

use serde::{Deserialize, Serialize};

use super::{MAX_RESIDENT_COST_UNITS_PER_HOUR, MAX_RESIDENT_SERIES_POINTS};

/// Fixed render overhead charged per selected surface per hour estimate.
pub const RESIDENT_SURFACE_RENDER_COST_UNITS: u64 = 120;

/// Deterministic work/cost estimate for one resident configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentMonitorBudgetEstimate {
    pub active: bool,
    pub refreshes_per_hour: u64,
    pub metric_evaluations_per_hour: u64,
    pub max_retained_series_points: usize,
    pub surface_count: usize,
    pub estimated_cost_units_per_hour: u64,
    pub cost_limit_units_per_hour: u64,
}

impl ResidentMonitorBudgetEstimate {
    /// Whether the estimate stays within the hard per-hour ceiling.
    #[must_use]
    pub const fn within_limits(self) -> bool {
        self.estimated_cost_units_per_hour <= self.cost_limit_units_per_hour
    }
}

/// Build the deterministic budget estimate for a configuration's shape.
///
/// Disabled configurations report zero active work. Invalid zero cadence is
/// reported as zero refreshes rather than dividing by zero; configuration
/// validation rejects it separately.
#[must_use]
pub fn estimate_resident_monitor_budget(
    active: bool,
    refresh_ms: u64,
    metric_count: usize,
    surface_count: usize,
    chart_enabled: bool,
) -> ResidentMonitorBudgetEstimate {
    let cost_limit_units_per_hour = MAX_RESIDENT_COST_UNITS_PER_HOUR;
    if !active {
        return ResidentMonitorBudgetEstimate {
            active: false,
            refreshes_per_hour: 0,
            metric_evaluations_per_hour: 0,
            max_retained_series_points: 0,
            surface_count,
            estimated_cost_units_per_hour: 0,
            cost_limit_units_per_hour,
        };
    }
    let refreshes_per_hour = 3_600_000_u64.checked_div(refresh_ms).unwrap_or(0);
    let metric_count_u64 = u64::try_from(metric_count).unwrap_or(u64::MAX);
    let surface_count_u64 = u64::try_from(surface_count).unwrap_or(u64::MAX);
    let metric_evaluations_per_hour = refreshes_per_hour.saturating_mul(metric_count_u64);
    let max_retained_series_points = if chart_enabled {
        metric_count.saturating_mul(MAX_RESIDENT_SERIES_POINTS)
    } else {
        0
    };
    let estimated_cost_units_per_hour = metric_evaluations_per_hour
        .saturating_add(u64::try_from(max_retained_series_points).unwrap_or(u64::MAX))
        .saturating_add(surface_count_u64.saturating_mul(RESIDENT_SURFACE_RENDER_COST_UNITS));
    ResidentMonitorBudgetEstimate {
        active: true,
        refreshes_per_hour,
        metric_evaluations_per_hour,
        max_retained_series_points,
        surface_count,
        estimated_cost_units_per_hour,
        cost_limit_units_per_hour,
    }
}
