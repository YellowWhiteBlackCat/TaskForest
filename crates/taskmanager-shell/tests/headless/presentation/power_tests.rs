use super::*;

fn inhibitor(
    what: &str,
    who: &str,
    why: &str,
    mode: taskforest_core::core::power::SleepInhibitorMode,
    pid: u32,
) -> taskforest_core::core::power::SleepInhibitor {
    taskforest_core::core::power::SleepInhibitor {
        what: what.into(),
        who: who.into(),
        why: why.into(),
        mode,
        uid: 1000,
        pid,
    }
}

#[test]
fn sleep_inhibit_summary_reports_clean_block_delay_and_truncation() {
    use taskforest_core::core::power::{
        SleepInhibitAudit, SleepInhibitorMode, sleep_inhibit_audit,
    };
    use taskmanager_application::i18n::t;

    let clean = sleep_inhibit_audit(Vec::new());
    assert_eq!(
        sleep_inhibit_audit_summary(&clean),
        t("power.sleep_inhibitors_none"),
        "a collected empty audit is an explicit clean result"
    );

    let audit = sleep_inhibit_audit(vec![
        inhibitor("sleep", "OpenCode", "session", SleepInhibitorMode::Block, 7),
        inhibitor(
            "shutdown",
            "Chromium",
            "state",
            SleepInhibitorMode::Delay,
            8,
        ),
        inhibitor(
            "sleep",
            "NetworkManager",
            "net",
            SleepInhibitorMode::Delay,
            9,
        ),
    ]);
    assert_eq!(
        sleep_inhibit_audit_summary(&audit),
        format!(
            "1 {} · 2 {}",
            t("power.sleep_inhibitor_block"),
            t("power.sleep_inhibitor_delay")
        )
    );

    let truncated = SleepInhibitAudit {
        inhibitors: audit.inhibitors.clone(),
        truncated_count: 3,
    };
    assert!(sleep_inhibit_audit_summary(&truncated).ends_with(" · +3"));
}

#[test]
fn sleep_inhibit_rows_render_compact_records_and_explicit_remainder() {
    use taskforest_core::core::power::{SleepInhibitorMode, sleep_inhibit_audit};
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let audit = sleep_inhibit_audit(vec![
            inhibitor(
                "shutdown",
                "Chromium",
                "Saving state",
                SleepInhibitorMode::Delay,
                42,
            ),
            inhibitor(
                "sleep",
                "OpenCode",
                "Active session",
                SleepInhibitorMode::Block,
                7,
            ),
            inhibitor("sleep", "NetworkManager", "", SleepInhibitorMode::Delay, 9),
            inhibitor(
                "sleep",
                "UPower",
                "Pause polling",
                SleepInhibitorMode::Delay,
                10,
            ),
            inhibitor("sleep", "player", "Playback", SleepInhibitorMode::Delay, 11),
        ]);
        let rows = sleep_inhibit_audit_rows(&audit);
        assert_eq!(
            rows.len(),
            MAX_DISPLAYED_SLEEP_INHIBITORS * 3,
            "no empty why row; one hidden record adds no record rows"
        );
        assert_eq!(rows[0], ("block · sleep".to_owned(), "OpenCode".to_owned()));
        assert_eq!(rows[1], ("PID".to_owned(), "7 · UID 1000".to_owned()));
        assert_eq!(rows[2], ("Why".to_owned(), "Active session".to_owned()));
        assert!(
            rows.iter().any(|(label, value)| {
                label == t("power.sleep_inhibitors_more")
                    && value == &t("common.more_rows").replace("{count}", "1")
            }),
            "hidden records are explicitly accounted for: {rows:?}"
        );
    });
}

#[test]
fn sleep_inhibit_rows_handle_blank_provider_text_without_inventing_values() {
    use taskforest_core::core::power::{SleepInhibitorMode, sleep_inhibit_audit};
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let audit = sleep_inhibit_audit(vec![inhibitor(
            "  ",
            " ",
            " ",
            SleepInhibitorMode::Block,
            7,
        )]);
        let rows = sleep_inhibit_audit_rows(&audit);
        assert_eq!(
            rows.len(),
            2,
            "blank why contributes no fabricated reason row"
        );
        assert_eq!(
            rows[0],
            (
                format!(
                    "{} · {}",
                    t("power.sleep_inhibitor_block"),
                    t("power.sleep_inhibitor_unknown")
                ),
                t("power.sleep_inhibitor_unknown").to_owned(),
            )
        );
        assert_eq!(
            rows[1],
            (
                t("power.sleep_inhibitor_pid").to_owned(),
                "7 · UID 1000".to_owned()
            )
        );
    });
}

#[test]
fn usb_runtime_pm_summary_and_rows_render_control_status_and_identity() {
    use taskforest_core::core::power::{
        UsbRuntimePmControl, UsbRuntimePmDevice, UsbRuntimePmStatus, usb_runtime_pm_audit,
    };
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let clean = usb_runtime_pm_audit(Vec::new());
        assert_eq!(usb_runtime_pm_summary(&clean), t("power.usb_pm_none"));
        assert!(usb_runtime_pm_rows(&clean).is_empty());

        let make =
            |bus_id: &str, control, status, product: &str, delay: Option<i64>| UsbRuntimePmDevice {
                bus_id: bus_id.into(),
                vendor_id: Some("3151".into()),
                product_id: Some("5006".into()),
                product: Some(product.into()),
                manufacturer: None,
                control,
                runtime_status: status,
                autosuspend_delay_ms: delay,
            };
        let audit = usb_runtime_pm_audit(vec![
            make(
                "3-7",
                UsbRuntimePmControl::On,
                UsbRuntimePmStatus::Active,
                "Wireless Keyboard",
                Some(2000),
            ),
            make(
                "3-4",
                UsbRuntimePmControl::Auto,
                UsbRuntimePmStatus::Suspended,
                "Fingerprint Reader",
                Some(-1),
            ),
        ]);
        assert_eq!(usb_runtime_pm_summary(&audit), "1 auto · 1 on");
        let rows = usb_runtime_pm_rows(&audit);
        assert_eq!(rows.len(), 4);
        assert_eq!(
            rows[0],
            ("active · on".to_owned(), "Wireless Keyboard".to_owned())
        );
        assert_eq!(
            rows[1],
            ("3-7".to_owned(), "3151:5006 · 2000 ms".to_owned())
        );
        assert_eq!(
            rows[2],
            (
                "suspended · auto".to_owned(),
                "Fingerprint Reader".to_owned()
            )
        );
        assert_eq!(
            rows[3],
            (
                "3-4".to_owned(),
                format!("3151:5006 · {}", t("power.usb_pm_disabled"))
            )
        );
    });
}

#[test]
fn usb_runtime_pm_rows_bound_displayed_devices_with_explicit_remainder() {
    use taskforest_core::core::power::{
        UsbRuntimePmControl, UsbRuntimePmDevice, UsbRuntimePmStatus, usb_runtime_pm_audit,
    };
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let devices = (0..6)
            .map(|index| UsbRuntimePmDevice {
                bus_id: format!("3-{index}"),
                vendor_id: Some("0001".into()),
                product_id: Some("0002".into()),
                product: None,
                manufacturer: None,
                control: UsbRuntimePmControl::Auto,
                runtime_status: UsbRuntimePmStatus::Suspended,
                autosuspend_delay_ms: None,
            })
            .collect();
        let audit = usb_runtime_pm_audit(devices);
        let rows = usb_runtime_pm_rows(&audit);
        assert_eq!(rows.len(), MAX_DISPLAYED_USB_RUNTIME_PM_DEVICES * 2 + 1);
        assert_eq!(
            rows.last(),
            Some(&(
                t("power.usb_pm_more").to_owned(),
                t("common.more_rows").replace("{count}", "2")
            ))
        );
        assert_eq!(
            rows[0].1, "3-0",
            "a missing product falls back to the kernel bus id"
        );
        assert_eq!(
            rows[1],
            (
                "3-0".to_owned(),
                format!("0001:0002 · {}", t("power.usb_pm_unknown"))
            )
        );
    });
}

#[test]
fn display_backlight_summary_and_rows_correlate_brightness_refresh_and_estimate() {
    use taskforest_core::core::hardware::DisplayInfo;
    use taskforest_core::core::power::{DisplayBacklightReading, display_backlight_audit};
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let clean = display_backlight_audit(Vec::new());
        assert_eq!(
            display_backlight_audit_summary(&clean),
            t("power.backlight_none")
        );
        assert!(display_backlight_audit_rows(&clean, &[]).is_empty());

        let panel = DisplayBacklightReading {
            device: "intel_backlight".into(),
            connector: Some("eDP-1".into()),
            brightness: 171,
            actual_brightness: Some(171),
            max_brightness: 496,
            bl_power: Some(0),
            backlight_type: Some("raw".into()),
            scale: Some("unknown".into()),
        };
        let audit = display_backlight_audit(vec![panel]);
        assert_eq!(display_backlight_audit_summary(&audit), "est. 1.6 W");
        let displays = vec![DisplayInfo {
            connector: "eDP-1".into(),
            refresh_hz: Some(60.0),
            ..DisplayInfo::default()
        }];
        let rows = display_backlight_audit_rows(&audit, &displays);
        assert_eq!(
            rows,
            vec![
                ("eDP-1".to_owned(), "34% · 60.0 Hz".to_owned()),
                (
                    t("power.backlight_power").to_owned(),
                    "on · est. 1.6 W".to_owned()
                ),
            ]
        );
        assert_eq!(
            display_backlight_audit_rows(&audit, &[])[0].1,
            format!("34% · {}", t("power.backlight_unknown")),
            "no display inventory leaves refresh typed unknown"
        );
    });
}

#[test]
fn display_backlight_rows_keep_unknown_power_and_bound_rendered_panels() {
    use taskforest_core::core::power::{DisplayBacklightReading, display_backlight_audit};
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let panel = |index: usize, bl_power: Option<u32>| DisplayBacklightReading {
            device: format!("panel{index}"),
            connector: Some(format!("DP-{index}")),
            brightness: 50,
            actual_brightness: None,
            max_brightness: 100,
            bl_power,
            backlight_type: None,
            scale: None,
        };
        let missing_power = display_backlight_audit(vec![panel(1, None)]);
        assert_eq!(display_backlight_audit_summary(&missing_power), "est. —");
        let rows = display_backlight_audit_rows(&missing_power, &[]);
        assert_eq!(
            rows[1].1,
            format!(
                "{} · {} {}",
                t("power.backlight_unknown"),
                t("power.backlight_est"),
                t("power.backlight_unknown")
            )
        );

        let blanked = display_backlight_audit(vec![panel(1, Some(1))]);
        assert_eq!(display_backlight_audit_summary(&blanked), "est. 0.0 W");
        assert_eq!(
            display_backlight_audit_rows(&blanked, &[])[1].1,
            "off · est. 0.0 W"
        );

        let audit = display_backlight_audit((0..6).map(|index| panel(index, Some(0))).collect());
        let rows = display_backlight_audit_rows(&audit, &[]);
        assert_eq!(rows.len(), MAX_DISPLAYED_DISPLAY_BACKLIGHTS * 2 + 1);
        assert_eq!(
            rows.last(),
            Some(&(
                t("power.backlight_more").to_owned(),
                t("common.more_rows").replace("{count}", "2")
            ))
        );
    });
}
