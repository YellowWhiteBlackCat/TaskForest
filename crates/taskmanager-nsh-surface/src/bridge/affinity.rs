//! One safe affinity editor for both hosts. Its draft edits the owner
//! request that actually read the mask, never whichever PID has focus later.

use std::collections::BTreeSet;

use taskforest_contract::{CapabilityId, RequestId};
use taskforest_core::core::process::{FrozenProcessIdentity, ProcessLiveKey};
use taskmanager_application::i18n::{control_error_detail, t};
use taskmanager_application::{PlatformEffect, ProcessAffinityReady, ProcessAffinityState};

use super::{LocalBar, Session};
use crate::text::one_line;

/// Preserve the original desktop chip viewport budget. This limits
/// materialization, not the size of a user's CPU mask.
const CHIP_LIMIT: usize = 128;
const MASK_TEXT_MAX: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AffinityStamp {
    request: RequestId,
    target: ProcessLiveKey,
}

impl AffinityStamp {
    fn of(ready: &ProcessAffinityReady) -> Option<Self> {
        Some(Self {
            request: ready.request_id,
            target: ready.target.live_key()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AffinityAction {
    Edit(AffinityStamp, String),
    Toggle(AffinityStamp, u32),
    Apply(AffinityStamp),
    Retry,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AffinityChip {
    pub cpu: u32,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AffinityView {
    pub status: String,
    pub ready: Option<AffinityStamp>,
    pub retry: bool,
    pub apply: bool,
    pub draft: String,
    pub draft_notice: Option<&'static str>,
    pub chips: Vec<AffinityChip>,
    pub omitted: usize,
}

impl AffinityView {
    fn waiting(status: String, retry: bool) -> Self {
        Self {
            status,
            ready: None,
            retry,
            apply: false,
            draft: String::new(),
            draft_notice: None,
            chips: Vec::new(),
            omitted: 0,
        }
    }
}

fn parse_mask(text: &str) -> Option<Vec<u32>> {
    if text.is_empty() || text.len() > MASK_TEXT_MAX {
        return None;
    }
    let mut cpus = text
        .split(',')
        .map(|part| part.trim().parse())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    cpus.sort_unstable();
    cpus.dedup();
    Some(cpus)
}

fn format_mask(cpus: &[u32]) -> String {
    cpus.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

impl Session {
    fn is_affinity_target(&self, target: &FrozenProcessIdentity) -> bool {
        let Some(expected) = target.live_key() else {
            return false;
        };
        self.focused_process()
            .and_then(ProcessLiveKey::from_process)
            == Some(expected)
    }

    /// Only actual CPU ID facts and the returned mask supply chip IDs.
    /// Counts alone do not identify usable CPUs on a sparse or restricted host.
    fn affinity_chips(&self, initial_mask: &[u32]) -> BTreeSet<u32> {
        let observed = self
            .shell
            .projection()
            .snapshot
            .iter()
            .flat_map(|s| &s.cpu.packages)
            .flat_map(|package| &package.logical_core_ids)
            .filter_map(|&id| u32::try_from(id).ok());
        initial_mask.iter().copied().chain(observed).collect()
    }

    pub(super) fn affinity_view(&self) -> Option<AffinityView> {
        if self.local_bar != LocalBar::Affinity {
            return None;
        }
        Some(match self.shell.process_affinity_state() {
            ProcessAffinityState::Closed | ProcessAffinityState::Loading { .. } => {
                AffinityView::waiting(t("common.collecting_telemetry").to_owned(), false)
            }
            ProcessAffinityState::Failed {
                target, failure, ..
            } if self.is_affinity_target(target) => {
                AffinityView::waiting(control_error_detail(*failure).to_owned(), true)
            }
            ProcessAffinityState::Ready(ready) if self.is_affinity_target(&ready.target) => {
                self.ready_affinity_view(ready)
            }
            _ => AffinityView::waiting(t("feedback.target_changed").to_owned(), false),
        })
    }

    fn draft_for(&self, ready: &ProcessAffinityReady) -> Option<&str> {
        let stamp = AffinityStamp::of(ready)?;
        self.affinity_draft
            .as_ref()
            .filter(|(edited, _)| *edited == stamp)
            .map(|(_, text)| text.as_str())
    }

    fn ready_affinity_view(&self, ready: &ProcessAffinityReady) -> AffinityView {
        let edited = self.draft_for(ready);
        let draft = edited.map_or_else(|| format_mask(&ready.cpus), str::to_owned);
        let parsed = parse_mask(&draft);
        let known = self.affinity_chips(&ready.cpus);
        let omitted = known.len().saturating_sub(CHIP_LIMIT);
        let chosen = parsed.as_deref().unwrap_or_default();
        let choices = known
            .into_iter()
            .take(CHIP_LIMIT)
            .map(|cpu| AffinityChip {
                cpu,
                selected: chosen.binary_search(&cpu).is_ok(),
            })
            .collect();
        let writeable = self
            .optional_process_capability(&CapabilityId::PROCESS_AFFINITY_CONTROL)
            .allows_request();
        AffinityView {
            status: mask_text(ready),
            ready: AffinityStamp::of(ready),
            retry: false,
            apply: writeable && edited.is_some() && parsed.is_some(),
            draft_notice: if !writeable {
                Some(t("feedback.unsupported"))
            } else if parsed.is_none() && draft.trim().is_empty() {
                Some(t("proc.affinity_select_one"))
            } else if parsed.is_none() {
                Some(t("proc.affinity_invalid_list"))
            } else {
                None
            },
            draft,
            chips: choices,
            omitted,
        }
    }

    fn matches_affinity(&self, expected: AffinityStamp) -> bool {
        if self.local_bar != LocalBar::Affinity || self.shell.pending_confirmation().is_some() {
            return false;
        }
        let ProcessAffinityState::Ready(ready) = self.shell.process_affinity_state() else {
            return false;
        };
        self.is_affinity_target(&ready.target) && AffinityStamp::of(ready) == Some(expected)
    }

    /// All interactive edits carry the leased ready mask. Refresh completion,
    /// focus changes and PID reuse can never redirect a painted choice.
    pub fn affinity_action(&mut self, action: AffinityAction) {
        match action {
            AffinityAction::Edit(expected, text) if self.matches_affinity(expected) => {
                self.set_affinity_draft(&text);
            }
            AffinityAction::Toggle(expected, cpu) if self.matches_affinity(expected) => {
                self.toggle_affinity_cpu(cpu);
            }
            AffinityAction::Apply(expected) if self.matches_affinity(expected) => {
                self.apply_affinity();
            }
            AffinityAction::Retry if self.affinity_view().is_some_and(|view| view.retry) => {
                self.affinity_draft = None;
                let effect = self.shell.request_process_affinity();
                self.queue(effect);
            }
            AffinityAction::Close if self.local_bar == LocalBar::Affinity => self.close_affinity(),
            _ => {}
        }
    }

    fn toggle_affinity_cpu(&mut self, cpu: u32) {
        let ProcessAffinityState::Ready(ready) = self.shell.process_affinity_state() else {
            return;
        };
        if !self
            .affinity_chips(&ready.cpus)
            .iter()
            .take(CHIP_LIMIT)
            .any(|&known| known == cpu)
        {
            return;
        }
        let Some(mut cpus) = self.draft_for(ready).map_or_else(
            || Some(ready.cpus.clone()),
            |text| {
                if text.is_empty() {
                    Some(Vec::new())
                } else {
                    parse_mask(text)
                }
            },
        ) else {
            return;
        };
        if cpus.contains(&cpu) {
            cpus.retain(|&entry| entry != cpu);
        } else {
            cpus.push(cpu);
            cpus.sort_unstable();
        }
        self.set_affinity_draft(&format_mask(&cpus));
    }

    /// Store typed mask input rather than guessing or clipping it to a
    /// different valid set. The explicit action will reject malformed input.
    pub fn set_affinity_draft(&mut self, text: &str) {
        if let ProcessAffinityState::Ready(ready) = self.shell.process_affinity_state()
            && let Some(stamp) = AffinityStamp::of(ready)
            && self.matches_affinity(stamp)
        {
            // Never silently turn an overlong draft into a valid prefix.
            let draft = if text.len() <= MASK_TEXT_MAX {
                text
            } else {
                "…"
            };
            self.affinity_draft = Some((stamp, draft.to_owned()));
        }
    }

    pub fn apply_affinity(&mut self) {
        let effect = self.affinity_effect();
        self.queue(effect);
    }

    pub(super) fn affinity_effect(&mut self) -> Option<PlatformEffect> {
        if self.local_bar != LocalBar::Affinity
            || self.shell.pending_confirmation().is_some()
            || !self
                .optional_process_capability(&CapabilityId::PROCESS_AFFINITY_CONTROL)
                .allows_request()
        {
            return None;
        }
        let ProcessAffinityState::Ready(ready) = self.shell.process_affinity_state() else {
            return None;
        };
        if !self.is_affinity_target(&ready.target) {
            return None;
        }
        let cpus = parse_mask(self.draft_for(ready)?)?;
        self.shell
            .request_process_affinity_control_for(ready.target.clone(), cpus)
    }
}

/// Bound provider display names to their own line and reuse current mask facts.
pub(super) fn mask_text(ready: &ProcessAffinityReady) -> String {
    format!(
        "{} ({} {})\n{} {}",
        one_line(&ready.target.name),
        t("proc.pid"),
        ready.target.pid,
        t("proc.affinity_mask"),
        format_mask(&ready.cpus)
    )
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_affinity_editor_tests.rs"]
mod tests;
