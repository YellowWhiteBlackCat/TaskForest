//! Storage capacity and inode depletion-rate projections over owned facts.
//!
//! The tracker consumes observed capacity/used samples from the existing
//! storage-health inode owner and disk-partition space owner. A countdown is
//! produced only from two strictly ordered samples with the same capacity and
//! a positive consumption rate; a first sample, clock rollback, capacity
//! change, stable usage, or invalid sample never fabricates a countdown.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::metrics::{DiskMetrics, DiskPartition};
use crate::core::storage_health::{FilesystemHealth, FilesystemHealthSnapshot};

/// Maximum mount histories retained by one shell tracker.
pub const MAX_TRACKED_DEPLETION_MOUNTS: usize = 64;

/// One observed usage sample for one axis (space bytes or inode count).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageConsumptionSample {
    pub used: u64,
    pub capacity: u64,
    pub observed_at_ms: u64,
}

impl StorageConsumptionSample {
    #[must_use]
    const fn is_valid(self) -> bool {
        self.capacity > 0 && self.used <= self.capacity
    }
}

/// One axis's current usage plus its observed depletion projection.
///
/// `rate_per_hour` is `None` until two valid samples with the same capacity
/// and increasing timestamps have been observed; `hours_remaining` is present
/// only when that rate is strictly positive. A measured zero or negative rate
/// stays `Some(..)` so callers can distinguish stable filesystems from
/// uncollected history.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StorageAxisDepletion {
    pub used: u64,
    pub capacity: u64,
    pub observed_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_per_hour: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hours_remaining: Option<f64>,
}

impl StorageAxisDepletion {
    /// Remaining bytes or inodes at the current sample.
    #[must_use]
    pub const fn remaining(self) -> u64 {
        self.capacity.saturating_sub(self.used)
    }
}

/// Space and inode depletion projections for one mount point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct StorageDepletionProjection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<StorageAxisDepletion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inodes: Option<StorageAxisDepletion>,
}

/// One mount's current observations fed to the tracker on a refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageDepletionObservation {
    pub mount_point: String,
    pub space: Option<StorageConsumptionSample>,
    pub inodes: Option<StorageConsumptionSample>,
}

/// Project one axis from an optional previous sample and the current sample.
///
/// Returns `None` when the current sample is invalid. A previous sample with
/// a different capacity is ignored so a grown or replaced filesystem cannot
/// inherit the old consumption slope.
#[must_use]
pub fn project_storage_axis(
    previous: Option<StorageConsumptionSample>,
    current: StorageConsumptionSample,
) -> Option<StorageAxisDepletion> {
    if !current.is_valid() {
        return None;
    }
    let mut rate_per_hour = None;
    let mut hours_remaining = None;
    if let Some(previous) = previous.filter(|previous| {
        previous.is_valid()
            && previous.capacity == current.capacity
            && previous.observed_at_ms < current.observed_at_ms
    }) {
        let elapsed_hours = (current.observed_at_ms - previous.observed_at_ms) as f64 / 3_600_000.0;
        let rate = (current.used as f64 - previous.used as f64) / elapsed_hours;
        if rate.is_finite() {
            rate_per_hour = Some(rate);
            if rate > 0.0 {
                hours_remaining = Some(current.capacity.saturating_sub(current.used) as f64 / rate);
            }
        }
    }
    Some(StorageAxisDepletion {
        used: current.used,
        capacity: current.capacity,
        observed_at_ms: current.observed_at_ms,
        rate_per_hour,
        hours_remaining,
    })
}

#[derive(Debug, Clone, Default)]
struct AxisHistory {
    last: Option<StorageConsumptionSample>,
    projection: Option<StorageAxisDepletion>,
}

impl AxisHistory {
    fn observe(&mut self, sample: StorageConsumptionSample) {
        if !sample.is_valid() {
            self.clear();
            return;
        }
        match self.last {
            Some(last) if sample.observed_at_ms > last.observed_at_ms => {
                self.projection = project_storage_axis(Some(last), sample);
                self.last = Some(sample);
            }
            Some(last) if sample.observed_at_ms < last.observed_at_ms => {}
            Some(_) => {}
            None => {
                self.projection = project_storage_axis(None, sample);
                self.last = Some(sample);
            }
        }
    }

    fn clear(&mut self) {
        self.last = None;
        self.projection = None;
    }
}

#[derive(Debug, Clone, Default)]
struct MountHistory {
    space: AxisHistory,
    inodes: AxisHistory,
}

/// Bounded cross-refresh tracker for storage depletion projections.
#[derive(Debug, Clone, Default)]
pub struct StorageDepletionTracker {
    mounts: BTreeMap<String, MountHistory>,
}

impl StorageDepletionTracker {
    /// Fold one mount observation into the tracked history.
    ///
    /// A missing axis clears that axis's history so an unavailable source can
    /// never keep a stale countdown alive. Duplicate and older timestamps are
    /// ignored; new mounts beyond the bound are dropped deterministically.
    pub fn observe(&mut self, observation: &StorageDepletionObservation) {
        if observation.mount_point.is_empty() {
            return;
        }
        if self.mounts.len() >= MAX_TRACKED_DEPLETION_MOUNTS
            && !self.mounts.contains_key(&observation.mount_point)
        {
            return;
        }
        let entry = self
            .mounts
            .entry(observation.mount_point.clone())
            .or_default();
        match observation.space {
            Some(sample) => entry.space.observe(sample),
            None => entry.space.clear(),
        }
        match observation.inodes {
            Some(sample) => entry.inodes.observe(sample),
            None => entry.inodes.clear(),
        }
        if entry.space.projection.is_none() && entry.inodes.projection.is_none() {
            self.mounts.remove(&observation.mount_point);
        }
    }

    /// Replace the tracked observations with one refresh's active mounts,
    /// dropping mounts that disappeared from the provider inventory.
    pub fn replace_observations(&mut self, observations: &[StorageDepletionObservation]) {
        let active: BTreeSet<&str> = observations
            .iter()
            .map(|observation| observation.mount_point.as_str())
            .collect();
        for observation in observations {
            self.observe(observation);
        }
        self.mounts
            .retain(|mount_point, _| active.contains(mount_point.as_str()));
    }

    /// Return the current projections for one mount point.
    #[must_use]
    pub fn projection_for(&self, mount_point: &Path) -> Option<StorageDepletionProjection> {
        let key = mount_point.to_string_lossy();
        let history = self.mounts.get(key.as_ref())?;
        let projection = StorageDepletionProjection {
            space: history.space.projection,
            inodes: history.inodes.projection,
        };
        (projection.space.is_some() || projection.inodes.is_some()).then_some(projection)
    }
}

/// Build one tracker observation per filesystem from the owned storage-health
/// and disk-space facts. Space resolves through the single matching partition
/// or mount-scoped disk (never an ambiguous or physical-parent rollup); inodes
/// come from the filesystem's own statvfs-derived fields and success instant.
#[must_use]
pub fn storage_depletion_observations(
    filesystems: &FilesystemHealthSnapshot,
    disks: &[DiskMetrics],
) -> Vec<StorageDepletionObservation> {
    filesystems
        .filesystems
        .iter()
        .map(|filesystem| StorageDepletionObservation {
            mount_point: filesystem.mount_point.to_string_lossy().into_owned(),
            space: filesystem_space_sample(filesystem, disks),
            inodes: filesystem_inode_sample(filesystem),
        })
        .collect()
}

fn filesystem_inode_sample(filesystem: &FilesystemHealth) -> Option<StorageConsumptionSample> {
    let sample = StorageConsumptionSample {
        used: filesystem.inode_used?,
        capacity: filesystem.inode_total?,
        observed_at_ms: filesystem.state.last_success_ms?,
    };
    sample.is_valid().then_some(sample)
}

fn filesystem_space_sample(
    filesystem: &FilesystemHealth,
    disks: &[DiskMetrics],
) -> Option<StorageConsumptionSample> {
    let mut partitions = disks
        .iter()
        .flat_map(|disk| disk.partitions.iter())
        .filter(|partition| mount_matches(&partition.mount_point, &filesystem.mount_point));
    if let Some(first) = partitions.next() {
        if partitions.next().is_some() {
            return None;
        }
        return partition_space_sample(first);
    }
    let mut volumes = disks.iter().filter(|disk| {
        disk.partitions.is_empty() && mount_matches(&disk.mount_point, &filesystem.mount_point)
    });
    let volume = volumes.next()?;
    if volumes.next().is_some() {
        return None;
    }
    disk_space_sample(volume)
}

fn mount_matches(mount_point: &str, target: &Path) -> bool {
    !mount_point.trim().is_empty() && Path::new(mount_point) == target
}

fn partition_space_sample(partition: &DiskPartition) -> Option<StorageConsumptionSample> {
    if partition.mount_point.trim().is_empty() {
        return None;
    }
    let observations = partition.scalar_observations();
    let sample = StorageConsumptionSample {
        used: *observations.used_bytes.current_value()?,
        capacity: *observations.capacity_bytes.current_value()?,
        observed_at_ms: observations.used_bytes.last_success_ms()?,
    };
    (observations.capacity_bytes.last_success_ms()? == sample.observed_at_ms && sample.is_valid())
        .then_some(sample)
}

fn disk_space_sample(disk: &DiskMetrics) -> Option<StorageConsumptionSample> {
    let observations = disk.scalar_observations();
    let capacity = *observations.capacity_bytes.current_value()?;
    let free = *observations.available_bytes.current_value()?;
    let observed_at_ms = observations.capacity_bytes.last_success_ms()?;
    if observations.available_bytes.last_success_ms()? != observed_at_ms || free > capacity {
        return None;
    }
    let sample = StorageConsumptionSample {
        used: capacity - free,
        capacity,
        observed_at_ms,
    };
    sample.is_valid().then_some(sample)
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_storage_depletion_tests.rs"]
mod tests;
