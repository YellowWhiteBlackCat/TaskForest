//! Dynamic-tracing capability-gate presentation shared by frontends.
//!
//! The core gate owns the deterministic lane verdicts over observed kernel
//! restrictions; this module renders the compact localized summary without
//! upgrading an absent probe to an available lane.

use taskforest_core::core::process_telemetry::{TracingCapabilityGate, TracingLane};
use taskmanager_application::i18n::t;

fn lane_text(lane: TracingLane) -> &'static str {
    match lane {
        TracingLane::Available => t("proc_insights.available"),
        TracingLane::Restricted => t("proc_insights.tracing_restricted"),
        TracingLane::Unavailable => t("proc_insights.unavailable"),
    }
}

/// Render the three-lane tracing capability gate. Every observed lane is
/// shown with its own verdict, so a partially observed gate never collapses
/// into a single fabricated verdict.
#[must_use]
pub fn tracing_capability_summary(gate: &TracingCapabilityGate) -> String {
    format!(
        "{}: {} {} · {} {} · {} {}",
        t("proc_insights.tracing_gate"),
        t("proc_insights.tracing_bpf"),
        lane_text(gate.bpf),
        t("proc_insights.tracing_perf_events"),
        lane_text(gate.perf_event_open),
        t("proc_insights.tracing_ptrace"),
        lane_text(gate.ptrace),
    )
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/tracing_gate_tests.rs"]
mod tests;
