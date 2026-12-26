//! Process energy-impact presentation shared by every frontend.
//!
//! The core owner folds the observed processor, graphics, and timer-wakeup
//! components into the relative index; this module owns the compact localized
//! line and keeps an unobserved component as the shared absence mark rather
//! than a fabricated zero.

use taskforest_core::core::percent::{percent_text, precise_percent_text};
use taskforest_core::core::process_telemetry::{
    ProcessGpuSnapshot, ProcessThreads, process_energy_impact,
};
use taskmanager_application::i18n::t;

use super::missing_value;

/// Render the relative process energy-impact line with its observed
/// components. Returns `None` when no component could be observed, so a
/// provider that exposes none of the inputs omits the line entirely.
#[must_use]
pub fn process_energy_impact_summary(
    threads: &ProcessThreads,
    gpu: Option<&ProcessGpuSnapshot>,
) -> Option<String> {
    let impact = process_energy_impact(threads, gpu)?;
    let cpu = impact.cpu_percent.map_or_else(
        || format!("CPU {}", missing_value()),
        |cpu| format!("CPU {}", precise_percent_text(cpu)),
    );
    let graphics = impact.gpu_percent.map_or_else(
        || format!("GPU {}", missing_value()),
        |gpu| format!("GPU {}", percent_text(gpu)),
    );
    let wakeups = match impact.wakeups_per_second {
        Some(rate) => format!("{} {rate:.1}/s", t("proc_insights.wakeups")),
        None => format!("{} {}", t("proc_insights.wakeups"), missing_value()),
    };
    Some(format!(
        "{}: {:.1} / 100 · {cpu} · {graphics} · {wakeups}",
        t("proc_insights.energy_impact"),
        impact.score
    ))
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/energy_tests.rs"]
mod tests;
