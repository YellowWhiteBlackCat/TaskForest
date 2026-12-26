//! UI-only first-frame watchdog. Slow delivery does not mean the provider
//! failed. Keep the shell's collecting/committed decision authoritative,
//! even when history samples and process rows arrive independently.

use std::time::Duration;

use taskmanager_application::i18n::t;

use super::{Session, ViewModel};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Initial,
    Slow,
    Retryable,
}

impl Phase {
    // Match the original desktop's first-frame presentation thresholds.
    const fn after(elapsed: Duration) -> Self {
        match elapsed.as_secs() {
            0..5 => Self::Initial,
            5..15 => Self::Slow,
            _ => Self::Retryable,
        }
    }
}

impl Session {
    pub(super) fn warmup_phase(&self) -> Option<Phase> {
        (self.live_enabled() && self.shell.telemetry_frame_state().is_collecting())
            .then(|| Phase::after(self.warmup_started.elapsed()))
    }
}

impl ViewModel {
    /// Both hosts explain the delay and expose the same Performance retry.
    #[must_use]
    pub fn warmup_hint(&self) -> &'static str {
        match self.warmup {
            None => "",
            Some(Phase::Initial) => t("status.waiting_for_snapshot"),
            Some(Phase::Slow) => t("common.telemetry_warming_up_slow"),
            Some(Phase::Retryable) => t("common.telemetry_warming_up_retry"),
        }
    }

    pub(super) fn can_retry_first_frame(&self) -> bool {
        self.warmup == Some(Phase::Retryable)
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_warmup_tests.rs"]
mod tests;
