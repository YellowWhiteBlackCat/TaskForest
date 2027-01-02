//! Service-set matching and bounded service delta rows for snapshot
//! differentials.

use std::collections::{BTreeMap, BTreeSet};

use crate::core::services::ServiceItem;

use super::types::{
    MAX_SNAPSHOT_DIFF_SERVICE_ROWS, SnapshotEndpoint, SnapshotServiceDelta,
    SnapshotServiceDeltaKind,
};

fn service_key(service: &ServiceItem) -> String {
    if service.id.as_str().is_empty() {
        service.name.clone()
    } else {
        service.id.as_str().to_owned()
    }
}

fn service_row(
    kind: SnapshotServiceDeltaKind,
    host: &str,
    service: &ServiceItem,
    base: Option<&ServiceItem>,
    target: Option<&ServiceItem>,
) -> SnapshotServiceDelta {
    SnapshotServiceDelta {
        kind,
        host: host.to_owned(),
        service_id: service_key(service),
        name: service.name.clone(),
        base_status: base.map(|item| item.status.as_str().to_owned()),
        target_status: target.map(|item| item.status.as_str().to_owned()),
    }
}

pub(super) struct ServiceDeltaCollector {
    pub(super) added: usize,
    pub(super) removed: usize,
    pub(super) changed: usize,
    pub(super) rows: Vec<SnapshotServiceDelta>,
    pub(super) truncated: bool,
}

impl ServiceDeltaCollector {
    fn push(&mut self, kind: SnapshotServiceDeltaKind, row: SnapshotServiceDelta) {
        match kind {
            SnapshotServiceDeltaKind::Added => self.added += 1,
            SnapshotServiceDeltaKind::Removed => self.removed += 1,
            SnapshotServiceDeltaKind::Changed => self.changed += 1,
        }
        if self.rows.len() < MAX_SNAPSHOT_DIFF_SERVICE_ROWS {
            self.rows.push(row);
        } else {
            self.truncated = true;
        }
    }
}

pub(super) fn service_deltas(
    base: &SnapshotEndpoint<'_>,
    target: &SnapshotEndpoint<'_>,
) -> ServiceDeltaCollector {
    let mut collector = ServiceDeltaCollector {
        added: 0,
        removed: 0,
        changed: 0,
        rows: Vec::new(),
        truncated: false,
    };
    let (Some(base_services), Some(target_services)) = (base.services, target.services) else {
        return collector;
    };
    let base_map: BTreeMap<String, &ServiceItem> = base_services
        .iter()
        .map(|service| (service_key(service), service))
        .collect();
    let target_map: BTreeMap<String, &ServiceItem> = target_services
        .iter()
        .map(|service| (service_key(service), service))
        .collect();
    let keys: BTreeSet<String> = base_map.keys().chain(target_map.keys()).cloned().collect();
    for key in keys {
        match (base_map.get(&key).copied(), target_map.get(&key).copied()) {
            (None, Some(target_service)) => {
                let row = service_row(
                    SnapshotServiceDeltaKind::Added,
                    &target.source.host,
                    target_service,
                    None,
                    Some(target_service),
                );
                collector.push(SnapshotServiceDeltaKind::Added, row);
            }
            (Some(base_service), None) => {
                let row = service_row(
                    SnapshotServiceDeltaKind::Removed,
                    &base.source.host,
                    base_service,
                    Some(base_service),
                    None,
                );
                collector.push(SnapshotServiceDeltaKind::Removed, row);
            }
            (Some(base_service), Some(target_service)) => {
                if base_service.status == target_service.status
                    && base_service.active_state == target_service.active_state
                    && base_service.name == target_service.name
                {
                    continue;
                }
                let row = service_row(
                    SnapshotServiceDeltaKind::Changed,
                    &target.source.host,
                    target_service,
                    Some(base_service),
                    Some(target_service),
                );
                collector.push(SnapshotServiceDeltaKind::Changed, row);
            }
            (None, None) => {}
        }
    }
    collector
}
