//! Shared write-only copy seam for the System Hardware projection.

use taskmanager_application::{AppPage, system_timeline::SystemPageSection};

use super::Session;

impl Session {
    /// Return the complete Hardware section body for a host clipboard port.
    /// The body is the same owner text used by desktop and terminal reports;
    /// other pages and sections fail closed.
    #[must_use]
    pub fn copyable_system_body(&self) -> Option<String> {
        (self.shell.page() == AppPage::System
            && self.system_section == SystemPageSection::Hardware)
            .then(|| self.view_model().system_body)
            .filter(|body| !body.is_empty())
    }
}
