use super::*;
use crate::core::hardware::DisplayInfo;

fn reading(
    device: &str,
    connector: Option<&str>,
    brightness: u32,
    actual_brightness: Option<u32>,
    max_brightness: u32,
    bl_power: Option<u32>,
) -> DisplayBacklightReading {
    DisplayBacklightReading {
        device: device.into(),
        connector: connector.map(Into::into),
        brightness,
        actual_brightness,
        max_brightness,
        bl_power,
        backlight_type: Some("raw".into()),
        scale: Some("unknown".into()),
    }
}

fn display(connector: &str, refresh_hz: Option<f32>) -> DisplayInfo {
    DisplayInfo {
        connector: connector.into(),
        refresh_hz,
        ..DisplayInfo::default()
    }
}

#[test]
fn brightness_levels_power_state_and_linear_estimate_keep_unknowns_typed() {
    let panel = reading(
        " intel_backlight ",
        Some(" eDP-1 "),
        171,
        Some(171),
        496,
        Some(0),
    )
    .normalized();
    assert_eq!(panel.device, "intel_backlight");
    assert_eq!(panel.connector.as_deref(), Some("eDP-1"));
    assert_eq!(panel.effective_brightness(), 171);
    assert_eq!(panel.power_on(), Some(true));
    assert!(
        panel
            .brightness_fraction()
            .is_some_and(|value| value > 0.34)
    );
    assert!(
        panel
            .brightness_pct()
            .is_some_and(|value| (value - 34.4758).abs() < 0.001)
    );
    let estimate = panel.estimated_power_w().expect("estimate model applies");
    assert!((estimate - 1.55).abs() < 0.01);
    assert_eq!(panel.display_identity(), "eDP-1");

    let blanked = reading("panel", None, 0, Some(50), 100, Some(1));
    assert_eq!(blanked.power_on(), Some(false));
    assert_eq!(blanked.estimated_power_w(), Some(0.0));
    assert_eq!(blanked.display_identity(), "panel");

    let unknown_power = reading("panel", None, 50, None, 100, None);
    assert_eq!(unknown_power.effective_brightness(), 50);
    assert_eq!(unknown_power.power_on(), None);
    assert_eq!(unknown_power.estimated_power_w(), None);

    let invalid_scale = reading("panel", None, 50, Some(50), 0, Some(0));
    assert_eq!(invalid_scale.brightness_fraction(), None);
    assert_eq!(invalid_scale.brightness_pct(), None);
    assert_eq!(invalid_scale.estimated_power_w(), None);
}

#[test]
fn display_backlight_audit_orders_dedups_and_bounds_panels() {
    let e_dp = reading(
        "intel_backlight",
        Some("eDP-1"),
        171,
        Some(171),
        496,
        Some(0),
    );
    let dp = reading("acpi_video0", Some("DP-1"), 50, None, 100, Some(0));
    let unconnected = reading("thinkpad_screen", None, 25, None, 50, Some(1));
    let audit = display_backlight_audit(vec![
        dp.clone(),
        e_dp.clone(),
        unconnected.clone(),
        e_dp.clone(),
    ]);
    assert_eq!(audit.truncated_count, 0);
    assert_eq!(audit.panels.len(), 3);
    assert_eq!(audit.panels[0].device, "thinkpad_screen");
    assert_eq!(audit.panels[1].device, "acpi_video0");
    assert_eq!(audit.panels[2].device, "intel_backlight");
    assert!(audit.estimated_total_power_w().is_some());

    let many: Vec<DisplayBacklightReading> = (0..20)
        .map(|index| {
            reading(
                &format!("panel_{index:02}"),
                Some(&format!("DP-{index}")),
                10,
                None,
                100,
                Some(0),
            )
        })
        .collect();
    let bounded = display_backlight_audit(many);
    assert_eq!(bounded.panels.len(), MAX_DISPLAY_BACKLIGHTS);
    assert_eq!(bounded.truncated_count, 4);
    assert!(display_backlight_audit(Vec::new()).is_empty());

    let missing_power = display_backlight_audit(vec![
        reading("one", Some("eDP-1"), 50, None, 100, Some(0)),
        reading("two", Some("DP-1"), 50, None, 100, None),
    ]);
    assert_eq!(missing_power.estimated_total_power_w(), None);
    assert_eq!(
        DisplayBacklightAudit::default().estimated_total_power_w(),
        None
    );
}

#[test]
fn correlation_matches_connector_case_insensitively_and_requires_usable_refresh() {
    let audit = display_backlight_audit(vec![
        reading("intel", Some("eDP-1"), 171, Some(171), 496, Some(0)),
        reading("acpi", Some("DP-1"), 50, None, 100, Some(0)),
        reading("hdmi", Some("HDMI-A-1"), 50, None, 100, None),
        reading("orphan", None, 50, None, 100, Some(0)),
    ]);
    let displays = vec![
        display("edp-1", Some(60.0)),
        display("DP-1", Some(f32::NAN)),
        display("HDMI-A-1", Some(0.0)),
    ];
    let correlated = correlate_display_backlights(&audit, &displays);
    assert_eq!(correlated.len(), 4);
    let by_device = |device: &str| {
        correlated
            .iter()
            .find(|panel| panel.reading.device == device)
            .expect("panel correlated")
    };
    assert_eq!(by_device("intel").refresh_hz, Some(60.0));
    assert!(by_device("intel").estimated_power_w.is_some());
    assert_eq!(by_device("acpi").refresh_hz, None);
    assert_eq!(by_device("hdmi").refresh_hz, None);
    assert_eq!(by_device("hdmi").estimated_power_w, None);
    assert_eq!(by_device("orphan").refresh_hz, None);
    assert!(by_device("orphan").estimated_power_w.is_some());
}

#[test]
fn display_backlight_audit_roundtrips_and_defaults_for_legacy_payloads() {
    let audit = display_backlight_audit(vec![reading(
        "intel_backlight",
        Some("eDP-1"),
        171,
        Some(171),
        496,
        Some(0),
    )]);
    let json = serde_json::to_string(&audit).expect("serialize backlight audit");
    let decoded: DisplayBacklightAudit =
        serde_json::from_str(&json).expect("deserialize backlight audit");
    assert_eq!(decoded, audit);
    let legacy: DisplayBacklightAudit = serde_json::from_str(
        r#"{"panels":[{"device":"panel","brightness":10,"max_brightness":100}]}"#,
    )
    .expect("legacy panel omits optional fields");
    assert_eq!(legacy.panels[0].connector, None);
    assert_eq!(legacy.panels[0].bl_power, None);
    assert_eq!(legacy.truncated_count, 0);
}
