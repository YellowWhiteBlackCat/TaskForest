//! Shared always-on resident monitoring contract and projection (OPS-0912).
//!
//! Resident monitoring surfaces (tray, macOS menu bar, Windows taskbar,
//! desktop floating overlay and Dock) consume one platform-neutral
//! configuration and one pure projection built from explicitly supplied
//! observations. Core never reads a clock, never touches the OS, and never
//! fabricates a zero for a missing sample: each metric row carries a typed
//! [`DiagnosticEvidenceState`] plus an optional typed reason, and an
//! unavailable host surface is reported as typed `Unsupported`.
//!
//! The capability is disabled by default and enabling it requires an
//! explicit, typed [`ResidentMonitorConsentState::Granted`] decision. Declining
//! consent keeps the capability disabled. Configuration persists through a
//! versioned JSON document ([`PersistedResidentMonitorConfig`]) that is
//! validated on restore. Projected text is bounded and contains only canonical
//! metric labels, numeric readings, units and typed availability tokens, so no
//! paths, usernames, IP/MAC addresses or process arguments can enter a
//! tooltip.

mod budget;
mod config;
mod projection;

pub use budget::{ResidentMonitorBudgetEstimate, estimate_resident_monitor_budget};
pub use config::{
    PersistedResidentMonitorConfig, ResidentHostPlatform, ResidentMetric, ResidentMetricUnit,
    ResidentMonitorConfig, ResidentMonitorConfigError, ResidentMonitorConfigEvent,
    ResidentMonitorConsentState, ResidentMonitorDisplayStyle, ResidentMonitorSurface,
    ResidentWindowConfig, ResidentWindowPosition, normalize_resident_refresh_ms,
};
pub use projection::{
    ResidentHostEnvironment, ResidentMetricObservation, ResidentMetricReading, ResidentMetricRow,
    ResidentMonitorProjection, ResidentSeriesPoint, ResidentSnapshotInput,
    ResidentSurfaceProjection, ResidentUnavailableReason, build_resident_projection,
    resident_metric_platform_availability,
};

/// Latest persisted resident-monitor configuration document version.
pub const RESIDENT_MONITOR_CONFIG_SCHEMA_VERSION: u32 = 1;

/// Minimum refresh cadence in milliseconds (fastest allowed refresh).
pub const MIN_RESIDENT_REFRESH_MS: u64 = 250;

/// Maximum refresh cadence in milliseconds (slowest allowed refresh).
pub const MAX_RESIDENT_REFRESH_MS: u64 = 60_000;

/// Cadence used when a caller has no recorded preference yet.
pub const DEFAULT_RESIDENT_REFRESH_MS: u64 = 1_000;

/// Maximum retained chart series points per metric row.
pub const MAX_RESIDENT_SERIES_POINTS: usize = 60;

/// Maximum character length of a projected tooltip.
pub const MAX_RESIDENT_TOOLTIP_CHARS: usize = 127;

/// Maximum character length of one projected compact text line.
pub const MAX_RESIDENT_COMPACT_CHARS: usize = 256;

/// Minimum width in logical pixels for the pinned floating window.
pub const MIN_RESIDENT_WINDOW_WIDTH: u32 = 96;

/// Maximum width in logical pixels for the pinned floating window.
pub const MAX_RESIDENT_WINDOW_WIDTH: u32 = 800;

/// Minimum height in logical pixels for the pinned floating window.
pub const MIN_RESIDENT_WINDOW_HEIGHT: u32 = 32;

/// Maximum height in logical pixels for the pinned floating window.
pub const MAX_RESIDENT_WINDOW_HEIGHT: u32 = 600;

/// Minimum opacity percent for the pinned floating window.
pub const MIN_RESIDENT_WINDOW_OPACITY_PERCENT: u8 = 20;

/// Maximum opacity percent for the pinned floating window.
pub const MAX_RESIDENT_WINDOW_OPACITY_PERCENT: u8 = 100;

/// Maximum absolute coordinate allowed for a persisted window position.
pub const MAX_RESIDENT_WINDOW_POSITION_ABS: i32 = 100_000;

/// Ceiling of the estimated per-hour resident-monitor cost budget.
pub const MAX_RESIDENT_COST_UNITS_PER_HOUR: u64 = 250_000;

#[cfg(test)]
#[path = "../../tests/headless/core_core_resident_monitor_tests.rs"]
mod tests;
