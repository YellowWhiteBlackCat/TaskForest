use super::*;
use taskforest_core::core::device_state::DeviceState;
use taskforest_core::core::storage_pool::{
    StoragePoolKind, StoragePoolMember, StoragePoolMemberStatus, StoragePoolTopology,
};
use taskmanager_application::i18n::{Language, with_language};

fn raid_pool() -> StoragePoolTopology {
    StoragePoolTopology {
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
        ],
        rebuild_percent: Some(42.5),
        degraded: Some(true),
        state: DeviceState::healthy(1),
    }
}

#[test]
fn storage_pool_summary_and_rows_render_topology_facts() {
    with_language(Language::En, || {
        let pool = raid_pool();
        assert_eq!(
            storage_pool_summary(&pool),
            "RAID raid1 · Members 2 · Rebuild 42.5% · Degraded Yes"
        );
        assert_eq!(
            storage_pool_rows(&pool),
            vec![
                ("Kind".to_owned(), "RAID raid1".to_owned()),
                (
                    "Members".to_owned(),
                    "sda1 (online), sdb1 (failed)".to_owned()
                ),
                ("Rebuild".to_owned(), "42.5%".to_owned()),
                ("Degraded".to_owned(), "Yes".to_owned()),
            ]
        );
    });
}

#[test]
fn unobserved_pool_flags_stay_typed_absences() {
    with_language(Language::En, || {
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
            degraded: None,
            state: DeviceState::healthy(2),
        };
        assert_eq!(
            storage_pool_summary(&pool),
            "Btrfs · Members 1 · Rebuild — · Degraded —"
        );
        let rows = storage_pool_rows(&pool);
        assert_eq!(rows[0], ("Kind".to_owned(), "Btrfs".to_owned()));
        assert_eq!(rows[2], ("Rebuild".to_owned(), "—".to_owned()));
        assert_eq!(rows[3], ("Degraded".to_owned(), "—".to_owned()));
    });
}
