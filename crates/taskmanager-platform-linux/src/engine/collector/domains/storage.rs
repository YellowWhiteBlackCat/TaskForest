//! Storage system-telemetry domain collector.
//!
//! Owns `LinuxStorageTelemetryCollector`, which holds disk discovery, SMART,
//! rates, lifecycle, and generation-bound command-target publication.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use sysinfo::Disks;
use taskforest_core::{
    DEFAULT_DEVICE_ABSENCE_RETENTION_MS, DeviceId, DeviceLifecycleRegistry, DeviceRefreshOutcome,
    DiskDiscardReadout, DiskMetrics, FailureKind, SourceOutcome, SourceStatus,
    StorageTelemetryObservation,
};

use super::{
    LinuxSystemDomainCollector, ProviderStateTracker, SourceQuality, device_quality,
    lifecycle_snapshot, sysinfo_failure,
};
use crate::engine::collector::DiskCollectionState;
use crate::engine::collector::disks::{DiskScalarState, collect_storage_domain};
use crate::engine::collector::lifecycle::{prune_map, reconcile_discovered_devices};
use crate::engine::storage_target::{
    StorageTargetRegistry, StorageTargetResolver, storage_identity_metadata_outcome,
};

/// Storage-only collector owning discovery, SMART, rates, lifecycle, and
/// generation-bound command-target publication.
pub(crate) struct LinuxStorageTelemetryCollector {
    /// `None` when sysinfo could not open its OS handles at construction.
    disks: Option<Disks>,
    construction_failure: Option<FailureKind>,
    sysfs_root: PathBuf,
    tick: u32,
    state: DiskCollectionState,
    lifecycles: DeviceLifecycleRegistry,
    provider_states: ProviderStateTracker,
    scalar_state: DiskScalarState,
    last_value: Option<(Vec<DiskMetrics>, u64)>,
    last_disk_discards: Vec<DiskDiscardReadout>,
    target_registry: StorageTargetRegistry,
}

impl LinuxStorageTelemetryCollector {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::with_sysfs_root(PathBuf::from("/sys/class/block"))
    }

    fn with_sysfs_root(sysfs_root: PathBuf) -> Self {
        let (disks, construction_failure) = match Disks::new() {
            Ok(disks) => (Some(disks), None),
            Err(error) => (None, Some(sysinfo_failure(&error))),
        };
        Self {
            disks,
            construction_failure,
            sysfs_root,
            tick: 0,
            state: DiskCollectionState::new(),
            lifecycles: DeviceLifecycleRegistry::new(DEFAULT_DEVICE_ABSENCE_RETENTION_MS),
            provider_states: ProviderStateTracker::default(),
            scalar_state: DiskScalarState::default(),
            last_value: None,
            last_disk_discards: Vec::new(),
            target_registry: StorageTargetRegistry::new(),
        }
    }

    #[must_use]
    pub(crate) fn target_resolver(&self) -> StorageTargetResolver {
        self.target_registry.resolver()
    }

    pub(crate) fn observe(&mut self, now: Instant, now_ms: u64) -> StorageTelemetryObservation {
        <Self as LinuxSystemDomainCollector>::observe(self, now, now_ms)
    }

    fn reset_absent_devices(&mut self, device_ids: &[DeviceId]) {
        let absent_ids = device_ids.iter().collect::<HashSet<_>>();
        let absent_names = self
            .state
            .identity_cache
            .iter()
            .filter_map(|(name, id)| absent_ids.contains(id).then_some(name.clone()))
            .collect::<HashSet<_>>();
        self.state
            .stats
            .retain(|name, _| !absent_names.contains(name));
        prune_map(&mut self.state.smart_cache, device_ids);
        prune_map(&mut self.state.smart_source_cache, device_ids);
    }

    fn expire_devices(&mut self, device_ids: &[DeviceId]) {
        self.reset_absent_devices(device_ids);
        self.scalar_state.expire(device_ids);
        let expired_ids = device_ids.iter().collect::<HashSet<_>>();
        self.state
            .identity_cache
            .retain(|_, id| !expired_ids.contains(id));
    }
}

fn reset_reappeared_smart_facts(
    state: &mut DiskCollectionState,
    metrics: &mut [DiskMetrics],
    reappeared: &[DeviceId],
) {
    if reappeared.is_empty() {
        return;
    }
    let reappeared = reappeared
        .iter()
        .map(DeviceId::as_str)
        .collect::<HashSet<_>>();
    for disk in metrics
        .iter_mut()
        .filter(|disk| reappeared.contains(disk.device_id.as_str()))
    {
        // Collection precedes lifecycle reconciliation. Remove the previous
        // generation's capability immediately and force a fresh observation.
        disk.smart_self_test_capabilities = Default::default();
    }
    state
        .smart_cache
        .retain(|identity, _| !reappeared.contains(identity.as_str()));
    state
        .smart_source_cache
        .retain(|identity, _| !reappeared.contains(identity.as_str()));
}

impl Default for LinuxStorageTelemetryCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxSystemDomainCollector for LinuxStorageTelemetryCollector {
    type Observation = StorageTelemetryObservation;

    fn observe(&mut self, now: Instant, now_ms: u64) -> Self::Observation {
        let Some(disks) = self.disks.as_mut() else {
            let failure = self
                .construction_failure
                .unwrap_or(FailureKind::ProviderFault);
            return StorageTelemetryObservation::unavailable(
                failure,
                vec![SourceStatus {
                    provider: crate::engine::collector::disks::SYSINFO_MOUNTS_PROVIDER,
                    outcome: SourceOutcome::Unavailable(failure),
                    item_count: 0,
                }],
                Vec::new(),
                lifecycle_snapshot(&self.lifecycles),
            )
            .with_disk_discards(self.last_disk_discards.clone());
        };
        disks.refresh(true);
        self.tick = self.tick.wrapping_add(1);
        let snapshot = collect_storage_domain(
            disks,
            Path::new(&self.sysfs_root),
            &mut self.state,
            self.tick,
            now,
            now_ms,
        );
        let discovery = snapshot.discovery().clone();
        let discovered_devices = snapshot.discovered_devices().to_vec();
        let refresh = DeviceRefreshOutcome::from_discovery_outcome(discovery.outcome);
        let mut metrics = snapshot.value;
        let lifecycle_delta = reconcile_discovered_devices(
            &mut self.lifecycles,
            &mut metrics,
            &discovered_devices,
            refresh,
            now_ms,
        );
        reset_reappeared_smart_facts(&mut self.state, &mut metrics, &lifecycle_delta.reappeared);
        self.reset_absent_devices(&lifecycle_delta.newly_absent);
        self.scalar_state
            .reset_generations(&lifecycle_delta.reappeared);
        self.scalar_state.reconcile(&mut metrics);
        for disk in &mut metrics {
            for partition in &mut disk.partitions {
                partition.parent_device_id = disk.device_id.clone();
                partition.device_generation = disk.device_generation;
            }
        }
        self.expire_devices(&lifecycle_delta.expired);

        self.target_registry.publish(
            &metrics,
            discovery.outcome,
            storage_identity_metadata_outcome(&snapshot.enrichments),
        );
        let mut sources = Vec::with_capacity(snapshot.enrichments.len().saturating_add(1));
        sources.push(discovery.clone());
        sources.extend(snapshot.enrichments);
        let provider_states = self.provider_states.observe(&sources, now_ms);
        let lifecycles = lifecycle_snapshot(&self.lifecycles);
        let discards = collect_disk_discards(&self.sysfs_root);

        let quality = device_quality(discovery.outcome, !discovered_devices.is_empty(), &sources);
        match quality {
            SourceQuality::Current => {
                self.last_value = Some((metrics.clone(), now_ms));
                self.last_disk_discards.clone_from(&discards);
                StorageTelemetryObservation::current(
                    metrics,
                    now_ms,
                    sources,
                    provider_states,
                    lifecycles,
                )
                .with_disk_discards(discards)
            }
            SourceQuality::Partial(failure) => {
                self.last_value = Some((metrics.clone(), now_ms));
                self.last_disk_discards.clone_from(&discards);
                StorageTelemetryObservation::partial(
                    metrics,
                    now_ms,
                    failure,
                    sources,
                    provider_states,
                    lifecycles,
                )
                .with_disk_discards(discards)
            }
            SourceQuality::Unavailable(failure) => self.last_value.as_ref().map_or_else(
                || {
                    StorageTelemetryObservation::unavailable(
                        failure,
                        sources.clone(),
                        provider_states.clone(),
                        lifecycles.clone(),
                    )
                    .with_disk_discards(self.last_disk_discards.clone())
                },
                |(last_value, last_success_ms)| {
                    StorageTelemetryObservation::stale(
                        last_value.clone(),
                        *last_success_ms,
                        failure,
                        sources.clone(),
                        provider_states.clone(),
                        lifecycles.clone(),
                    )
                    .with_disk_discards(self.last_disk_discards.clone())
                },
            ),
        }
    }
}

/// Upper bound on discard readouts carried by one observation.
const MAX_DISK_DISCARDS: usize = 64;

/// Read per-device discard capability from every whole block device
/// under the sysfs block root (`queue/discard_granularity` and
/// `queue/discard_max_bytes`). Partitions (marked by their
/// `partition` file) are skipped — the parent device is the
/// capability owner. Devices exposing neither file contribute no
/// readout; values are carried verbatim.
fn collect_disk_discards(sysfs_root: &Path) -> Vec<DiskDiscardReadout> {
    let Ok(entries) = std::fs::read_dir(sysfs_root) else {
        return Vec::new();
    };
    let mut readouts = Vec::new();
    for entry in entries.flatten() {
        let device_dir = entry.path();
        if device_dir.join("partition").exists() {
            continue;
        }
        let read_u64 = |file: &str| {
            std::fs::read_to_string(device_dir.join("queue").join(file))
                .map(|text| text.trim().parse::<u64>().ok())
                .ok()
                .flatten()
        };
        let (Some(granularity_bytes), Some(max_bytes)) = (
            read_u64("discard_granularity"),
            read_u64("discard_max_bytes"),
        ) else {
            continue;
        };
        readouts.push(DiskDiscardReadout {
            device: entry.file_name().to_string_lossy().into_owned(),
            granularity_bytes,
            max_bytes,
        });
    }
    readouts.sort_by(|left, right| left.device.cmp(&right.device));
    readouts.truncate(MAX_DISK_DISCARDS);
    readouts
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_collector_domains_storage_tests.rs"]
mod tests;
