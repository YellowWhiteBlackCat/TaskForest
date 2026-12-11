//! Process lifecycle trace derivation: pure diffing of successive
//! process inventory snapshots into started/exited/exec events.
//!
//! Identity is `(pid, current_start_token)`: a vanished pid is an
//! exit, a new pid is a start, a changed start token under the same
//! pid is pid reuse (exit of the old identity plus start of the new
//! one), and a name change under an unchanged token is an exec.
//! Providers that report no start token still diff on pid+name —
//! the trace then honestly reflects inventory observation, which
//! is all any snapshot-diffing layer can claim.

use std::collections::{BTreeMap, BTreeSet};

use taskforest_core::core::process::ProcessItem;

/// Bounded retention for the shell-owned lifecycle trace.
pub const MAX_PROCESS_LIFECYCLE_EVENTS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessLifecycleKind {
    Started,
    Exited,
    Exec,
}

impl ProcessLifecycleKind {
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Started => "trace.started",
            Self::Exited => "trace.exited",
            Self::Exec => "trace.exec",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessLifecycleEvent {
    pub observed_at_ms: u64,
    pub kind: ProcessLifecycleKind,
    pub pid: u32,
    pub name: String,
    pub parent_pid: Option<u32>,
}

/// Diff `previous` against `current` into lifecycle events observed
/// at `observed_at_ms`. Starts/execs follow current-row order;
/// exits of vanished pids follow in pid order.
#[must_use]
pub fn process_lifecycle_events(
    previous: &[ProcessItem],
    current: &[ProcessItem],
    observed_at_ms: u64,
) -> Vec<ProcessLifecycleEvent> {
    let previous_by_pid: BTreeMap<u32, &ProcessItem> =
        previous.iter().map(|item| (item.pid, item)).collect();
    let mut events = Vec::new();
    let event = |kind, item: &ProcessItem, events: &mut Vec<ProcessLifecycleEvent>| {
        events.push(ProcessLifecycleEvent {
            observed_at_ms,
            kind,
            pid: item.pid,
            name: item.name.clone(),
            parent_pid: item.parent_pid,
        });
    };
    for item in current {
        match previous_by_pid.get(&item.pid) {
            None => event(ProcessLifecycleKind::Started, item, &mut events),
            Some(prior) => {
                let token_changed = match (prior.current_start_token(), item.current_start_token())
                {
                    (Some(old), Some(new)) => old != new,
                    _ => false,
                };
                if token_changed {
                    event(ProcessLifecycleKind::Exited, prior, &mut events);
                    event(ProcessLifecycleKind::Started, item, &mut events);
                } else if prior.name != item.name {
                    event(ProcessLifecycleKind::Exec, item, &mut events);
                }
            }
        }
    }
    let current_pids: BTreeSet<u32> = current.iter().map(|item| item.pid).collect();
    for (pid, prior) in &previous_by_pid {
        if !current_pids.contains(pid) {
            event(ProcessLifecycleKind::Exited, prior, &mut events);
        }
    }
    events
}

#[cfg(test)]
#[path = "../../tests/headless/presentation_process_lifecycle_tests.rs"]
mod tests;
