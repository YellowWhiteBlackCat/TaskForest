//! Process wakeup-frequency and POSIX-timer presentation shared by every
//! frontend.
//!
//! The core owner folds per-thread wakeup rates and the observed active timer
//! count into one typed fact; this module owns the compact localized spelling
//! without inventing a zero when the provider did not sample a rate.

use taskforest_core::core::process_telemetry::ProcessThreads;
use taskmanager_application::i18n::t;

use super::missing_value;

/// Render the per-process wakeup-frequency line: the summed thread wakeup
/// rate in wakeups per second (or the shared absence dash when no thread rate
/// was sampled) followed by the observed active POSIX-timer count when
/// available. Returns `None` when the projection carries no wakeup or timer
/// observation at all, so unsupported providers omit the line.
#[must_use]
pub fn process_wakeup_frequency_summary(threads: &ProcessThreads) -> Option<String> {
    let frequency = threads.wakeup_frequency.as_ref()?;
    let mut parts = Vec::new();
    match frequency
        .wakeups_per_second
        .filter(|rate| rate.is_finite() && *rate >= 0.0)
    {
        Some(rate) => parts.push(format!("{rate:.1}/s")),
        None => parts.push(missing_value()),
    }
    if let Some(timers) = frequency.active_timers {
        parts.push(format!("{} {timers}", t("proc_insights.active_timers")));
    }
    Some(format!(
        "{}: {}",
        t("proc_insights.wakeups"),
        parts.join(" · ")
    ))
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/wakeup_tests.rs"]
mod tests;
