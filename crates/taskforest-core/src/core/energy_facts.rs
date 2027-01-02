//! macOS energy and sensor facts model (PLAT-0903).
//!
//! This module owns the platform-neutral typed vocabulary for per-process
//! energy facts (Energy Impact with basis/unit, wakeup count/rate, gap-aware
//! 12-hour power aggregate, App Nap state, Preventing Sleep boolean), the
//! bounded gap-aware GPU History series, system Cache / Content Caching
//! activity facts, and the Linux/Windows/macOS support matrix.
//!
//! Honesty contract: every fact carries a typed [`DiagnosticEvidenceState`]
//! (observed, missing observation, permission denied, unsupported, externally
//! blocked). Missing observations never become zero, the 12-hour aggregate is
//! never fabricated when history is insufficient, inactive Content Caching
//! leaves cache metrics typed-unavailable, and every per-process row binds to
//! an exact PID plus provider start token. Rows and series are bounded and
//! deterministically ordered. No clock, OS, filesystem, or command I/O occurs
//! here; providers supply explicit timestamps and observed facts.

mod aggregate;
mod model;
mod platform;

pub use aggregate::{
    EnergyPowerSample, MAX_TWELVE_HOUR_POWER_SAMPLES, TWELVE_HOUR_POWER_MIN_OBSERVED_SAMPLES,
    TWELVE_HOUR_POWER_MIN_SPAN_MS, TWELVE_HOUR_POWER_WINDOW_MS, TwelveHourPowerAggregate,
    TwelveHourPowerInsufficiency, aggregate_twelve_hour_power,
};
pub use model::{
    AppNapFact, AppNapState, CacheActivityFacts, ContentCachingState, EnergyFactsSnapshot,
    EnergyImpactBasis, EnergyImpactFact, EnergyImpactUnit, GpuHistorySample, GpuHistorySeries,
    MAX_ENERGY_PROCESS_ROWS, MAX_GPU_HISTORY_SAMPLES, MAX_PROCESS_NAME_CHARS, PreventingSleepFact,
    ProcessEnergyFacts, WakeupFact, failure_kind_for_state, sanitize_process_name,
};
pub use platform::{
    EnergyFactKind, EnergyPlatform, EnergyPlatformSupportEntry, energy_fact_platform_support,
    energy_platform_support_matrix,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_energy_facts_tests.rs"]
mod tests;
