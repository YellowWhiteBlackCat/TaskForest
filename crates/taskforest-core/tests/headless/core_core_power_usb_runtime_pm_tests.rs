use super::*;

fn device(
    bus_id: &str,
    control: UsbRuntimePmControl,
    status: UsbRuntimePmStatus,
    delay: Option<i64>,
) -> UsbRuntimePmDevice {
    UsbRuntimePmDevice {
        bus_id: bus_id.into(),
        vendor_id: Some("3151".into()),
        product_id: Some("5006".into()),
        product: Some(format!("Device {bus_id}")),
        manufacturer: Some("Acme".into()),
        control,
        runtime_status: status,
        autosuspend_delay_ms: delay,
    }
}

#[test]
fn control_and_status_parse_public_sysfs_tokens_and_keep_unknown_typed() {
    assert_eq!(
        UsbRuntimePmControl::parse("auto"),
        UsbRuntimePmControl::Auto
    );
    assert_eq!(UsbRuntimePmControl::parse(" ON "), UsbRuntimePmControl::On);
    assert_eq!(
        UsbRuntimePmControl::parse("disabled"),
        UsbRuntimePmControl::Unknown
    );
    assert_eq!(
        UsbRuntimePmStatus::parse("active"),
        UsbRuntimePmStatus::Active
    );
    assert_eq!(
        UsbRuntimePmStatus::parse("suspended"),
        UsbRuntimePmStatus::Suspended
    );
    assert_eq!(
        UsbRuntimePmStatus::parse("suspending"),
        UsbRuntimePmStatus::Suspending
    );
    assert_eq!(
        UsbRuntimePmStatus::parse("unsuspending"),
        UsbRuntimePmStatus::Unsuspending
    );
    assert_eq!(
        UsbRuntimePmStatus::parse("unsupported"),
        UsbRuntimePmStatus::Unsupported
    );
    assert_eq!(
        UsbRuntimePmStatus::parse("odd"),
        UsbRuntimePmStatus::Unknown
    );
}

#[test]
fn usb_runtime_pm_audit_orders_attention_states_and_counts_manual_holds() {
    let audit = usb_runtime_pm_audit(vec![
        device(
            "3-4",
            UsbRuntimePmControl::Auto,
            UsbRuntimePmStatus::Suspended,
            Some(2000),
        ),
        device(
            "3-8",
            UsbRuntimePmControl::On,
            UsbRuntimePmStatus::Active,
            Some(-1),
        ),
        device(
            "3-7",
            UsbRuntimePmControl::On,
            UsbRuntimePmStatus::Active,
            Some(2000),
        ),
        device(
            "3-5",
            UsbRuntimePmControl::Auto,
            UsbRuntimePmStatus::Active,
            Some(0),
        ),
        device(
            "3-7",
            UsbRuntimePmControl::On,
            UsbRuntimePmStatus::Active,
            Some(2000),
        ),
    ]);
    assert_eq!(audit.truncated_count, 0);
    assert_eq!(audit.devices.len(), 4, "exact duplicate folds away");
    assert_eq!(audit.on_count(), 2);
    assert_eq!(audit.auto_count(), 2);
    assert_eq!(audit.active_count(), 3);
    assert_eq!(audit.suspended_count(), 1);
    assert_eq!(audit.manual_power_holds(), 2);
    assert_eq!(audit.autosuspended_count(), 1);
    assert_eq!(audit.devices[0].bus_id, "3-8");
    assert_eq!(audit.devices[1].bus_id, "3-7");
    assert_eq!(audit.devices[2].bus_id, "3-5");
    assert_eq!(audit.devices[3].bus_id, "3-4");
    assert_eq!(audit.devices[1].id_pair().as_deref(), Some("3151:5006"));
    assert_eq!(audit.devices[0].autosuspend_delay_enabled(), Some(false));
    assert_eq!(audit.devices[1].autosuspend_delay_enabled(), Some(true));
}

#[test]
fn usb_runtime_pm_audit_bounds_devices_and_reports_truncation() {
    let observations: Vec<UsbRuntimePmDevice> = (0..70)
        .map(|index| {
            device(
                &format!("3-{index:02}"),
                UsbRuntimePmControl::Auto,
                UsbRuntimePmStatus::Suspended,
                Some(2000),
            )
        })
        .collect();
    let audit = usb_runtime_pm_audit(observations);
    assert_eq!(audit.devices.len(), MAX_USB_RUNTIME_PM_DEVICES);
    assert_eq!(audit.truncated_count, 6);
    assert!(!audit.is_empty());
    let clean = usb_runtime_pm_audit(Vec::new());
    assert!(clean.is_empty());
    assert_eq!(clean.manual_power_holds(), 0);
}
