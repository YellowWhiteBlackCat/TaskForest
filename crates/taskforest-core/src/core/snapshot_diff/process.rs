//! Process-set matching, live-identity change detection, and bounded process
//! delta rows for snapshot differentials.

use std::collections::{BTreeMap, BTreeSet};

use crate::core::process::{ProcessItem, ProcessLiveKey};

use super::types::{
    MAX_SNAPSHOT_DIFF_PROCESS_ROWS, SnapshotEndpoint, SnapshotProcessDelta,
    SnapshotProcessDeltaKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum ProcessDiffKey {
    Live(ProcessLiveKey),
    PidOnly(u32),
}

fn process_key(process: &ProcessItem) -> ProcessDiffKey {
    process
        .current_live_key()
        .map_or(ProcessDiffKey::PidOnly(process.pid), ProcessDiffKey::Live)
}

fn process_row(
    kind: SnapshotProcessDeltaKind,
    host: &str,
    base: Option<&ProcessItem>,
    target: Option<&ProcessItem>,
) -> SnapshotProcessDelta {
    let base_name = base.map(|process| process.name.clone());
    let target_name = target.map(|process| process.name.clone());
    let (name, previous_name) = match (kind, base_name.as_deref(), target_name.as_deref()) {
        (SnapshotProcessDeltaKind::Removed, Some(base_name), _) => (base_name.to_owned(), None),
        (_, base_name, Some(target_name)) if base_name != Some(target_name) => {
            (target_name.to_owned(), base_name.map(str::to_owned))
        }
        (_, _, Some(target_name)) => (target_name.to_owned(), None),
        (_, Some(base_name), None) => (base_name.to_owned(), None),
        (_, None, None) => (String::new(), None),
    };
    SnapshotProcessDelta {
        kind,
        host: host.to_owned(),
        pid: target
            .map(|process| process.pid)
            .or_else(|| base.map(|process| process.pid))
            .unwrap_or(0),
        name,
        previous_name,
        base_cpu_pct: base.and_then(|process| process.current_cpu_percentage()),
        target_cpu_pct: target.and_then(|process| process.current_cpu_percentage()),
        base_memory_bytes: base.and_then(|process| process.current_memory_bytes()),
        target_memory_bytes: target.and_then(|process| process.current_memory_bytes()),
    }
}

pub(super) struct ProcessDeltaCollector {
    pub(super) added: usize,
    pub(super) removed: usize,
    pub(super) changed: usize,
    pub(super) identity_changed: usize,
    pub(super) rows: Vec<SnapshotProcessDelta>,
    pub(super) truncated: bool,
}

impl ProcessDeltaCollector {
    fn push(&mut self, kind: SnapshotProcessDeltaKind, row: SnapshotProcessDelta) {
        match kind {
            SnapshotProcessDeltaKind::Added => self.added += 1,
            SnapshotProcessDeltaKind::Removed => self.removed += 1,
            SnapshotProcessDeltaKind::Changed => self.changed += 1,
            SnapshotProcessDeltaKind::IdentityChanged => self.identity_changed += 1,
        }
        if self.rows.len() < MAX_SNAPSHOT_DIFF_PROCESS_ROWS {
            self.rows.push(row);
        } else {
            self.truncated = true;
        }
    }
}

fn process_sets(processes: &[ProcessItem]) -> BTreeMap<ProcessDiffKey, &ProcessItem> {
    let mut map = BTreeMap::new();
    for process in processes {
        map.entry(process_key(process)).or_insert(process);
    }
    map
}

pub(super) fn process_deltas(
    base: &SnapshotEndpoint<'_>,
    target: &SnapshotEndpoint<'_>,
) -> ProcessDeltaCollector {
    let mut collector = ProcessDeltaCollector {
        added: 0,
        removed: 0,
        changed: 0,
        identity_changed: 0,
        rows: Vec::new(),
        truncated: false,
    };
    let base_map = process_sets(base.processes);
    let target_map = process_sets(target.processes);
    if base.source.host != target.source.host {
        for process in base_map.values() {
            let row = process_row(
                SnapshotProcessDeltaKind::Removed,
                &base.source.host,
                Some(process),
                None,
            );
            collector.push(SnapshotProcessDeltaKind::Removed, row);
        }
        for process in target_map.values() {
            let row = process_row(
                SnapshotProcessDeltaKind::Added,
                &target.source.host,
                None,
                Some(process),
            );
            collector.push(SnapshotProcessDeltaKind::Added, row);
        }
        return collector;
    }

    let keys: BTreeSet<ProcessDiffKey> =
        base_map.keys().chain(target_map.keys()).copied().collect();
    let mut base_only: BTreeMap<u32, Vec<(ProcessDiffKey, &ProcessItem)>> = BTreeMap::new();
    let mut target_only: BTreeMap<u32, Vec<(ProcessDiffKey, &ProcessItem)>> = BTreeMap::new();
    for key in keys {
        match (base_map.get(&key).copied(), target_map.get(&key).copied()) {
            (Some(base_process), Some(target_process)) => {
                let base_cpu = base_process.current_cpu_percentage();
                let target_cpu = target_process.current_cpu_percentage();
                let base_memory = base_process.current_memory_bytes();
                let target_memory = target_process.current_memory_bytes();
                if base_cpu == target_cpu
                    && base_memory == target_memory
                    && base_process.name == target_process.name
                {
                    continue;
                }
                let row = process_row(
                    SnapshotProcessDeltaKind::Changed,
                    &base.source.host,
                    Some(base_process),
                    Some(target_process),
                );
                collector.push(SnapshotProcessDeltaKind::Changed, row);
            }
            (Some(base_process), None) => {
                base_only
                    .entry(base_process.pid)
                    .or_default()
                    .push((key, base_process));
            }
            (None, Some(target_process)) => {
                target_only
                    .entry(target_process.pid)
                    .or_default()
                    .push((key, target_process));
            }
            (None, None) => {}
        }
    }
    let pids: BTreeSet<u32> = base_only
        .keys()
        .chain(target_only.keys())
        .copied()
        .collect();
    for pid in pids {
        let mut base_entries = base_only.remove(&pid).unwrap_or_default();
        let mut target_entries = target_only.remove(&pid).unwrap_or_default();
        while !base_entries.is_empty() && !target_entries.is_empty() {
            let (base_key, base_process) = base_entries.remove(0);
            let (target_key, target_process) = target_entries.remove(0);
            let both_live = matches!(base_key, ProcessDiffKey::Live(_))
                && matches!(target_key, ProcessDiffKey::Live(_));
            if both_live && base_key != target_key {
                let row = process_row(
                    SnapshotProcessDeltaKind::IdentityChanged,
                    &base.source.host,
                    Some(base_process),
                    Some(target_process),
                );
                collector.push(SnapshotProcessDeltaKind::IdentityChanged, row);
            } else {
                let removed = process_row(
                    SnapshotProcessDeltaKind::Removed,
                    &base.source.host,
                    Some(base_process),
                    None,
                );
                collector.push(SnapshotProcessDeltaKind::Removed, removed);
                let added = process_row(
                    SnapshotProcessDeltaKind::Added,
                    &target.source.host,
                    None,
                    Some(target_process),
                );
                collector.push(SnapshotProcessDeltaKind::Added, added);
            }
        }
        for (_, process) in base_entries {
            let row = process_row(
                SnapshotProcessDeltaKind::Removed,
                &base.source.host,
                Some(process),
                None,
            );
            collector.push(SnapshotProcessDeltaKind::Removed, row);
        }
        for (_, process) in target_entries {
            let row = process_row(
                SnapshotProcessDeltaKind::Added,
                &target.source.host,
                None,
                Some(process),
            );
            collector.push(SnapshotProcessDeltaKind::Added, row);
        }
    }
    collector
}
