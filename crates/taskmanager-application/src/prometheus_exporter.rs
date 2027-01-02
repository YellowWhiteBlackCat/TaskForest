//! Read-only Prometheus/OpenMetrics exporter contract (OPS-0901).
//!
//! This module owns the versioned metric schema, the typed host snapshot
//! adapter, the default-deny redaction policy, the pure Prometheus/OpenMetrics
//! text renderer, and the default-off loopback exporter configuration model.
//! It performs no network or filesystem I/O and never reads a clock: callers
//! supply explicit timestamps through [`ExporterSnapshot`].
//!
//! # Missing observations
//!
//! Every scalar input is an [`ExporterObservation<T>`]. A missing or
//! non-finite observation never becomes `0`: the value series is omitted and
//! one `taskforest_metric_unavailable` sample records the metric, safe subject
//! token and one of the four typed core states from
//! [`DiagnosticEvidenceState`] (`missing_observation`, `permission_denied`,
//! `unsupported`, `external_blocked`). The state vocabulary is owned by core
//! and is not redefined here.
//!
//! # Redaction
//!
//! [`ExporterRedactionPolicy`] defaults to excluding every sensitive field
//! class (process args, paths, usernames, Wi-Fi SSID, IP addresses, MAC
//! addresses and hostnames). The schema only declares safe label keys and
//! synthetic values (`window`, `disk_<slot>`, `iface_<slot>`, metric names and
//! typed reason codes). [`ExporterSnapshot::from_system_snapshot`] never reads
//! sensitive core fields, and the renderer rejects any labelled family whose
//! label class is denied by the active policy.
//!
//! # Bounds
//!
//! Rendering is deterministic (families and samples are sorted canonically),
//! applies a hard series cap with an explicit truncation ledger
//! ([`ExporterRenderLedger`]), and fails closed when the output byte ceiling
//! would be exceeded.

mod config;
mod render;
mod schema;
mod snapshot;

pub use config::*;
pub use render::*;
pub use schema::*;
pub use snapshot::*;

#[cfg(test)]
#[path = "../tests/headless/application_prometheus_exporter_tests.rs"]
mod tests;
