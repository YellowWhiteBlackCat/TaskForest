//! Long-range resource history playback and "who was busiest at that moment"
//! queries (OPS-0909).
//!
//! This module is the toolkit-neutral query projection over retained
//! per-application, per-app-group and per-process resource observations. It
//! reuses the core history sample vocabulary (`HistoricalSample`), the core
//! application identity (`ApplicationHistoryIdentity`) and the exact live
//! process identity (`ProcessLiveKey`) so PID reuse, exits and restarts stay
//! distinguishable instead of collapsing onto a bare PID.
//!
//! Honesty rules:
//! * missing measurements are explicit gaps (`value: None`), never zero;
//! * an observation only becomes historical after it is explicitly archived
//!   into a healthy retained segment — live observations are a distinct type;
//! * missing or corrupt segments produce typed gaps/missing reasons, never
//!   invented samples;
//! * query ranges are validated against a 7..=30 day retention window and
//!   bounded result limits are always reported through [`QueryTruncation`];
//! * sensitive process fields (`cmdline`, `user`, `executable_path`) are
//!   removed by the default [`RedactionPolicy::RedactSensitive`] projection.

mod model;
mod query;
mod store;

pub use model::*;
pub use query::*;
pub use store::*;

#[cfg(test)]
#[path = "../tests/headless/application_long_range_history_tests.rs"]
mod tests;
