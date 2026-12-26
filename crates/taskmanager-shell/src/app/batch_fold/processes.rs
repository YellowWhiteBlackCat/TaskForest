//! Process inventory, control-correlation and insight fold systems.

use crate::ShellApp;
use crate::presentation::MAX_PROCESS_LIFECYCLE_EVENTS;
use crate::presentation::process_lifecycle_events;

use super::*;
use taskforest_contract::CapabilityId;
use taskmanager_application::{CorrelatedProcessAffinityEvent, CorrelatedProcessEvent};

pub(super) fn apply_process_events(
    store: &mut SystemProjectionStore,
    events: Vec<CorrelatedProcessEvent>,
    fold: &mut FoldState,
) {
    for correlated in events {
        if matches!(&correlated.event, ProcessEvent::Snapshot(_)) {
            fold.output.process_events.push(correlated.clone());
        }
        match correlated.event {
            ProcessEvent::Snapshot(processes) => {
                record_process_lifecycle(store, &processes, correlated.observed_at_ms);
                store.processes = Some(processes);
                store.processes_observed_at_ms = correlated.observed_at_ms;
                fold.output.changes.processes = true;
                fold.mark_updated();
            }
            ProcessEvent::BatchCompleted(result) => {
                fold.output
                    .batch_results
                    .push((correlated.request_id, result));
                fold.mark_updated();
            }
            ProcessEvent::EndTaskCompleted(target)
            | ProcessEvent::SignalCompleted { target, .. }
            | ProcessEvent::AffinityApplied { target, .. }
            | ProcessEvent::ResourceLimitsApplied { target, .. } => {
                fold.output.process_feedback =
                    store.apply_process_control_completion(correlated.request_id, target);
            }
            ProcessEvent::NetworkCaptureEscalated => {
                if correlated.capability == CapabilityId::PROCESS_NETWORK_ESCALATION {
                    fold.output
                        .network_capture_escalations
                        .push(correlated.request_id);
                }
            }
        }
    }
}

pub(super) fn apply_affinity_events(
    events: Vec<CorrelatedProcessAffinityEvent>,
    fold: &mut FoldState,
) {
    for correlated in events {
        let ProcessAffinityEvent::Snapshot { target, cpus } = correlated.event;
        fold.output
            .process_affinity_results
            .push(ProcessAffinityResult {
                request_id: correlated.request_id,
                target,
                cpus,
            });
    }
}

pub(super) fn apply_insight_projections(
    store: &mut SystemProjectionStore,
    projections: Vec<ProjectedProcessInsights>,
    fold: &mut FoldState,
) {
    for projection in projections {
        store.observe_projection_insights(&projection);
        store.process_insights = Some(projection);
        fold.output.changes.process_insights = true;
        fold.mark_updated();
    }
}
/// Derive lifecycle events from the store's previous inventory and
/// append them to the bounded trace. The first snapshot only sets
/// the baseline: with no predecessor there is nothing to diff.
pub(crate) fn record_process_lifecycle(
    store: &mut SystemProjectionStore,
    current: &[taskforest_core::core::process::ProcessItem],
    observed_at_ms: u64,
) {
    let Some(previous) = store.processes.as_deref() else {
        return;
    };
    let events = process_lifecycle_events(previous, current, observed_at_ms);
    for event in events {
        if store.process_lifecycle_events.len() >= MAX_PROCESS_LIFECYCLE_EVENTS {
            store.process_lifecycle_events.pop_front();
        }
        store.process_lifecycle_events.push_back(event);
    }
}

impl ShellApp {
    /// The bounded process lifecycle trace (oldest first) derived
    /// from successive inventory snapshots.
    #[must_use]
    pub fn process_lifecycle_events(&self) -> Vec<crate::presentation::ProcessLifecycleEvent> {
        self.data.process_lifecycle_events.iter().cloned().collect()
    }
}
