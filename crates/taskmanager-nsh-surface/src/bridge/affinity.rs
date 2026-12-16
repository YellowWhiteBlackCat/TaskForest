//! The Affinity editor writes back to the exact identity it actually read.

use taskforest_contract::CapabilityId;
use taskforest_core::core::process::ProcessLiveKey;
use taskmanager_application::{PlatformEffect, ProcessAffinityState};

use super::{LocalBar, Session};

impl Session {
    /// Apply the edited CPU set through the same owner lane that supplied
    /// the editor. No ready read, malformed input or lost target means no
    /// write, instead of silently resolving whatever now has focus.
    pub fn apply_affinity(&mut self) {
        let effect = self.affinity_effect();
        self.queue(effect);
    }

    pub(super) fn affinity_effect(&mut self) -> Option<PlatformEffect> {
        if self.local_bar != LocalBar::Affinity
            || !self
                .optional_process_capability(&CapabilityId::PROCESS_AFFINITY_CONTROL)
                .allows_request()
        {
            return None;
        }
        let ProcessAffinityState::Ready(ready) = self.shell.process_affinity_state() else {
            return None;
        };
        let key = ready.target.live_key()?;
        if self
            .focused_process()
            .and_then(ProcessLiveKey::from_process)
            != Some(key)
        {
            return None;
        }
        let mut cpus: Vec<u32> = self
            .affinity_draft
            .split(',')
            .map(|part| part.trim().parse())
            .collect::<Result<_, _>>()
            .ok()?;
        cpus.sort_unstable();
        cpus.dedup();
        self.shell
            .request_process_affinity_control_for(ready.target.clone(), cpus)
    }
}
