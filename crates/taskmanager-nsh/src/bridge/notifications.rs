//! Desktop alert-notification delivery: drains typed notification
//! requests from the shared shell queue and submits each through
//! the platform native notification port with the GPUI
//! severity-prefixed title (GPUI `submit_alert_notifications`
//! parity).

use std::time::SystemTime;

use taskforest_core::core::time::unix_millis;
use taskmanager_application::DesktopNotificationRequest;
use taskmanager_application::i18n::alert_severity_label;

use super::Session;

impl Session {
    /// Drain pending typed alert-notification requests and submit
    /// each through the platform native notification port. Demo
    /// sessions (no platform) still drain the shared queue so
    /// requests never accumulate undelivered.
    pub(super) fn drain_alert_notifications(&mut self) {
        let requests = self.shell.drain_alert_notifications();
        if requests.is_empty() {
            return;
        }
        let Some(platform) = self.platform.as_mut() else {
            return;
        };
        let now_ms = unix_millis(SystemTime::now());
        for request in requests {
            let title = format!(
                "{} \u{2014} {}",
                alert_severity_label(request.severity),
                request.target
            );
            let _ = platform.submit_desktop_notification(
                DesktopNotificationRequest { title, ..request },
                now_ms,
            );
        }
    }
}
