use super::*;
use crate::core::device_state::DeviceState;
use crate::core::process_telemetry::{LinuxCapability, ProcessCapabilities};

fn capabilities(effective: Option<u64>) -> ProcessCapabilities {
    ProcessCapabilities::from_masks(
        DeviceState::healthy(1_000),
        None,
        None,
        effective,
        None,
        None,
    )
}

#[test]
fn gate_availability_follows_kernel_restrictions_and_effective_caps() {
    let unrestricted = TracingCapabilityProbe {
        perf_event_paranoid: Some(1),
        unprivileged_bpf_disabled: Some(0),
        yama_ptrace_scope: Some(0),
    };
    let gate = evaluate_tracing_capability_gate(unrestricted, None);
    assert!(gate.is_available());

    let restricted = TracingCapabilityProbe {
        perf_event_paranoid: Some(2),
        unprivileged_bpf_disabled: Some(1),
        yama_ptrace_scope: Some(1),
    };
    let gate = evaluate_tracing_capability_gate(restricted, None);
    assert_eq!(gate.bpf, TracingLane::Restricted);
    assert_eq!(gate.perf_event_open, TracingLane::Restricted);
    assert_eq!(gate.ptrace, TracingLane::Restricted);
    assert!(!gate.is_available());

    let privileged = TracingCapabilityProbe {
        perf_event_paranoid: Some(3),
        unprivileged_bpf_disabled: Some(2),
        yama_ptrace_scope: Some(2),
    };
    let caps = capabilities(Some(
        (1_u64 << LinuxCapability::Bpf as u8)
            | (1_u64 << LinuxCapability::Perfmon as u8)
            | (1_u64 << LinuxCapability::SysPtrace as u8),
    ));
    let gate = evaluate_tracing_capability_gate(privileged, Some(&caps));
    assert!(gate.is_available());

    let partial = TracingCapabilityProbe {
        perf_event_paranoid: Some(2),
        unprivileged_bpf_disabled: Some(1),
        yama_ptrace_scope: Some(1),
    };
    let caps = capabilities(Some(1_u64 << LinuxCapability::Bpf as u8));
    let gate = evaluate_tracing_capability_gate(partial, Some(&caps));
    assert_eq!(gate.bpf, TracingLane::Available);
    assert_eq!(gate.perf_event_open, TracingLane::Restricted);
    assert_eq!(gate.ptrace, TracingLane::Restricted);
}

#[test]
fn absent_probe_facts_stay_unavailable() {
    let probe = TracingCapabilityProbe {
        perf_event_paranoid: None,
        unprivileged_bpf_disabled: None,
        yama_ptrace_scope: None,
    };
    let gate =
        evaluate_tracing_capability_gate(probe, Some(&capabilities(Some(0xffff_ffff_ffff_ffff))));
    assert_eq!(gate.bpf, TracingLane::Unavailable);
    assert_eq!(gate.perf_event_open, TracingLane::Unavailable);
    assert_eq!(gate.ptrace, TracingLane::Unavailable);
    assert!(!gate.is_available());
}

#[test]
fn lane_tokens_are_stable() {
    assert_eq!(TracingLane::Available.as_str(), "available");
    assert_eq!(TracingLane::Restricted.as_str(), "restricted");
    assert_eq!(TracingLane::Unavailable.as_str(), "unavailable");
}
