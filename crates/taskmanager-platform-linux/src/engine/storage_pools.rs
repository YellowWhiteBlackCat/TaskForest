//! Linux storage pool topology collection (MD RAID, Btrfs, LVM).
//!
//! Reads `/proc/mdstat` and sysfs (`/sys/fs/btrfs`, `/sys/block/dm-*`) without
//! privileged commands. Missing sources produce no rows; every recorded
//! member, rebuild percentage, and degraded verdict is observed truth.

use std::path::{Path, PathBuf};

use taskforest_core::core::device_state::{DeviceState, DeviceStatus};
use taskforest_core::core::storage_pool::{
    MAX_STORAGE_POOL_MEMBERS, StoragePoolKind, StoragePoolMember, StoragePoolMemberStatus,
    StoragePoolTopology,
};

/// Collect storage pools from the supplied procfs/sysfs roots.
#[must_use]
pub fn collect_storage_pools(
    sys_fs_root: &Path,
    sys_block_root: &Path,
    mdstat_path: &Path,
    now_ms: u64,
) -> Vec<StoragePoolTopology> {
    let mut pools = std::fs::read_to_string(mdstat_path)
        .map(|text| parse_mdstat_pools(&text, now_ms))
        .unwrap_or_default();
    pools.extend(collect_btrfs_pools(sys_fs_root, now_ms));
    pools.extend(collect_lvm_pools(sys_block_root, now_ms));
    pools
}

#[derive(Debug)]
struct RawMdArray {
    name: String,
    header: String,
    continuation: String,
    inactive: bool,
    now_ms: u64,
}

/// Parse `/proc/mdstat` array blocks into RAID pool topologies.
#[must_use]
pub fn parse_mdstat_pools(text: &str, now_ms: u64) -> Vec<StoragePoolTopology> {
    let mut pools = Vec::new();
    let mut current: Option<RawMdArray> = None;
    for line in text.lines() {
        if line.starts_with(char::is_whitespace) {
            if let Some(array) = current.as_mut() {
                array.continuation.push_str(line);
                array.continuation.push('\n');
            }
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        if let Some(array) = current.take()
            && let Some(pool) = finish_md_array(array)
        {
            pools.push(pool);
        }
        let Some((name, rest)) = line.split_once(" : ") else {
            continue;
        };
        let name = name.trim();
        if !name.starts_with("md") || name.is_empty() {
            continue;
        }
        current = Some(RawMdArray {
            name: name.to_owned(),
            header: rest.to_owned(),
            continuation: String::new(),
            inactive: rest.split_whitespace().any(|token| token == "inactive"),
            now_ms,
        });
    }
    if let Some(array) = current.take()
        && let Some(pool) = finish_md_array(array)
    {
        pools.push(pool);
    }
    pools
}

fn finish_md_array(array: RawMdArray) -> Option<StoragePoolTopology> {
    let tokens: Vec<&str> = array.header.split_whitespace().collect();
    let level = tokens
        .iter()
        .find(|token| {
            token.starts_with("raid") || matches!(**token, "linear" | "multipath" | "container")
        })
        .map(|token| (*token).to_owned());
    let mut members: Vec<StoragePoolMember> = tokens
        .iter()
        .filter_map(|token| parse_md_member(token))
        .collect();
    members.truncate(MAX_STORAGE_POOL_MEMBERS);
    let mut rebuild_percent = None;
    let mut degraded = None;
    if let Some(percent) = parse_md_rebuild_percent(&array.continuation) {
        rebuild_percent = Some(percent);
    }
    if let Some(state) = parse_md_state_bracket(&array.continuation) {
        degraded = Some(state.contains('_'));
    }
    if degraded.is_none()
        && members
            .iter()
            .any(|m| m.status == StoragePoolMemberStatus::Failed)
    {
        degraded = Some(true);
    }
    if degraded.is_none() && array.inactive {
        degraded = Some(true);
    }
    let state = if array.inactive {
        DeviceState::default().transition(DeviceStatus::Stale, array.now_ms)
    } else {
        DeviceState::healthy(array.now_ms)
    };
    Some(StoragePoolTopology {
        id: array.name.clone(),
        kind: StoragePoolKind::Raid,
        label: array.name,
        level,
        members,
        rebuild_percent,
        degraded,
        state,
    })
}

fn parse_md_member(token: &str) -> Option<StoragePoolMember> {
    let open = token.find('[')?;
    let device = token.get(..open)?;
    let close_offset = token.get(open..)?.find(']')?;
    let close = open + close_offset;
    if device.is_empty() {
        return None;
    }
    let flags = token.get(close + 1..).unwrap_or("");
    let status = if flags.contains("(F)") || device == "missing" {
        StoragePoolMemberStatus::Failed
    } else if flags.contains("(S)") {
        StoragePoolMemberStatus::Spare
    } else if flags.contains("(R)") {
        StoragePoolMemberStatus::Recovering
    } else {
        StoragePoolMemberStatus::Online
    };
    Some(StoragePoolMember {
        device: device.to_owned(),
        status,
    })
}

fn parse_md_state_bracket(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let Some(inner) = token
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
        else {
            continue;
        };
        if !inner.is_empty() && inner.chars().all(|ch| ch == 'U' || ch == '_') {
            return Some(inner.to_owned());
        }
    }
    None
}

fn parse_md_rebuild_percent(text: &str) -> Option<f32> {
    let active = text.lines().any(|line| {
        line.contains("recovery =") || line.contains("resync =") || line.contains("reshape =")
    });
    if !active {
        return None;
    }
    for token in text.split_whitespace() {
        let Some(value) = token.strip_suffix('%') else {
            continue;
        };
        let Some(value) = value.parse::<f32>().ok() else {
            continue;
        };
        if value.is_finite() && (0.0..=100.0).contains(&value) {
            return Some(value);
        }
    }
    None
}

fn collect_btrfs_pools(sys_fs_root: &Path, now_ms: u64) -> Vec<StoragePoolTopology> {
    let root = sys_fs_root.join("btrfs");
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut directories: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    directories.sort();
    let mut pools = Vec::new();
    for directory in directories {
        let Some(id) = directory
            .file_name()
            .and_then(|name| name.to_str())
            .map(ToOwned::to_owned)
        else {
            continue;
        };
        let label = std::fs::read_to_string(directory.join("label"))
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| id.clone());
        let mut members: Vec<StoragePoolMember> = std::fs::read_dir(directory.join("devices"))
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .map(|device| StoragePoolMember {
                        device,
                        status: StoragePoolMemberStatus::Online,
                    })
                    .collect()
            })
            .unwrap_or_default();
        members.sort_by(|left, right| left.device.cmp(&right.device));
        members.truncate(MAX_STORAGE_POOL_MEMBERS);
        if members.is_empty() {
            continue;
        }
        let degraded = read_btrfs_degraded(&directory);
        pools.push(StoragePoolTopology {
            id,
            kind: StoragePoolKind::Btrfs,
            label,
            level: None,
            members,
            rebuild_percent: None,
            degraded,
            state: DeviceState::healthy(now_ms),
        });
    }
    pools
}

fn read_btrfs_degraded(directory: &Path) -> Option<bool> {
    let Ok(entries) = std::fs::read_dir(directory.join("devinfo")) else {
        return None;
    };
    let mut observed = false;
    let mut missing = false;
    for entry in entries.flatten() {
        let Ok(text) = std::fs::read_to_string(entry.path().join("missing")) else {
            continue;
        };
        let Ok(value) = text.trim().parse::<u32>() else {
            continue;
        };
        observed = true;
        if value > 0 {
            missing = true;
        }
    }
    observed.then_some(missing)
}

fn collect_lvm_pools(sys_block_root: &Path, now_ms: u64) -> Vec<StoragePoolTopology> {
    let Ok(entries) = std::fs::read_dir(sys_block_root) else {
        return Vec::new();
    };
    let mut directories: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("dm-"))
        })
        .collect();
    directories.sort();
    let mut pools = Vec::new();
    for directory in directories {
        let uuid = std::fs::read_to_string(directory.join("dm/uuid")).unwrap_or_default();
        if !uuid.trim().starts_with("LVM-") {
            continue;
        }
        let Some(id) = directory
            .file_name()
            .and_then(|name| name.to_str())
            .map(ToOwned::to_owned)
        else {
            continue;
        };
        let label = std::fs::read_to_string(directory.join("dm/name"))
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| id.clone());
        let mut members: Vec<StoragePoolMember> = std::fs::read_dir(directory.join("slaves"))
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .map(|device| StoragePoolMember {
                        device,
                        status: StoragePoolMemberStatus::Online,
                    })
                    .collect()
            })
            .unwrap_or_default();
        members.sort_by(|left, right| left.device.cmp(&right.device));
        members.truncate(MAX_STORAGE_POOL_MEMBERS);
        if members.is_empty() {
            continue;
        }
        pools.push(StoragePoolTopology {
            id,
            kind: StoragePoolKind::Lvm,
            label,
            level: None,
            members,
            rebuild_percent: None,
            degraded: None,
            state: DeviceState::healthy(now_ms),
        });
    }
    pools
}

#[cfg(test)]
#[path = "../../tests/headless/linux_engine_storage_pools_tests.rs"]
mod tests;
