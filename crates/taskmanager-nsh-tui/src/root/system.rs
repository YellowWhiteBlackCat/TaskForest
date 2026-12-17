//! Terminal-only host actions for the shared System projection.

use taskmanager_application::system_timeline::{SystemHistoryWindow, SystemPageSection};
use taskmanager_nsh_surface::bridge::{section_token, PageKind, SystemIntent, ViewModel};

use super::Controls;

/// Preserve the 0.6.x System Dashboard range shortcuts. The System rows
/// already expose these windows as shared choices for pointer/NSH focus; the
/// terminal's bare digits are only a keyboard adapter for that same intent.
pub(super) fn select_history_digit(
    controls: &Controls,
    model: &ViewModel,
    key: &str,
) -> bool {
    if model.page != PageKind::System
        || model.system_section != section_token(SystemPageSection::Dashboard)
    {
        return false;
    }
    let Some(index) = key
        .parse::<usize>()
        .ok()
        .and_then(|digit| digit.checked_sub(1))
    else {
        return false;
    };
    let Some(window) = SystemHistoryWindow::ALL.get(index).copied() else {
        return false;
    };
    controls.system_choice(SystemIntent::Window(window));
    true
}

impl Controls {
    pub(super) fn copy_system_body(&self) {
        let mut body = None;
        self.apply(|session| body = session.copyable_system_body());
        let Some(body) = body else { return };
        let controls = self.clone();
        self.task(async move {
            let _ = crate::clipboard::request(body).await;
            controls.apply(|_| {});
        });
    }
}
