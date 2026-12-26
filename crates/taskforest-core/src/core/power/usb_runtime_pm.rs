//! USB and external-bus runtime power-management state.
//!
//! Providers supply per-device sysfs control and runtime-status facts; this
//! module owns the typed control/status vocabulary, deterministic attention
//! ordering, deduplication, and the bounded audit carried by host telemetry.

use serde::{Deserialize, Serialize};

/// Maximum devices carried by one USB runtime-PM audit.
pub const MAX_USB_RUNTIME_PM_DEVICES: usize = 64;

/// Kernel runtime-PM policy requested for a device (`power/control`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsbRuntimePmControl {
    Auto,
    On,
    Unknown,
}

impl UsbRuntimePmControl {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Unknown => "unknown",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Self {
        let token = raw.trim();
        if token.eq_ignore_ascii_case("auto") {
            Self::Auto
        } else if token.eq_ignore_ascii_case("on") {
            Self::On
        } else {
            Self::Unknown
        }
    }
}

/// Kernel-reported runtime-PM state (`power/runtime_status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsbRuntimePmStatus {
    Active,
    Suspended,
    Suspending,
    Unsuspending,
    Unsupported,
    Unknown,
}

impl UsbRuntimePmStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Suspended => "suspended",
            Self::Suspending => "suspending",
            Self::Unsuspending => "unsuspending",
            Self::Unsupported => "unsupported",
            Self::Unknown => "unknown",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Self::Active,
            "suspended" => Self::Suspended,
            "suspending" => Self::Suspending,
            "unsuspending" => Self::Unsuspending,
            "unsupported" => Self::Unsupported,
            _ => Self::Unknown,
        }
    }
}

/// One USB device observed through the runtime-PM sysfs view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbRuntimePmDevice {
    /// Kernel bus identifier (for example `3-7` or `usb3`).
    pub bus_id: String,
    #[serde(default)]
    pub vendor_id: Option<String>,
    #[serde(default)]
    pub product_id: Option<String>,
    #[serde(default)]
    pub product: Option<String>,
    #[serde(default)]
    pub manufacturer: Option<String>,
    pub control: UsbRuntimePmControl,
    pub runtime_status: UsbRuntimePmStatus,
    /// Autosuspend delay in milliseconds; negative means kernel-disabled.
    #[serde(default)]
    pub autosuspend_delay_ms: Option<i64>,
}

impl UsbRuntimePmDevice {
    /// Trim provider-supplied strings while preserving the reported values.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        self.bus_id = self.bus_id.trim().to_owned();
        self.vendor_id = trim_optional(self.vendor_id);
        self.product_id = trim_optional(self.product_id);
        self.product = trim_optional(self.product);
        self.manufacturer = trim_optional(self.manufacturer);
        self
    }

    /// Whether the device is actively powered while manual `on` blocks
    /// autosuspend: the actionable attention state.
    #[must_use]
    pub fn holds_power_manually(&self) -> bool {
        self.control == UsbRuntimePmControl::On && self.runtime_status == UsbRuntimePmStatus::Active
    }

    /// Whether autosuspend is kernel-managed (`auto`) and currently suspended.
    #[must_use]
    pub fn autosuspended(&self) -> bool {
        self.control == UsbRuntimePmControl::Auto
            && self.runtime_status == UsbRuntimePmStatus::Suspended
    }

    /// Whether the autosuspend delay is enabled (non-negative).
    #[must_use]
    pub fn autosuspend_delay_enabled(&self) -> Option<bool> {
        self.autosuspend_delay_ms.map(|delay| delay >= 0)
    }

    /// Human-readable identity, falling back to the bus id when no product is
    /// reported.
    #[must_use]
    pub fn display_identity(&self) -> &str {
        self.product
            .as_deref()
            .filter(|product| !product.is_empty())
            .unwrap_or(&self.bus_id)
    }

    /// Identity pair formatted as `vvvv:pppp` when both ids are present.
    #[must_use]
    pub fn id_pair(&self) -> Option<String> {
        let vendor = self.vendor_id.as_deref()?;
        let product = self.product_id.as_deref()?;
        Some(format!("{vendor}:{product}"))
    }
}

fn trim_optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Bounded audit of observed USB runtime-PM devices.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbRuntimePmAudit {
    pub devices: Vec<UsbRuntimePmDevice>,
    /// Observed distinct devices omitted by the deterministic bound.
    #[serde(default)]
    pub truncated_count: u64,
}

impl UsbRuntimePmAudit {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.devices.is_empty() && self.truncated_count == 0
    }

    #[must_use]
    pub fn auto_count(&self) -> usize {
        self.devices
            .iter()
            .filter(|device| device.control == UsbRuntimePmControl::Auto)
            .count()
    }

    #[must_use]
    pub fn on_count(&self) -> usize {
        self.devices
            .iter()
            .filter(|device| device.control == UsbRuntimePmControl::On)
            .count()
    }

    #[must_use]
    pub fn active_count(&self) -> usize {
        self.devices
            .iter()
            .filter(|device| device.runtime_status == UsbRuntimePmStatus::Active)
            .count()
    }

    #[must_use]
    pub fn suspended_count(&self) -> usize {
        self.devices
            .iter()
            .filter(|device| device.runtime_status == UsbRuntimePmStatus::Suspended)
            .count()
    }

    /// Devices actively holding power while manual `on` blocks autosuspend.
    #[must_use]
    pub fn manual_power_holds(&self) -> usize {
        self.devices
            .iter()
            .filter(|device| device.holds_power_manually())
            .count()
    }

    /// Devices with kernel-managed autosuspend currently suspended.
    #[must_use]
    pub fn autosuspended_count(&self) -> usize {
        self.devices
            .iter()
            .filter(|device| device.autosuspended())
            .count()
    }
}

fn attention_rank(device: &UsbRuntimePmDevice) -> (u8, u8, u8) {
    let control_rank = match device.control {
        UsbRuntimePmControl::On => 0,
        UsbRuntimePmControl::Unknown => 1,
        UsbRuntimePmControl::Auto => 2,
    };
    let status_rank = match device.runtime_status {
        UsbRuntimePmStatus::Active => 0,
        UsbRuntimePmStatus::Suspending => 1,
        UsbRuntimePmStatus::Unsuspending => 2,
        UsbRuntimePmStatus::Unknown => 3,
        UsbRuntimePmStatus::Suspended => 4,
        UsbRuntimePmStatus::Unsupported => 5,
    };
    let delay_rank = match device.autosuspend_delay_enabled() {
        Some(false) => 0,
        Some(true) => 1,
        None => 2,
    };
    (control_rank, status_rank, delay_rank)
}

/// Fold observed USB runtime-PM devices into one deterministic bounded audit.
///
/// Devices are normalized (surrounding whitespace trimmed), exact duplicates
/// removed, and ordered by attention: manual `on` policy first, then active
/// devices, then unknown/disabled autosuspend state, with stable identity
/// tie-breaks. At most [`MAX_USB_RUNTIME_PM_DEVICES`] devices are carried; the
/// omitted remainder is reported through [`UsbRuntimePmAudit::truncated_count`].
#[must_use]
pub fn usb_runtime_pm_audit(observations: Vec<UsbRuntimePmDevice>) -> UsbRuntimePmAudit {
    let mut devices: Vec<UsbRuntimePmDevice> = observations
        .into_iter()
        .map(UsbRuntimePmDevice::normalized)
        .collect();
    devices.sort_by(|left, right| {
        attention_rank(left)
            .cmp(&attention_rank(right))
            .then_with(|| left.bus_id.cmp(&right.bus_id))
            .then_with(|| left.product.cmp(&right.product))
            .then_with(|| left.vendor_id.cmp(&right.vendor_id))
            .then_with(|| left.product_id.cmp(&right.product_id))
            .then_with(|| left.runtime_status.cmp(&right.runtime_status))
            .then_with(|| left.control.cmp(&right.control))
            .then_with(|| left.autosuspend_delay_ms.cmp(&right.autosuspend_delay_ms))
    });
    devices.dedup();
    let total = devices.len();
    devices.truncate(MAX_USB_RUNTIME_PM_DEVICES);
    let truncated_count = u64::try_from(total.saturating_sub(devices.len())).unwrap_or(u64::MAX);
    UsbRuntimePmAudit {
        devices,
        truncated_count,
    }
}
