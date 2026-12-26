//! Display backlight brightness, panel refresh correlation, and estimated
//! backlight power consumption.
//!
//! The provider supplies sysfs brightness and power-state facts plus the DRM
//! connector the backlight belongs to. Core matches that connector against the
//! static display inventory for the panel's refresh rate and computes the
//! documented linear power estimate; a missing connector, refresh, brightness
//! denominator, or power state stays typed `None` instead of a fabricated zero.

use serde::{Deserialize, Serialize};

use crate::core::hardware::DisplayInfo;

/// Maximum display backlight records carried by one audit.
pub const MAX_DISPLAY_BACKLIGHTS: usize = 16;

/// Documented nominal full-scale panel backlight ceiling used by the linear
/// estimate. This is a clearly labelled *estimate model*, not a measured
/// wattage source; consumers must present it as an estimate.
pub const DISPLAY_BACKLIGHT_ESTIMATE_FULL_POWER_W: f64 = 4.5;

/// One panel backlight device observed through the platform sysfs view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayBacklightReading {
    /// Native backlight class device name (for example `intel_backlight`).
    pub device: String,
    /// DRM connector joined from the backlight device's parent link, when the
    /// platform proves it (for example `eDP-1`).
    #[serde(default)]
    pub connector: Option<String>,
    pub brightness: u32,
    /// Kernel-reported effective brightness when exposed.
    #[serde(default)]
    pub actual_brightness: Option<u32>,
    pub max_brightness: u32,
    /// Kernel blank/power state (`0` is unblanked/on, non-zero is powered
    /// down); `None` when the platform exposes no power-state node.
    #[serde(default)]
    pub bl_power: Option<u32>,
    #[serde(default)]
    pub backlight_type: Option<String>,
    #[serde(default)]
    pub scale: Option<String>,
}

impl DisplayBacklightReading {
    #[must_use]
    pub fn normalized(mut self) -> Self {
        self.device = self.device.trim().to_owned();
        self.connector = self.connector.and_then(|value| {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        });
        self.backlight_type = self.backlight_type.and_then(|value| {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        });
        self.scale = self.scale.and_then(|value| {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        });
        self
    }

    /// Brightness level the kernel reports as currently effective.
    #[must_use]
    pub fn effective_brightness(&self) -> u32 {
        self.actual_brightness.unwrap_or(self.brightness)
    }

    /// Effective brightness as a 0.0..=1.0 fraction of `max_brightness`.
    /// Returns `None` when the maximum is zero.
    #[must_use]
    pub fn brightness_fraction(&self) -> Option<f64> {
        if self.max_brightness == 0 {
            return None;
        }
        let fraction = f64::from(self.effective_brightness()) / f64::from(self.max_brightness);
        Some(fraction.clamp(0.0, 1.0))
    }

    /// Effective brightness on the shared 0..=100 percent scale.
    #[must_use]
    pub fn brightness_pct(&self) -> Option<f32> {
        self.brightness_fraction()
            .map(|fraction| (fraction * 100.0) as f32)
    }

    /// Whether the panel backlight is powered on. `None` when the platform has
    /// no `bl_power` fact.
    #[must_use]
    pub fn power_on(&self) -> Option<bool> {
        self.bl_power.map(|state| state == 0)
    }

    /// Connector identity when known, otherwise the backlight device name.
    #[must_use]
    pub fn display_identity(&self) -> &str {
        self.connector.as_deref().unwrap_or(&self.device)
    }

    /// Estimated backlight power in watts from the documented linear model.
    /// A blanked panel estimates zero; an unknown power state, zero maximum,
    /// or unknown connector-independent brightness yields `None`.
    #[must_use]
    pub fn estimated_power_w(&self) -> Option<f64> {
        match self.power_on() {
            Some(false) => Some(0.0),
            Some(true) => self
                .brightness_fraction()
                .map(|fraction| fraction * DISPLAY_BACKLIGHT_ESTIMATE_FULL_POWER_W),
            None => None,
        }
    }
}

/// Bounded audit of observed display backlight devices.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayBacklightAudit {
    pub panels: Vec<DisplayBacklightReading>,
    /// Observed distinct records omitted by the deterministic bound.
    #[serde(default)]
    pub truncated_count: u64,
}

impl DisplayBacklightAudit {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.panels.is_empty() && self.truncated_count == 0
    }

    /// Total estimated backlight power over every carried panel, or `None`
    /// when any panel lacks a usable estimate.
    #[must_use]
    pub fn estimated_total_power_w(&self) -> Option<f64> {
        if self.panels.is_empty() {
            return None;
        }
        let mut total = 0.0;
        for panel in &self.panels {
            total += panel.estimated_power_w()?;
        }
        Some(total)
    }
}

/// One backlight reading correlated with the matching display's refresh rate.
#[derive(Debug, Clone, PartialEq)]
pub struct CorrelatedDisplayBacklight {
    pub reading: DisplayBacklightReading,
    pub refresh_hz: Option<f32>,
    pub estimated_power_w: Option<f64>,
}

/// Fold observed backlight readings into one deterministic bounded audit.
///
/// Readings are normalized, exact duplicates removed, ordered by connector
/// then device name, and bounded to [`MAX_DISPLAY_BACKLIGHTS`]; the remainder
/// is reported through [`DisplayBacklightAudit::truncated_count`].
#[must_use]
pub fn display_backlight_audit(readings: Vec<DisplayBacklightReading>) -> DisplayBacklightAudit {
    let mut panels: Vec<DisplayBacklightReading> = readings
        .into_iter()
        .map(DisplayBacklightReading::normalized)
        .collect();
    panels.sort_by(|left, right| {
        left.connector
            .cmp(&right.connector)
            .then_with(|| left.device.cmp(&right.device))
            .then_with(|| left.brightness.cmp(&right.brightness))
            .then_with(|| left.actual_brightness.cmp(&right.actual_brightness))
            .then_with(|| left.max_brightness.cmp(&right.max_brightness))
            .then_with(|| left.bl_power.cmp(&right.bl_power))
            .then_with(|| left.backlight_type.cmp(&right.backlight_type))
            .then_with(|| left.scale.cmp(&right.scale))
    });
    panels.dedup();
    let total = panels.len();
    panels.truncate(MAX_DISPLAY_BACKLIGHTS);
    let truncated_count = u64::try_from(total.saturating_sub(panels.len())).unwrap_or(u64::MAX);
    DisplayBacklightAudit {
        panels,
        truncated_count,
    }
}

/// Correlate carried backlight readings with static display refresh rates by
/// exact connector match (case-insensitive). A backlight without a connector
/// or a display without a finite positive refresh rate stays `None`; refresh
/// is never borrowed from an unrelated connector.
#[must_use]
pub fn correlate_display_backlights(
    audit: &DisplayBacklightAudit,
    displays: &[DisplayInfo],
) -> Vec<CorrelatedDisplayBacklight> {
    audit
        .panels
        .iter()
        .cloned()
        .map(|reading| {
            let refresh_hz = reading.connector.as_deref().and_then(|connector| {
                displays
                    .iter()
                    .find(|display| display.connector.eq_ignore_ascii_case(connector))
                    .and_then(|display| display.refresh_hz)
                    .filter(|refresh| refresh.is_finite() && *refresh > 0.0)
            });
            let estimated_power_w = reading.estimated_power_w();
            CorrelatedDisplayBacklight {
                reading,
                refresh_hz,
                estimated_power_w,
            }
        })
        .collect()
}
