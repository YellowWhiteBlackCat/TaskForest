//! Linux display-backlight telemetry from `/sys/class/backlight`.
//!
//! Each backlight class device supplies its brightness scale, effective
//! brightness, blank/power state, and raw driver metadata. The device symlink
//! is resolved to its DRM connector (`cardN-<connector>`) so core can join the
//! panel to the display inventory's refresh rate. A missing class root is a
//! typed unavailable source; malformed required brightness facts are a typed
//! provider fault rather than a fabricated reading.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use taskforest_core::FailureKind;
use taskforest_core::core::power::{
    DisplayBacklightAudit, DisplayBacklightReading, display_backlight_audit,
};

/// One native backlight source used by the host telemetry collector.
pub(crate) trait DisplayBacklightProbe: Send {
    fn probe(&mut self) -> Result<DisplayBacklightAudit, FailureKind>;
}

/// Real sysfs probe over `/sys/class/backlight`.
pub(crate) struct SysfsDisplayBacklightProbe {
    root: PathBuf,
}

impl SysfsDisplayBacklightProbe {
    pub(crate) fn new() -> Self {
        Self {
            root: PathBuf::from("/sys/class/backlight"),
        }
    }
}

impl DisplayBacklightProbe for SysfsDisplayBacklightProbe {
    fn probe(&mut self) -> Result<DisplayBacklightAudit, FailureKind> {
        collect_display_backlights_from(&self.root)
    }
}

/// Read all backlight class entries under `root`. An existing root with no
/// backlight devices is a clean empty audit; a missing root is typed
/// unsupported. Every matched entry must expose parseable `brightness` and
/// `max_brightness` values.
pub(crate) fn collect_display_backlights_from(
    root: &Path,
) -> Result<DisplayBacklightAudit, FailureKind> {
    let entries = fs::read_dir(root).map_err(root_failure)?;
    let mut readings = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|_| FailureKind::ProviderFault)?;
        let path = entry.path();
        let brightness = read_required_u32(&path.join("brightness"))?;
        let max_brightness = read_required_u32(&path.join("max_brightness"))?;
        readings.push(DisplayBacklightReading {
            device: entry.file_name().to_string_lossy().into_owned(),
            connector: backlight_connector(&path),
            brightness,
            actual_brightness: read_optional_u32(&path.join("actual_brightness")),
            max_brightness,
            bl_power: read_optional_u32(&path.join("bl_power")),
            backlight_type: read_optional_trimmed(&path.join("type")),
            scale: read_optional_trimmed(&path.join("scale")),
        });
    }
    Ok(display_backlight_audit(readings))
}

/// Resolve the device symlink and extract the nearest DRM connector component
/// (`card0-eDP-1` -> `eDP-1`). A non-DRM backlight path yields `None`.
fn backlight_connector(path: &Path) -> Option<String> {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    resolved
        .components()
        .rev()
        .filter_map(|component| component.as_os_str().to_str())
        .find_map(connector_from_component)
}

fn connector_from_component(component: &str) -> Option<String> {
    let rest = component.strip_prefix("card")?;
    let (index, connector) = rest.split_once('-')?;
    if index.is_empty() || !index.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let connector = connector.trim();
    (!connector.is_empty()).then(|| connector.to_owned())
}

fn read_required_u32(path: &Path) -> Result<u32, FailureKind> {
    let content = fs::read_to_string(path).map_err(required_failure)?;
    content
        .trim()
        .parse::<u32>()
        .map_err(|_| FailureKind::ProviderFault)
}

fn read_optional_u32(path: &Path) -> Option<u32> {
    fs::read_to_string(path).ok()?.trim().parse::<u32>().ok()
}

fn read_optional_trimmed(path: &Path) -> Option<String> {
    let content = fs::read_to_string(path).ok()?;
    let trimmed = content.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn root_failure(error: io::Error) -> FailureKind {
    match error.kind() {
        io::ErrorKind::NotFound => FailureKind::Unsupported,
        io::ErrorKind::PermissionDenied => FailureKind::PermissionDenied,
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => FailureKind::TimedOut,
        _ => FailureKind::ProviderFault,
    }
}

fn required_failure(error: io::Error) -> FailureKind {
    match error.kind() {
        io::ErrorKind::PermissionDenied => FailureKind::PermissionDenied,
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => FailureKind::TimedOut,
        _ => FailureKind::ProviderFault,
    }
}

#[cfg(test)]
#[path = "../../tests/headless/linux_engine_backlight_tests.rs"]
mod tests;
