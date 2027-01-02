//! Platform support matrix for macOS energy and sensor facts (PLAT-0903).
//!
//! macOS is the native read-only energy-facts target in this slice; Linux and
//! Windows publish typed `Unsupported` for every fact rather than fabricating
//! equivalent-looking values. The matrix is pure and deterministically ordered
//! so projections and exports never invent a second support vocabulary.

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;

/// Platform axis for energy and sensor fact support decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnergyPlatform {
    Linux,
    Windows,
    MacOs,
}

impl EnergyPlatform {
    /// Every platform in deterministic matrix order.
    pub const ALL: [Self; 3] = [Self::Linux, Self::Windows, Self::MacOs];
}

/// Energy and sensor fact kinds covered by the support matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnergyFactKind {
    EnergyImpact,
    Wakeups,
    TwelveHourPower,
    AppNap,
    PreventingSleep,
    GpuHistory,
    CacheActivity,
    ContentCaching,
}

impl EnergyFactKind {
    /// Every fact kind in deterministic matrix order.
    pub const ALL: [Self; 8] = [
        Self::EnergyImpact,
        Self::Wakeups,
        Self::TwelveHourPower,
        Self::AppNap,
        Self::PreventingSleep,
        Self::GpuHistory,
        Self::CacheActivity,
        Self::ContentCaching,
    ];
}

/// Pure platform-support decision for one energy fact kind.
///
/// macOS is natively supported by the read-only fixture/provider seam (the
/// runtime source may still report permission denied or external blocked).
/// Linux and Windows have no equivalent approved source in this slice, so they
/// stay typed `Unsupported`.
#[must_use]
pub const fn energy_fact_platform_support(
    platform: EnergyPlatform,
    _fact: EnergyFactKind,
) -> DiagnosticEvidenceState {
    match platform {
        EnergyPlatform::MacOs => DiagnosticEvidenceState::Observed,
        EnergyPlatform::Linux | EnergyPlatform::Windows => DiagnosticEvidenceState::Unsupported,
    }
}

/// One cell of the deterministic platform support matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnergyPlatformSupportEntry {
    /// Platform axis value.
    pub platform: EnergyPlatform,
    /// Fact kind axis value.
    pub fact: EnergyFactKind,
    /// Typed support state for this cell.
    pub state: DiagnosticEvidenceState,
}

/// Full platform support matrix ordered by platform then fact kind.
#[must_use]
pub fn energy_platform_support_matrix() -> Vec<EnergyPlatformSupportEntry> {
    let mut entries = Vec::with_capacity(EnergyPlatform::ALL.len() * EnergyFactKind::ALL.len());
    for platform in EnergyPlatform::ALL {
        for fact in EnergyFactKind::ALL {
            entries.push(EnergyPlatformSupportEntry {
                platform,
                fact,
                state: energy_fact_platform_support(platform, fact),
            });
        }
    }
    entries
}
