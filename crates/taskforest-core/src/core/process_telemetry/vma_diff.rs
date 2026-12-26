//! Virtual-memory address-space snapshot diffing and bounded tracking.
//!
//! The comparison is a pure fold over two already-collected
//! [`ProcessMemoryMaps`] snapshots of the same process identity. A region is
//! matched by its exact mapping identity (address range, file offset, inode,
//! and pathname); a matching region whose permission bits changed is a
//! permission mutation, an unmatched current region is newly mapped, and an
//! unmatched previous region was released. A truncated snapshot never claims
//! a complete comparison.

use serde::{Deserialize, Serialize};

use crate::core::device_state::DeviceStatus;

use super::{MemoryRegion, ProcessIdentity, ProcessMemoryMaps};

/// One region's permission bits (`rwxp` / `rwxs` shape).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VmaPermissions {
    pub readable: bool,
    pub writable: bool,
    pub executable: bool,
    pub shared: bool,
}

impl VmaPermissions {
    /// Permission bits of one memory region.
    #[must_use]
    pub const fn from_region(region: &MemoryRegion) -> Self {
        Self {
            readable: region.readable,
            writable: region.writable,
            executable: region.executable,
            shared: region.shared,
        }
    }
}

/// A mapping whose permission bits changed between the two snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmaPermissionMutation {
    /// The current region with its new permission bits.
    pub region: MemoryRegion,
    /// The permission bits the matching region carried previously.
    pub previous_permissions: VmaPermissions,
}

/// Typed comparison of two VMA snapshots of one process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VmaSnapshotDiff {
    /// Regions present now that were absent in the previous snapshot.
    pub added: Vec<MemoryRegion>,
    /// Previously mapped regions whose permission bits changed.
    pub permission_mutations: Vec<VmaPermissionMutation>,
    /// Regions present previously that are absent now.
    pub released: Vec<MemoryRegion>,
    /// `true` only when neither snapshot reported truncated regions.
    pub complete: bool,
}

impl VmaSnapshotDiff {
    /// Whether the comparison found no difference among observed regions.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.permission_mutations.is_empty() && self.released.is_empty()
    }

    /// Total observed differences across the three change kinds.
    #[must_use]
    pub fn total_changes(&self) -> usize {
        self.added
            .len()
            .saturating_add(self.permission_mutations.len())
            .saturating_add(self.released.len())
    }
}

/// State of the current target's VMA comparison history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum VmaSnapshotState {
    /// One same-identity snapshot has been observed; a second is required
    /// before a diff can be claimed.
    BaselineOnly,
    /// Two same-identity snapshots were compared.
    Compared(VmaSnapshotDiff),
}

fn same_mapping_identity(left: &MemoryRegion, right: &MemoryRegion) -> bool {
    left.start == right.start
        && left.end == right.end
        && left.file_offset == right.file_offset
        && left.inode == right.inode
        && left.pathname == right.pathname
}

/// Compare two VMA snapshots of the same process.
#[must_use]
pub fn diff_vma_snapshots(
    previous: &ProcessMemoryMaps,
    current: &ProcessMemoryMaps,
) -> VmaSnapshotDiff {
    let mut previous_matched = vec![false; previous.regions.len()];
    let mut added = Vec::new();
    let mut permission_mutations = Vec::new();
    for region in &current.regions {
        let matched = previous
            .regions
            .iter()
            .enumerate()
            .find(|(index, previous_region)| {
                !previous_matched[*index] && same_mapping_identity(previous_region, region)
            });
        let Some((index, previous_region)) = matched else {
            added.push(region.clone());
            continue;
        };
        previous_matched[index] = true;
        let previous_permissions = VmaPermissions::from_region(previous_region);
        if previous_permissions != VmaPermissions::from_region(region) {
            permission_mutations.push(VmaPermissionMutation {
                region: region.clone(),
                previous_permissions,
            });
        }
    }
    let released = previous
        .regions
        .iter()
        .zip(previous_matched)
        .filter_map(|(region, matched)| (!matched).then_some(region.clone()))
        .collect();
    VmaSnapshotDiff {
        added,
        permission_mutations,
        released,
        complete: previous.truncated_count == 0 && current.truncated_count == 0,
    }
}

/// Bounded single-target tracker keeping the previous snapshot so successive
/// observations of the same process identity compare honestly. A different
/// identity (selection change or PID reuse) resets the baseline instead of
/// comparing two unrelated address spaces.
#[derive(Debug, Clone, Default)]
pub struct VmaSnapshotTracker {
    identity: Option<ProcessIdentity>,
    previous: Option<ProcessMemoryMaps>,
    state: Option<VmaSnapshotState>,
}

impl VmaSnapshotTracker {
    /// Observe one memory-map snapshot for `identity`.
    ///
    /// Returns `None` and clears history when the snapshot is not healthy or
    /// carries no success instant. Duplicate and older timestamps keep the
    /// existing comparison state. A new identity or newer timestamp folds a
    /// fresh baseline or diff.
    pub fn observe(
        &mut self,
        identity: ProcessIdentity,
        maps: &ProcessMemoryMaps,
    ) -> Option<VmaSnapshotState> {
        let Some(observed_at_ms) = maps.state.last_success_ms else {
            self.reset();
            return None;
        };
        if maps.state.status != DeviceStatus::Healthy {
            self.reset();
            return None;
        }
        if self.identity != Some(identity) {
            self.identity = Some(identity);
            self.previous = Some(maps.clone());
            self.state = Some(VmaSnapshotState::BaselineOnly);
            return self.state.clone();
        }
        let previous = self.previous.as_ref()?;
        let previous_at_ms = previous.state.last_success_ms.unwrap_or(observed_at_ms);
        if observed_at_ms <= previous_at_ms {
            return self.state.clone();
        }
        let diff = diff_vma_snapshots(previous, maps);
        self.previous = Some(maps.clone());
        self.state = Some(VmaSnapshotState::Compared(diff));
        self.state.clone()
    }

    /// Current comparison state for the last observed identity.
    #[must_use]
    pub fn state(&self) -> Option<&VmaSnapshotState> {
        self.state.as_ref()
    }

    /// Drop the tracked baseline and comparison state.
    pub fn reset(&mut self) {
        self.identity = None;
        self.previous = None;
        self.state = None;
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_vma_diff_tests.rs"]
mod tests;
