//! Linux USB runtime power-management audit from `/sys/bus/usb/devices`.
//!
//! Reads each USB device's `power/control`, `power/runtime_status`, and
//! `power/autosuspend_delay_ms` nodes plus identity files. Interface entries
//! without `idVendor` are skipped. A missing sysfs root is a typed unavailable
//! source, never a fabricated empty device list.

use std::fs;
use std::io;
use std::path::Path;

use taskforest_core::FailureKind;
use taskforest_core::core::power::{
    UsbRuntimePmAudit, UsbRuntimePmControl, UsbRuntimePmDevice, UsbRuntimePmStatus,
    usb_runtime_pm_audit,
};

/// One native USB runtime-PM source used by the host telemetry collector.
pub(crate) trait UsbRuntimePmProbe: Send {
    fn probe(&mut self) -> Result<UsbRuntimePmAudit, FailureKind>;
}

/// Real sysfs probe over `/sys/bus/usb/devices`.
pub(crate) struct SysfsUsbRuntimePmProbe {
    root: std::path::PathBuf,
}

impl SysfsUsbRuntimePmProbe {
    pub(crate) fn new() -> Self {
        Self {
            root: std::path::PathBuf::from("/sys/bus/usb/devices"),
        }
    }
}

impl UsbRuntimePmProbe for SysfsUsbRuntimePmProbe {
    fn probe(&mut self) -> Result<UsbRuntimePmAudit, FailureKind> {
        collect_usb_runtime_pm_from(&self.root)
    }
}

/// Read all USB device entries under `root`. A missing/unreadable root is a
/// typed failure; an existing root with no matched devices is a clean empty
/// audit.
pub(crate) fn collect_usb_runtime_pm_from(root: &Path) -> Result<UsbRuntimePmAudit, FailureKind> {
    let entries = fs::read_dir(root).map_err(root_failure)?;
    let mut devices = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() && !file_type.is_symlink() {
            continue;
        }
        let bus_id = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let vendor_id = read_optional_trimmed(&path.join("idVendor"));
        let product_id = read_optional_trimmed(&path.join("idProduct"));
        if vendor_id.is_none() && product_id.is_none() {
            continue;
        }
        let control = read_optional_trimmed(&path.join("power/control"))
            .map(|raw| UsbRuntimePmControl::parse(&raw))
            .unwrap_or(UsbRuntimePmControl::Unknown);
        let runtime_status = read_optional_trimmed(&path.join("power/runtime_status"))
            .map(|raw| UsbRuntimePmStatus::parse(&raw))
            .unwrap_or(UsbRuntimePmStatus::Unknown);
        let autosuspend_delay_ms = read_optional_trimmed(&path.join("power/autosuspend_delay_ms"))
            .and_then(|raw| raw.parse::<i64>().ok());
        devices.push(UsbRuntimePmDevice {
            bus_id,
            vendor_id,
            product_id,
            product: read_optional_trimmed(&path.join("product")),
            manufacturer: read_optional_trimmed(&path.join("manufacturer")),
            control,
            runtime_status,
            autosuspend_delay_ms,
        });
    }
    Ok(usb_runtime_pm_audit(devices))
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

#[cfg(test)]
#[path = "../../tests/headless/linux_engine_usb_runtime_pm_tests.rs"]
mod tests;
