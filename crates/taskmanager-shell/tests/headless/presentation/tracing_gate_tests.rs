use super::*;
use taskforest_core::core::process_telemetry::{TracingCapabilityGate, TracingLane};
use taskmanager_application::i18n::{Language, with_language};

fn gate(bpf: TracingLane, perf: TracingLane, ptrace: TracingLane) -> TracingCapabilityGate {
    TracingCapabilityGate {
        bpf,
        perf_event_open: perf,
        ptrace,
    }
}

#[test]
fn summary_renders_each_lane_verdict() {
    with_language(Language::En, || {
        let fully_available = gate(
            TracingLane::Available,
            TracingLane::Available,
            TracingLane::Available,
        );
        assert_eq!(
            tracing_capability_summary(&fully_available),
            "Tracing gate: bpf Available · perf events Available · ptrace Available"
        );

        let mixed = gate(
            TracingLane::Available,
            TracingLane::Restricted,
            TracingLane::Unavailable,
        );
        assert_eq!(
            tracing_capability_summary(&mixed),
            "Tracing gate: bpf Available · perf events Restricted · ptrace Unavailable"
        );
    });
}

#[test]
fn summary_follows_the_active_language() {
    let restricted = gate(
        TracingLane::Restricted,
        TracingLane::Restricted,
        TracingLane::Restricted,
    );
    with_language(Language::En, || {
        assert_eq!(
            tracing_capability_summary(&restricted),
            "Tracing gate: bpf Restricted · perf events Restricted · ptrace Restricted"
        );
    });
    with_language(Language::Zh, || {
        assert_eq!(
            tracing_capability_summary(&restricted),
            "连接追踪门: bpf 受限 · 性能事件 受限 · ptrace 受限"
        );
    });
}
