use super::*;

fn temp_root(label: &str) -> PathBuf {
    crate::test_support::repo_temp_dir().join(format!(
        "tm-storage-pools-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

#[test]
fn parses_mdstat_degraded_array_rebuild_and_member_flags() {
    let text = concat!(
        "Personalities : [raid1] [raid6]\n",
        "md0 : active raid1 sda1[0] sdb1[1](F)\n",
        "      1046528 blocks super 1.2 [2/1] [U_]\n",
        "      [====>................]  recovery = 42.5% (4448/10465) finish=1.2min speed=100K/sec\n",
        "\n",
        "md1 : active raid1 sda2[0] sdb2[1](S)\n",
        "      2096128 blocks super 1.2 [2/2] [UU]\n",
        "      bitmap: 0/16 pages [0KB], 65536KB chunk\n",
        "\n",
        "unused devices: <none>\n",
    );
    let pools = parse_mdstat_pools(text, 500);
    assert_eq!(pools.len(), 2);
    let md0 = &pools[0];
    assert_eq!(md0.id, "md0");
    assert_eq!(md0.kind, StoragePoolKind::Raid);
    assert_eq!(md0.level.as_deref(), Some("raid1"));
    assert_eq!(
        md0.members,
        vec![
            StoragePoolMember {
                device: "sda1".to_owned(),
                status: StoragePoolMemberStatus::Online,
            },
            StoragePoolMember {
                device: "sdb1".to_owned(),
                status: StoragePoolMemberStatus::Failed,
            },
        ]
    );
    assert_eq!(md0.rebuild_percent, Some(42.5));
    assert_eq!(md0.degraded, Some(true));
    assert_eq!(md0.state, DeviceState::healthy(500));
    let md1 = &pools[1];
    assert_eq!(md1.rebuild_percent, None);
    assert_eq!(md1.degraded, Some(false));
    assert_eq!(md1.members[1].status, StoragePoolMemberStatus::Spare);
}

#[test]
fn inactive_md_array_is_stale_and_degraded() {
    let pools = parse_mdstat_pools("md2 : inactive sdc1[0](S)\n      100 blocks\n", 900);
    assert_eq!(pools.len(), 1);
    assert_eq!(pools[0].degraded, Some(true));
    assert_eq!(pools[0].state.status, DeviceStatus::Stale);
}

#[test]
fn collects_btrfs_pool_members_and_degraded_from_sysfs() {
    let root = temp_root("btrfs");
    let fs = root.join("sys/fs/btrfs/fixture-fsid");
    std::fs::create_dir_all(fs.join("devices/nvme0n1p1")).unwrap();
    std::fs::create_dir_all(fs.join("devices/nvme1n1p2")).unwrap();
    std::fs::create_dir_all(fs.join("devinfo/1")).unwrap();
    std::fs::create_dir_all(fs.join("devinfo/2")).unwrap();
    std::fs::write(fs.join("label"), "tank\n").unwrap();
    std::fs::write(fs.join("devinfo/1/missing"), "0\n").unwrap();
    std::fs::write(fs.join("devinfo/2/missing"), "1\n").unwrap();
    let pools = collect_storage_pools(
        &root.join("sys/fs"),
        &root.join("sys/block"),
        &root.join("proc/mdstat"),
        700,
    );
    assert_eq!(pools.len(), 1);
    let pool = &pools[0];
    assert_eq!(pool.kind, StoragePoolKind::Btrfs);
    assert_eq!(pool.id, "fixture-fsid");
    assert_eq!(pool.label, "tank");
    assert_eq!(pool.members.len(), 2);
    assert!(
        pool.members
            .iter()
            .all(|member| member.status == StoragePoolMemberStatus::Online)
    );
    assert_eq!(pool.degraded, Some(true));
    assert_eq!(pool.rebuild_percent, None);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn collects_lvm_volume_members_from_sysfs() {
    let root = temp_root("lvm");
    let volume = root.join("sys/block/dm-0");
    std::fs::create_dir_all(volume.join("dm")).unwrap();
    std::fs::create_dir_all(volume.join("slaves/sda1")).unwrap();
    std::fs::create_dir_all(volume.join("slaves/sdb1")).unwrap();
    std::fs::write(volume.join("dm/uuid"), "LVM-abc123\n").unwrap();
    std::fs::write(volume.join("dm/name"), "vg-data\n").unwrap();
    let pools = collect_storage_pools(
        &root.join("sys/fs"),
        &root.join("sys/block"),
        &root.join("proc/mdstat"),
        800,
    );
    assert_eq!(pools.len(), 1);
    let pool = &pools[0];
    assert_eq!(pool.kind, StoragePoolKind::Lvm);
    assert_eq!(pool.label, "vg-data");
    let devices: Vec<&str> = pool.members.iter().map(|m| m.device.as_str()).collect();
    assert_eq!(devices, vec!["sda1", "sdb1"]);
    assert_eq!(pool.degraded, None);
    std::fs::remove_dir_all(root).ok();
}

#[test]
#[ignore = "host-dependent: reads live /sys/fs/btrfs, /sys/block, and /proc/mdstat"]
fn live_storage_pools_observe_host_topology() {
    let pools = collect_storage_pools(
        Path::new("/sys/fs"),
        Path::new("/sys/block"),
        Path::new("/proc/mdstat"),
        1_000,
    );
    for pool in &pools {
        assert!(!pool.id.is_empty());
        assert!(!pool.label.is_empty());
        if let Some(percent) = pool.rebuild_percent {
            assert!(percent.is_finite() && (0.0..=100.0).contains(&percent));
        }
    }
    let has_btrfs = std::fs::read_dir("/sys/fs/btrfs")
        .map(|mut entries| entries.next().is_some())
        .unwrap_or(false);
    let has_md = std::fs::read_to_string("/proc/mdstat")
        .is_ok_and(|text| text.contains(" : active") || text.contains(" : inactive"));
    if has_btrfs || has_md {
        assert!(
            !pools.is_empty(),
            "observed pool sources yield at least one topology row"
        );
    }
}
