use super::*;
use std::os::unix::fs::symlink;

fn write_backlight(directory: &Path, files: &[(&str, &str)]) {
    fs::create_dir_all(directory).expect("create backlight fixture");
    for (name, value) in files {
        fs::write(directory.join(name), value).expect("write backlight fact");
    }
}

fn fixture_root(name: &str) -> PathBuf {
    crate::test_support::repo_temp_dir().join(format!(
        "taskmanager-backlight-{}-{name}",
        std::process::id()
    ))
}

#[test]
fn sysfs_backlight_scan_collects_scales_power_state_and_drm_connector() {
    let root = fixture_root("scan");
    let class_root = root.join("class/backlight");
    fs::create_dir_all(&class_root).expect("create backlight class root");
    let edp_device = root.join("devices/pci0000:00/drm/card0/card0-eDP-1/intel_backlight");
    write_backlight(
        &edp_device,
        &[
            ("brightness", "171\n"),
            ("actual_brightness", " 171 \n"),
            ("max_brightness", "496\n"),
            ("bl_power", "0\n"),
            ("type", "raw\n"),
            ("scale", "unknown\n"),
        ],
    );
    symlink(&edp_device, class_root.join("intel_backlight")).expect("link backlight device");
    let plain_device = root.join("devices/platform/acpi_video0/backlight/acpi_video0");
    write_backlight(
        &plain_device,
        &[
            ("brightness", "50\n"),
            ("max_brightness", "100\n"),
            ("bl_power", "1\n"),
        ],
    );
    symlink(&plain_device, class_root.join("acpi_video0")).expect("link plain backlight device");

    let audit = collect_display_backlights_from(&class_root).expect("backlight fixture scans");
    assert_eq!(audit.panels.len(), 2);
    let acpi = audit
        .panels
        .iter()
        .find(|panel| panel.device == "acpi_video0")
        .expect("plain panel collected");
    assert_eq!(acpi.connector, None);
    assert_eq!(acpi.brightness, 50);
    assert_eq!(acpi.actual_brightness, None);
    assert_eq!(acpi.max_brightness, 100);
    assert_eq!(acpi.bl_power, Some(1));
    assert_eq!(acpi.backlight_type, None);
    assert_eq!(acpi.scale, None);
    let intel = audit
        .panels
        .iter()
        .find(|panel| panel.device == "intel_backlight")
        .expect("DRM panel collected");
    assert_eq!(intel.connector.as_deref(), Some("eDP-1"));
    assert_eq!(intel.brightness, 171);
    assert_eq!(intel.actual_brightness, Some(171));
    assert_eq!(intel.max_brightness, 496);
    assert_eq!(intel.bl_power, Some(0));
    assert_eq!(intel.backlight_type.as_deref(), Some("raw"));
    assert_eq!(intel.scale.as_deref(), Some("unknown"));

    let empty = fixture_root("empty");
    fs::create_dir_all(&empty).expect("create empty backlight root");
    assert!(
        collect_display_backlights_from(&empty)
            .expect("empty backlight root is clean")
            .is_empty()
    );
    assert_eq!(
        collect_display_backlights_from(&root.join("missing")),
        Err(FailureKind::Unsupported)
    );

    let malformed = fixture_root("malformed");
    write_backlight(
        &malformed.join("panel"),
        &[
            ("brightness", "not-a-number\n"),
            ("max_brightness", "100\n"),
        ],
    );
    assert_eq!(
        collect_display_backlights_from(&malformed),
        Err(FailureKind::ProviderFault)
    );
    fs::remove_dir_all(root).expect("remove backlight fixture");
    fs::remove_dir_all(empty).expect("remove empty fixture");
    fs::remove_dir_all(malformed).expect("remove malformed fixture");
}

fn connector_component(component: &str) -> Option<String> {
    super::connector_from_component(component)
}

#[test]
fn connector_extraction_accepts_only_card_number_connector_components() {
    assert_eq!(connector_component("card0-eDP-1").as_deref(), Some("eDP-1"));
    assert_eq!(connector_component("card1-DP-1").as_deref(), Some("DP-1"));
    assert_eq!(connector_component("card0"), None);
    assert_eq!(connector_component("card-eDP-1"), None);
    assert_eq!(connector_component("renderD128"), None);
}

#[test]
#[ignore = "host-dependent: reads the live /sys/class/backlight tree"]
fn live_display_backlight_audit_parses_consistently() {
    let audit = collect_display_backlights_from(Path::new("/sys/class/backlight"))
        .expect("live host exposes the backlight class");
    for panel in &audit.panels {
        assert!(!panel.device.is_empty());
        assert!(panel.max_brightness > 0);
        assert!(panel.brightness <= panel.max_brightness);
    }
    eprintln!(
        "live display backlight: {} panels, truncated={}, estimated_total={:?}",
        audit.panels.len(),
        audit.truncated_count,
        audit.estimated_total_power_w()
    );
}
