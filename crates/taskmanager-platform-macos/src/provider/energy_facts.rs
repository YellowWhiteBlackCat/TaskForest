//! macOS energy and sensor facts fixture seam (PLAT-0903).
//!
//! This module provides the pure, bounded fixture parsers and the injectable
//! probe seam that turn read-only macOS-style source text into the shared
//! [`taskforest_core::core::energy_facts`] model: per-process Energy Impact,
//! wakeups, gap-aware 12-hour power aggregates, App Nap, Preventing Sleep,
//! GPU History, and system Cache / Content Caching activity.
//!
//! Safety policy (ADR-019): this slice introduces no `unsafe`, no FFI, no
//! command spawn, no filesystem read/write, and no clock read. Production
//! integration must fill the [`MacEnergyProbeSeam`] from the approved bounded
//! read-only helper seam; tests inject deterministic fixture strings or typed
//! failures. Permission denied, missing tool, external block, malformed, and
//! empty sources remain typed and distinct, and no missing observation is ever
//! fabricated as zero.

#![cfg_attr(not(test), allow(dead_code, unused_imports))]

mod cache;
mod history;
mod parsers;
mod probe;

pub use cache::{MAX_KEY_VALUE_ENTRIES, parse_cache_activity_fixture, parse_key_value_fixture};
pub use history::{MAX_GPU_HISTORY_ROWS, parse_power_history_fixture, parse_powermetrics_fixture};
pub use parsers::{
    EnergySourceStatusKind, MAX_ENERGY_FIXTURE_BYTES, MAX_ENERGY_TABLE_ROWS,
    parse_energy_table_fixture, parse_pmset_assertions_fixture, parse_ps_identity_fixture,
};
pub use probe::{
    EnergyProbeFixture, MacEnergyProbeResult, MacEnergyProbeSeam, probe_mac_energy_facts,
};

#[cfg(test)]
#[path = "../../tests/headless/macos_provider_energy_facts.rs"]
mod tests;
