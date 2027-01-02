//! Latest-wins folds for renderer-neutral on-demand data lanes.

use super::*;
use taskmanager_application::{
    CorrelatedDirectoryUsageEvent, CorrelatedFileOccupationEvent, CorrelatedGpuEngineRowsEvent,
    CorrelatedSocketControlEvent, CorrelatedSocketInventoryEvent, SocketControlEvent,
};

pub(super) fn apply_directory_usage(
    store: &mut SystemProjectionStore,
    events: Vec<CorrelatedDirectoryUsageEvent>,
    fold: &mut FoldState,
) {
    for correlated in events {
        let DirectoryUsageEvent::Update(snapshot) = correlated.event;
        store.directory_usage = Some(snapshot);
        fold.output.changes.directory_usage = true;
        fold.mark_updated();
    }
}

pub(super) fn apply_file_occupation(
    store: &mut SystemProjectionStore,
    events: Vec<CorrelatedFileOccupationEvent>,
    fold: &mut FoldState,
) {
    for correlated in events {
        let FileOccupationEvent::Snapshot(snapshot) = correlated.event;
        store.file_occupation = Some(snapshot);
        store.file_occupation_provider = correlated.provider;
        fold.output.changes.file_occupation = true;
        fold.mark_updated();
    }
}

pub(super) fn apply_socket_inventory(
    store: &mut SystemProjectionStore,
    events: Vec<CorrelatedSocketInventoryEvent>,
    fold: &mut FoldState,
) {
    for correlated in events {
        let SocketInventoryEvent::Snapshot(snapshot) = correlated.event;
        store.socket_inventory = Some(snapshot);
        store.socket_inventory_provider = correlated.provider;
        fold.output.changes.socket_inventory = true;
        fold.mark_updated();
    }
}

pub(super) fn apply_socket_control(
    store: &mut SystemProjectionStore,
    events: Vec<CorrelatedSocketControlEvent>,
    fold: &mut FoldState,
) {
    for correlated in events {
        let SocketControlEvent::Completed(outcome) = correlated.event;
        // Accept only the latest pending intent for the exact frozen target;
        // a stale or mismatched completion cannot replace the receipt.
        if !store
            .socket_control_requests
            .accept(outcome.request_id, &outcome.target)
        {
            continue;
        }
        store.socket_control_feedback = Some(outcome.clone());
        fold.output.socket_control_outcomes.push(outcome);
        fold.output.changes.socket_control = true;
        fold.mark_updated();
    }
}

pub(super) fn apply_gpu_engine_rows(
    _store: &mut SystemProjectionStore,
    events: Vec<CorrelatedGpuEngineRowsEvent>,
    fold: &mut FoldState,
) {
    if !events.is_empty() {
        fold.output.changes.gpu_engine_rows = true;
        fold.mark_updated();
    }
}
