//! Desktop alert-notification delivery: drains typed notification
//! requests from the shared shell queue and routes each through
//! the shared effect lane with its severity-prefixed title.

use taskmanager_application::i18n::alert_severity_label;
use taskmanager_application::{DesktopNotificationRequest, PlatformEffect};

use super::Session;

impl Session {
    /// Drain pending typed alert-notification requests and submit
    /// each through the shared platform effect lane. Demo sessions
    /// (no platform) still drain the shared queue so requests never
    /// accumulate undelivered.
    pub(super) fn drain_alert_notifications(&mut self) {
        let requests = self.shell.drain_alert_notifications();
        if requests.is_empty() {
            return;
        }
        for request in requests {
            let title = format!(
                "{} \u{2014} {}",
                alert_severity_label(request.severity),
                request.target
            );
            self.queue(Some(PlatformEffect::DesktopNotification(
                DesktopNotificationRequest { title, ..request },
            )));
        }
    }
}
