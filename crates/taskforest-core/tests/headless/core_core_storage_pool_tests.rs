use crate::core::device_state::DeviceState;
use crate::core::storage_pool::{
    StoragePoolKind, StoragePoolMember, StoragePoolMemberStatus, StoragePoolTopology,
};

#[test]
fn storage_pool_counts_unhealthy_members() {
    let pool = StoragePoolTopology {
        id: "md0".to_owned(),
        kind: StoragePoolKind::Raid,
        label: "md0".to_owned(),
        level: Some("raid1".to_owned()),
        members: vec![
            StoragePoolMember {
                device: "sda1".to_owned(),
                status: StoragePoolMemberStatus::Online,
            },
            StoragePoolMember {
                device: "sdb1".to_owned(),
                status: StoragePoolMemberStatus::Failed,
            },
            StoragePoolMember {
                device: "sdc1".to_owned(),
                status: StoragePoolMemberStatus::Spare,
            },
        ],
        rebuild_percent: Some(42.5),
        degraded: Some(true),
        state: DeviceState::healthy(1),
    };
    assert_eq!(pool.unhealthy_member_count(), 2);
    assert_eq!(pool.kind.as_str(), "raid");
    assert_eq!(StoragePoolMemberStatus::Online.as_str(), "online");
}

#[test]
fn online_only_pool_is_healthy() {
    let pool = StoragePoolTopology {
        id: "fsid".to_owned(),
        kind: StoragePoolKind::Btrfs,
        label: "tank".to_owned(),
        level: None,
        members: vec![StoragePoolMember {
            device: "nvme0n1p1".to_owned(),
            status: StoragePoolMemberStatus::Online,
        }],
        rebuild_percent: None,
        degraded: Some(false),
        state: DeviceState::healthy(2),
    };
    assert_eq!(pool.unhealthy_member_count(), 0);
    assert_eq!(StoragePoolKind::Btrfs.as_str(), "btrfs");
}
