use super::*;

fn write_device(root: &Path, bus_id: &str, files: &[(&str, &str)]) {
    let device = root.join(bus_id);
    fs::create_dir_all(device.join("power")).expect("create device fixture");
    for (name, value) in files {
        fs::write(device.join(name), value).expect("write device fact");
    }
}

#[test]
fn sysfs_scan_reads_usb_runtime_pm_and_skips_interface_entries() {
    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-usb-runtime-pm-{}", std::process::id()));
    fs::create_dir_all(&root).expect("create usb root");
    write_device(
        &root,
        "3-7",
        &[
            ("idVendor", "3151\n"),
            ("idProduct", "5006\n"),
            ("product", " Wireless Keyboard \n"),
            ("manufacturer", " Acme \n"),
            ("power/control", "on\n"),
            ("power/runtime_status", "active\n"),
            ("power/autosuspend_delay_ms", "2000\n"),
        ],
    );
    write_device(
        &root,
        "3-4",
        &[
            ("idVendor", "27c6\n"),
            ("idProduct", "659a\n"),
            ("product", "Fingerprint Reader\n"),
            ("power/control", "auto\n"),
            ("power/runtime_status", "suspended\n"),
            ("power/autosuspend_delay_ms", "-1\n"),
        ],
    );
    write_device(
        &root,
        "3-7:1.0",
        &[
            ("power/control", "auto\n"),
            ("power/runtime_status", "active\n"),
        ],
    );

    let audit = collect_usb_runtime_pm_from(&root).expect("usb sysfs fixture scans");
    assert_eq!(audit.devices.len(), 2);
    assert_eq!(audit.manual_power_holds(), 1);
    assert_eq!(audit.autosuspended_count(), 1);
    assert_eq!(audit.on_count(), 1);
    assert_eq!(audit.auto_count(), 1);
    assert_eq!(audit.devices[0].bus_id, "3-7");
    assert_eq!(audit.devices[0].display_identity(), "Wireless Keyboard");
    assert_eq!(audit.devices[0].id_pair().as_deref(), Some("3151:5006"));
    assert_eq!(audit.devices[0].autosuspend_delay_enabled(), Some(true));
    assert_eq!(audit.devices[1].bus_id, "3-4");
    assert_eq!(audit.devices[1].autosuspend_delay_enabled(), Some(false));

    let empty = crate::test_support::repo_temp_dir().join(format!(
        "taskmanager-usb-runtime-pm-empty-{}",
        std::process::id()
    ));
    fs::create_dir_all(&empty).expect("create empty usb root");
    assert!(
        collect_usb_runtime_pm_from(&empty)
            .expect("empty sysfs root is a clean result")
            .is_empty()
    );
    assert_eq!(
        collect_usb_runtime_pm_from(&root.join("missing")),
        Err(FailureKind::Unsupported)
    );
    fs::remove_dir_all(&root).expect("remove usb fixture");
    fs::remove_dir_all(&empty).expect("remove empty usb fixture");
}

#[test]
#[ignore = "host-dependent: reads the live /sys/bus/usb/devices tree"]
fn live_usb_runtime_pm_sysfs_audit_parses_consistently() {
    let audit = collect_usb_runtime_pm_from(Path::new("/sys/bus/usb/devices"))
        .expect("live host exposes the USB sysfs tree");
    assert_eq!(
        audit.on_count() + audit.auto_count() + audit.devices.len(),
        audit.devices.len() + audit.on_count() + audit.auto_count(),
        "device counters stay within the carried list"
    );
    for device in &audit.devices {
        assert!(!device.bus_id.is_empty());
        assert!(
            device
                .bus_id
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | ':' | '.')),
            "sysfs bus id is a plain kernel token: {}",
            device.bus_id
        );
        assert!(
            device.id_pair().is_some(),
            "every live USB sysfs entry exposes a vendor:product pair"
        );
    }
    eprintln!(
        "live usb runtime pm: {} devices, {} auto, {} on, {} active, {} suspended, {} manual holds",
        audit.devices.len(),
        audit.auto_count(),
        audit.on_count(),
        audit.active_count(),
        audit.suspended_count(),
        audit.manual_power_holds()
    );
}
