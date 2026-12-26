//! Platform-neutral storage pool topology facts (RAID/LVM/ZFS/Btrfs).
//!
//! A storage pool describes how one logical array groups member block
//! devices, each member's observed role/status, an in-progress rebuild or
//! resync percentage when the kernel reports one, and the degraded verdict.
//! Unobserved values stay `None` rather than being inferred from device count.

use serde::{Deserialize, Serialize};

use crate::core::device_state::DeviceState;

/// Maximum members retained for one storage pool row.
pub const MAX_STORAGE_POOL_MEMBERS: usize = 64;

/// Technology family that owns a storage pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoragePoolKind {
    Raid,
    Lvm,
    Zfs,
    Btrfs,
}

impl StoragePoolKind {
    /// Stable machine token for diagnostics and serialization.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Raid => "raid",
            Self::Lvm => "lvm",
            Self::Zfs => "zfs",
            Self::Btrfs => "btrfs",
        }
    }
}

/// Observed role/state of one member device in a storage pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoragePoolMemberStatus {
    Online,
    Failed,
    Spare,
    Recovering,
    Missing,
    Unknown,
}

impl StoragePoolMemberStatus {
    /// Stable machine token for diagnostics and serialization.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Failed => "failed",
            Self::Spare => "spare",
            Self::Recovering => "recovering",
            Self::Missing => "missing",
            Self::Unknown => "unknown",
        }
    }
}

/// One member block device belonging to a storage pool.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StoragePoolMember {
    pub device: String,
    pub status: StoragePoolMemberStatus,
}

/// One observed storage pool topology.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoragePoolTopology {
    /// Stable pool identity (kernel array name, filesystem UUID, or mapper id).
    pub id: String,
    pub kind: StoragePoolKind,
    /// Human-facing pool label (filesystem label, array name, or mapper name).
    pub label: String,
    /// Array/volume level when the platform reports one (for example `raid1`).
    #[serde(default)]
    pub level: Option<String>,
    /// Member devices with their observed status.
    #[serde(default)]
    pub members: Vec<StoragePoolMember>,
    /// Active rebuild/resync/reshape percentage in `0.0..=100.0`, when observed.
    #[serde(default)]
    pub rebuild_percent: Option<f32>,
    /// Whether the platform reported the pool degraded; `None` when unobserved.
    #[serde(default)]
    pub degraded: Option<bool>,
    /// Provider state for this pool observation.
    pub state: DeviceState,
}

impl StoragePoolTopology {
    /// Number of members whose observed status is not online.
    #[must_use]
    pub fn unhealthy_member_count(&self) -> usize {
        self.members
            .iter()
            .filter(|member| member.status != StoragePoolMemberStatus::Online)
            .count()
    }
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_storage_pool_tests.rs"]
mod tests;
