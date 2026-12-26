//! Power-governance readouts shared by every frontend.
//!
//! Sleep/suspend inhibitor facts arrive from the core owner fold; this module
//! owns the bounded compact rows and their localized labels so each frontend
//! paints the same evidence in the same order.

use taskforest_core::core::hardware::DisplayInfo;
use taskforest_core::core::power::{
    DisplayBacklightAudit, SleepInhibitAudit, UsbRuntimePmAudit, UsbRuntimePmControl,
    UsbRuntimePmStatus, correlate_display_backlights,
};
use taskmanager_application::i18n::{more_rows_label, t};

use super::{observed_percentage, scalar_text};

/// Maximum inhibitor records rendered as explicit detail rows. The summary
/// row still carries the complete blocking/delay counts and any omitted core
/// remainder.
pub const MAX_DISPLAYED_SLEEP_INHIBITORS: usize = 4;

/// Render the inhibitor header: block/delay totals over the carried audit,
/// with an explicit remainder when the core fold truncated records. A
/// collected empty audit reports its clean state rather than vanishing.
#[must_use]
pub fn sleep_inhibit_audit_summary(audit: &SleepInhibitAudit) -> String {
    if audit.is_empty() {
        return t("power.sleep_inhibitors_none").to_owned();
    }
    let mut summary = format!(
        "{} {} · {} {}",
        audit.blocking_count(),
        t("power.sleep_inhibitor_block"),
        audit.delaying_count(),
        t("power.sleep_inhibitor_delay"),
    );
    if audit.truncated_count > 0 {
        summary.push_str(&format!(" · +{}", audit.truncated_count));
    }
    summary
}

/// Render up to four inhibitor records as compact label/value rows in the core
/// owner's deterministic order. Each record carries its mode/transition mask
/// paired with the subject, then its owning PID/UID, then the reported reason
/// when one was provided.
#[must_use]
pub fn sleep_inhibit_audit_rows(audit: &SleepInhibitAudit) -> Vec<(String, String)> {
    let unknown = t("power.sleep_inhibitor_unknown");
    let mut rows = Vec::with_capacity(audit.inhibitors.len().saturating_mul(3));
    for inhibitor in audit.inhibitors.iter().take(MAX_DISPLAYED_SLEEP_INHIBITORS) {
        let mode = t(if inhibitor.mode.is_blocking() {
            "power.sleep_inhibitor_block"
        } else {
            "power.sleep_inhibitor_delay"
        });
        let target = if inhibitor.what.is_empty() {
            unknown
        } else {
            inhibitor.what.as_str()
        };
        let who = if inhibitor.who.is_empty() {
            unknown
        } else {
            inhibitor.who.as_str()
        };
        rows.push((format!("{mode} · {target}"), who.to_owned()));
        rows.push((
            t("power.sleep_inhibitor_pid").to_owned(),
            format!("{} · UID {}", inhibitor.pid, inhibitor.uid),
        ));
        let why = inhibitor.why.trim();
        if !why.is_empty() {
            rows.push((t("power.sleep_inhibitor_why").to_owned(), why.to_owned()));
        }
    }
    let hidden = audit
        .inhibitors
        .len()
        .saturating_sub(MAX_DISPLAYED_SLEEP_INHIBITORS);
    if hidden > 0 {
        rows.push((
            t("power.sleep_inhibitors_more").to_owned(),
            more_rows_label(hidden),
        ));
    }
    rows
}

/// Maximum USB runtime-PM devices rendered as explicit detail rows.
pub const MAX_DISPLAYED_USB_RUNTIME_PM_DEVICES: usize = 4;

/// Render the USB runtime-PM header: kernel-managed (`auto`) versus manual
/// (`on`) control totals over the carried audit, with the omitted core
/// remainder when the bound truncated devices. A collected empty audit
/// reports its clean state.
#[must_use]
pub fn usb_runtime_pm_summary(audit: &UsbRuntimePmAudit) -> String {
    if audit.is_empty() {
        return t("power.usb_pm_none").to_owned();
    }
    let mut summary = format!(
        "{} {} · {} {}",
        audit.auto_count(),
        t("power.usb_pm_auto"),
        audit.on_count(),
        t("power.usb_pm_on"),
    );
    if audit.truncated_count > 0 {
        summary.push_str(&format!(" · +{}", audit.truncated_count));
    }
    summary
}

fn usb_runtime_pm_status_label(status: UsbRuntimePmStatus) -> &'static str {
    t(match status {
        UsbRuntimePmStatus::Active => "power.usb_pm_status_active",
        UsbRuntimePmStatus::Suspended => "power.usb_pm_status_suspended",
        UsbRuntimePmStatus::Suspending => "power.usb_pm_status_suspending",
        UsbRuntimePmStatus::Unsuspending => "power.usb_pm_status_unsuspending",
        UsbRuntimePmStatus::Unsupported => "power.usb_pm_status_unsupported",
        UsbRuntimePmStatus::Unknown => "power.usb_pm_unknown",
    })
}

fn usb_runtime_pm_control_label(control: UsbRuntimePmControl) -> &'static str {
    t(match control {
        UsbRuntimePmControl::Auto => "power.usb_pm_auto",
        UsbRuntimePmControl::On => "power.usb_pm_on",
        UsbRuntimePmControl::Unknown => "power.usb_pm_unknown",
    })
}

/// Render up to four USB devices as compact label/value rows in the core
/// audit's attention order: status and control policy paired with the product
/// identity, then the kernel bus id paired with the vendor:product pair and
/// autosuspend delay.
#[must_use]
pub fn usb_runtime_pm_rows(audit: &UsbRuntimePmAudit) -> Vec<(String, String)> {
    let unknown = t("power.usb_pm_unknown");
    let mut rows = Vec::with_capacity(audit.devices.len().saturating_mul(2));
    for device in audit
        .devices
        .iter()
        .take(MAX_DISPLAYED_USB_RUNTIME_PM_DEVICES)
    {
        let status = usb_runtime_pm_status_label(device.runtime_status);
        let control = usb_runtime_pm_control_label(device.control);
        rows.push((
            format!("{status} · {control}"),
            device.display_identity().to_owned(),
        ));
        let ids = device.id_pair().unwrap_or_else(|| unknown.to_owned());
        let delay = match device.autosuspend_delay_ms {
            Some(delay) if delay < 0 => t("power.usb_pm_disabled").to_owned(),
            Some(delay) => format!("{delay} ms"),
            None => unknown.to_owned(),
        };
        rows.push((device.bus_id.clone(), format!("{ids} · {delay}")));
    }
    let hidden = audit
        .devices
        .len()
        .saturating_sub(MAX_DISPLAYED_USB_RUNTIME_PM_DEVICES);
    if hidden > 0 {
        rows.push((t("power.usb_pm_more").to_owned(), more_rows_label(hidden)));
    }
    rows
}

/// Maximum display backlight panels rendered as explicit detail rows.
pub const MAX_DISPLAYED_DISPLAY_BACKLIGHTS: usize = 4;

/// Render the display-backlight header: total estimated backlight power over
/// the carried panels, with the explicit core remainder when the audit bound
/// truncated panels. A collected empty audit reports its clean state.
#[must_use]
pub fn display_backlight_audit_summary(audit: &DisplayBacklightAudit) -> String {
    if audit.is_empty() {
        return t("power.backlight_none").to_owned();
    }
    let mut summary = format!(
        "{} {}",
        t("power.backlight_est"),
        scalar_text(audit.estimated_total_power_w(), " W"),
    );
    if audit.truncated_count > 0 {
        summary.push_str(&format!(" · +{}", audit.truncated_count));
    }
    summary
}

/// Render up to four backlight panels as compact rows. Each panel's
/// connector identity pairs with its brightness percent and correlated refresh
/// rate, then a power row pairs the panel state with the documented power
/// estimate. Missing refresh/state facts remain localized unknown values.
#[must_use]
pub fn display_backlight_audit_rows(
    audit: &DisplayBacklightAudit,
    displays: &[DisplayInfo],
) -> Vec<(String, String)> {
    let correlated = correlate_display_backlights(audit, displays);
    let mut rows = Vec::with_capacity(correlated.len().saturating_mul(2));
    for panel in correlated.iter().take(MAX_DISPLAYED_DISPLAY_BACKLIGHTS) {
        let reading = &panel.reading;
        let brightness = observed_percentage(reading.brightness_pct().map(f64::from));
        let refresh = panel.refresh_hz.map_or_else(
            || t("power.backlight_unknown").to_owned(),
            |hz| format!("{hz:.1} Hz"),
        );
        rows.push((
            reading.display_identity().to_owned(),
            format!("{brightness} · {refresh}"),
        ));
        let state = match reading.power_on() {
            Some(true) => t("power.backlight_on"),
            Some(false) => t("power.backlight_off"),
            None => t("power.backlight_unknown"),
        };
        let estimate = panel.estimated_power_w.map_or_else(
            || t("power.backlight_unknown").to_owned(),
            |watts| scalar_text(Some(watts), " W"),
        );
        rows.push((
            t("power.backlight_power").to_owned(),
            format!("{state} · {} {estimate}", t("power.backlight_est")),
        ));
    }
    let hidden = correlated
        .len()
        .saturating_sub(MAX_DISPLAYED_DISPLAY_BACKLIGHTS);
    if hidden > 0 {
        rows.push((
            t("power.backlight_more").to_owned(),
            more_rows_label(hidden),
        ));
    }
    rows
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/power_tests.rs"]
mod tests;
