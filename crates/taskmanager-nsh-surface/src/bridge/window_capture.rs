//! NSH adapter for the shared current-window PNG capture intent.
//!
//! Native capture and atomic publication stay in app-host; this module only
//! owns the request session and binds the typed notice to the shell feedback
//! line.

use taskmanager_app_host::WindowCaptureClient;
use taskmanager_application::session_slot::SessionSlot;
use taskmanager_application::window_capture::{
    WindowCaptureSession, drain_window_capture_completions, request_current_window_capture,
};

use super::Session;

pub(crate) type NshWindowCaptureRuntime = SessionSlot<WindowCaptureSession<WindowCaptureClient>>;

impl Session {
    /// Submit one current-window capture request. The typed unavailable,
    /// busy, queued and failed states all flow through the shell feedback
    /// line; the caller only learns whether a request was submitted.
    pub fn request_current_window_capture(&mut self) -> bool {
        let outcome = request_current_window_capture(
            self.window_capture.active_mut(),
            std::env::var_os("TM_CAPTURE_WINDOW_OUTPUT"),
        );
        self.shell.report_window_capture_notice(&outcome.notice);
        outcome.submitted
    }

    /// Drain a finished capture into the same feedback line.
    pub(super) fn drain_window_capture_completions(&mut self) -> bool {
        let (changed, notice) = drain_window_capture_completions(self.window_capture.active_mut());
        if let Some(notice) = notice {
            self.shell.report_window_capture_notice(&notice);
        }
        changed
    }

    /// Dismiss the active point-of-action notice. The shell owns the
    /// lifecycle, so the toast's close control goes through the owner
    /// instead of hiding a local copy of the text.
    pub fn clear_feedback_notice(&mut self) {
        self.shell.clear_feedback_notice();
    }
}

#[cfg(test)]
#[path = "../../tests/headless/window_capture_tests.rs"]
mod tests;
