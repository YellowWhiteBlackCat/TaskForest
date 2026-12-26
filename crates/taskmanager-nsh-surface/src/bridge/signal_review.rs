//! Review a permitted Linux signal against one exact live process. The
//! shell's existing request is still the only way to emit an effect.

use taskforest_contract::{CapabilityId, CapabilityStatus};
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::process::{FrozenProcessIdentity, ProcessLiveKey, ProcessSignal};
use taskmanager_application::PlatformEffect;
use taskmanager_application::i18n::t;

use super::overlay::OverlayInfo;
use super::{LocalBar, ProcessAction, Session};
use crate::text::one_line;

pub(super) struct SignalReview {
    target: FrozenProcessIdentity,
    signal: ProcessSignal,
}

impl SignalReview {
    pub(super) fn prompt(&self) -> OverlayInfo {
        let action = t(ProcessAction::Signal(self.signal).i18n_key());
        let body = t("proc.signal_review_body")
            .replace("{action}", action)
            .replace("{pid}", &self.target.pid.to_string())
            .replace("{name}", &one_line(&self.target.name));
        OverlayInfo {
            title: t("confirm.process_title").to_owned(),
            body,
            confirm_label: action.to_owned(),
        }
    }
}

impl Session {
    pub(super) fn confirmation_active(&self) -> bool {
        self.signal_review.is_some()
            || self.events.reviewing()
            || self.shell.pending_confirmation().is_some()
    }

    pub(super) fn signal_capability(&self, signal: ProcessSignal) -> Result<(), FailureKind> {
        if !cfg!(target_os = "linux")
            || !matches!(
                signal,
                ProcessSignal::Hangup
                    | ProcessSignal::Interrupt
                    | ProcessSignal::User1
                    | ProcessSignal::User2
            )
        {
            return Err(FailureKind::Unsupported);
        }
        if self.demo {
            // The canonical fixture exercises the same review and intent,
            // but Session::queue never dispatches without a platform.
            return Ok(());
        }
        match self
            .shell
            .projection()
            .capability_status(&CapabilityId::PROCESS_CONTROL)
        {
            Some(CapabilityStatus::Available) => Ok(()),
            Some(CapabilityStatus::PermissionRequired) => Err(FailureKind::PermissionDenied),
            Some(CapabilityStatus::RequiresEscalation) => Err(FailureKind::RequiresEscalation),
            Some(CapabilityStatus::Unsupported) => Err(FailureKind::Unsupported),
            Some(CapabilityStatus::Degraded(failure)) => Err(failure),
            Some(CapabilityStatus::MissingDependency) => Err(FailureKind::MissingDependency),
            _ => Err(FailureKind::TemporarilyUnavailable),
        }
    }

    fn signal_target(&self, signal: ProcessSignal) -> Option<FrozenProcessIdentity> {
        self.signal_capability(signal).ok()?;
        if self.failed.is_some()
            || !self.process_actions_available()
            || self.local_bar != LocalBar::None
            || self.shell.search_active()
            || !self
                .shell
                .process_control_availability()
                .is_single_process()
            || self.shell.selected_identities().len() > 1
        {
            return None;
        }
        let target = FrozenProcessIdentity::from_process(self.focused_process()?)?;
        let key = target.live_key()?;
        let count = self
            .shell
            .projection()
            .processes_slice()
            .iter()
            .filter(|item| ProcessLiveKey::from_process(item) == Some(key))
            .take(2)
            .count();
        (count == 1).then_some(target)
    }

    /// Arm one of the shared, single-target signal choices; never submit
    /// an unreviewed signal from a button, detached menu or shortcut.
    pub fn request_process_signal(&mut self, signal: ProcessSignal) {
        if self.signal_review.is_some() {
            return;
        }
        if let Some(target) = self.signal_target(signal) {
            self.proc_action_feedback = None;
            self.signal_review = Some(SignalReview { target, signal });
        }
    }

    pub(super) fn confirm_signal_effect(&mut self) -> Option<PlatformEffect> {
        // Consume before revalidation. Repeated confirm or an expired
        // same-PID replacement cannot reach the shell's dispatch seam.
        let SignalReview { target, signal } = self.signal_review.take()?;
        let effect = self
            .signal_target(signal)
            .filter(|current| *current == target)
            .and_then(|_| self.shell.request_process_signal(signal))
            .filter(|effect| {
                matches!(effect, PlatformEffect::ProcessSignal {
                target: current, signal: current_signal
            } if *current == target && *current_signal == signal)
            });
        if effect.is_none() {
            self.proc_action_feedback = Some(t("feedback.target_changed").to_owned());
        }
        effect
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../../tests/headless/bridge_signal_review_tests.rs"]
mod tests;
