//! Relative per-process energy-impact estimation.
//!
//! The score is a bounded relative index, not a wattage measurement: it folds
//! the observed processor activity, graphics activity, and timer wakeup rate
//! into `0..=100` with fixed documented weights. An unobserved component
//! contributes nothing and stays typed as absent rather than fabricating a
//! measured zero; when no component was observed the fold returns `None`.

use serde::{Deserialize, Serialize};

use crate::core::percent::ClampedPercent;

use super::{ProcessGpuSnapshot, ProcessThreads};

/// Weight of observed processor activity in the relative energy-impact index.
pub const ENERGY_IMPACT_CPU_WEIGHT: f32 = 0.6;
/// Weight of observed graphics activity in the relative energy-impact index.
pub const ENERGY_IMPACT_GPU_WEIGHT: f32 = 0.3;
/// Weight of observed timer wakeup activity in the relative energy-impact index.
pub const ENERGY_IMPACT_WAKEUP_WEIGHT: f32 = 0.1;
/// Wakeup rate that maps a process's timer activity to full component scale.
pub const ENERGY_IMPACT_FULL_SCALE_WAKEUPS_PER_SECOND: f32 = 100.0;

/// Relative per-process energy-impact estimate with its observed components.
///
/// `score` is the weighted sum of the observed components, each clamped to
/// `0..=100` before weighting and the result clamped to `0..=100`. A
/// component that the provider did not observe stays `None` and contributes
/// no points; it is never replaced with a fabricated zero observation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProcessEnergyImpact {
    /// Relative energy-impact index in `0..=100`.
    pub score: f32,
    /// Sum of finite non-negative thread CPU percentages (one logical CPU is
    /// `100`), or `None` when no thread CPU rate was sampled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<f32>,
    /// Sum of finite non-negative per-device GPU utilization percentages, or
    /// `None` when no device utilization was observed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu_percent: Option<f32>,
    /// Observed process wakeup rate in wakeups per second, or `None` when no
    /// wakeup rate was sampled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wakeups_per_second: Option<f32>,
}

fn measured(value: Option<f32>) -> Option<f32> {
    value.filter(|value| value.is_finite() && *value >= 0.0)
}

/// Fold the observed process telemetry into a relative energy-impact score.
///
/// Returns `None` when no component could be observed. Invalid (non-finite
/// or negative) component readings are ignored rather than treated as zero,
/// and a genuinely measured zero is retained.
#[must_use]
pub fn energy_impact_score(
    cpu_percent: Option<f32>,
    gpu_percent: Option<f32>,
    wakeups_per_second: Option<f32>,
) -> Option<ProcessEnergyImpact> {
    let cpu = measured(cpu_percent);
    let gpu = measured(gpu_percent);
    let wakeups = measured(wakeups_per_second);
    if cpu.is_none() && gpu.is_none() && wakeups.is_none() {
        return None;
    }
    let mut score = 0.0_f32;
    if let Some(cpu) = cpu {
        score += ENERGY_IMPACT_CPU_WEIGHT * cpu.clamped_percent();
    }
    if let Some(gpu) = gpu {
        score += ENERGY_IMPACT_GPU_WEIGHT * gpu.clamped_percent();
    }
    if let Some(wakeups) = wakeups {
        let scale =
            (wakeups / ENERGY_IMPACT_FULL_SCALE_WAKEUPS_PER_SECOND * 100.0).clamped_percent();
        score += ENERGY_IMPACT_WAKEUP_WEIGHT * scale;
    }
    Some(ProcessEnergyImpact {
        score: score.clamped_percent(),
        cpu_percent: cpu,
        gpu_percent: gpu,
        wakeups_per_second: wakeups,
    })
}

/// Derive the relative energy-impact score from a process's thread and GPU
/// observations. CPU activity is the sum of observed thread rates, GPU
/// activity is the sum of observed per-device utilizations, and timer activity
/// comes from the process wakeup-frequency fold.
#[must_use]
pub fn process_energy_impact(
    threads: &ProcessThreads,
    gpu: Option<&ProcessGpuSnapshot>,
) -> Option<ProcessEnergyImpact> {
    let mut cpu_sum = 0.0_f32;
    let mut cpu_observed = false;
    for thread in &threads.threads {
        if let Some(rate) = measured(thread.cpu_percent) {
            cpu_sum += rate;
            cpu_observed = true;
        }
    }
    let cpu_percent = cpu_observed.then_some(cpu_sum);
    let gpu_percent = gpu.and_then(|snapshot| {
        let mut gpu_sum = 0.0_f32;
        let mut gpu_observed = false;
        for device in &snapshot.devices {
            if let Some(utilization) = measured(device.utilization_pct) {
                gpu_sum += utilization;
                gpu_observed = true;
            }
        }
        gpu_observed.then_some(gpu_sum)
    });
    let wakeups_per_second = threads
        .wakeup_frequency
        .as_ref()
        .and_then(|frequency| measured(frequency.wakeups_per_second));
    energy_impact_score(cpu_percent, gpu_percent, wakeups_per_second)
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_energy_tests.rs"]
mod tests;
