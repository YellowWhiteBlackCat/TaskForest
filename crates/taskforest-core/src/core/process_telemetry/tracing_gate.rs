//! Pure runtime tracing capability gate over observed kernel restrictions.
//!
//! The platform projection owns the observed `perf_event_paranoid`,
//! `unprivileged_bpf_disabled`, Yama ptrace scope, and effective capability
//! masks. This module owns the deterministic verdict fold; absent facts stay
//! `Unavailable` and are never folded into an available lane.

use serde::{Deserialize, Serialize};

use super::ProcessCapabilities;

/// One tracing lane's availability verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TracingLane {
    /// The lane is observably available to the process.
    Available,
    /// The kernel or policy restricts the lane for this process.
    Restricted,
    /// The platform did not expose the facts needed to decide the lane.
    Unavailable,
}

impl TracingLane {
    /// Stable machine token for diagnostics and presentation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Restricted => "restricted",
            Self::Unavailable => "unavailable",
        }
    }
}

/// Resolved tracing capability gate for one process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TracingCapabilityGate {
    pub bpf: TracingLane,
    pub perf_event_open: TracingLane,
    pub ptrace: TracingLane,
}

impl TracingCapabilityGate {
    /// Whether every lane was observed and available.
    #[must_use]
    pub const fn is_available(&self) -> bool {
        matches!(
            self,
            Self {
                bpf: TracingLane::Available,
                perf_event_open: TracingLane::Available,
                ptrace: TracingLane::Available,
            }
        )
    }
}

/// Raw kernel and capability facts needed to evaluate the tracing gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TracingCapabilityProbe {
    pub perf_event_paranoid: Option<i32>,
    pub unprivileged_bpf_disabled: Option<u8>,
    pub yama_ptrace_scope: Option<u8>,
}

/// Evaluate the three tracing lanes from the observed probe and effective
/// capabilities.
#[must_use]
pub fn evaluate_tracing_capability_gate(
    probe: TracingCapabilityProbe,
    capabilities: Option<&ProcessCapabilities>,
) -> TracingCapabilityGate {
    let effective = capabilities.and_then(|value| value.effective);
    let has_effective =
        |capability: u8| effective.is_some_and(|mask| mask & (1_u64 << capability) != 0);
    let bpf = match probe.unprivileged_bpf_disabled {
        Some(0) => TracingLane::Available,
        Some(_) => {
            if has_effective(super::LinuxCapability::Bpf as u8)
                || has_effective(super::LinuxCapability::SysAdmin as u8)
            {
                TracingLane::Available
            } else {
                TracingLane::Restricted
            }
        }
        None => TracingLane::Unavailable,
    };
    let perf_event_open = match probe.perf_event_paranoid {
        Some(value) if value <= 1 => TracingLane::Available,
        Some(2) => {
            if has_effective(super::LinuxCapability::Perfmon as u8)
                || has_effective(super::LinuxCapability::SysAdmin as u8)
            {
                TracingLane::Available
            } else {
                TracingLane::Restricted
            }
        }
        Some(_) => {
            if has_effective(super::LinuxCapability::Perfmon as u8)
                || has_effective(super::LinuxCapability::SysAdmin as u8)
            {
                TracingLane::Available
            } else {
                TracingLane::Restricted
            }
        }
        None => TracingLane::Unavailable,
    };
    let ptrace = match probe.yama_ptrace_scope {
        Some(0) => TracingLane::Available,
        Some(_) => {
            if has_effective(super::LinuxCapability::SysPtrace as u8)
                || has_effective(super::LinuxCapability::SysAdmin as u8)
            {
                TracingLane::Available
            } else {
                TracingLane::Restricted
            }
        }
        None => TracingLane::Unavailable,
    };
    TracingCapabilityGate {
        bpf,
        perf_event_open,
        ptrace,
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_tracing_gate_tests.rs"]
mod tests;
