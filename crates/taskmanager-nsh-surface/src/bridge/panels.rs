//! Ownership of the side panel is independent of the shell's confirmation
//! and of detached chart windows. Replacing a panel must release its
//! request session just as an explicit Close would.

use super::{Session, ViewModel};

/// The one frontend-local bar surface open at a time, mirroring GPUI's
/// single window-surface slot (About / Settings / Alerts are not shell
/// interaction surfaces, so the bridge owns this presence state).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum LocalBar {
    #[default]
    None,
    About,
    Settings,
    Alerts,
    AboutApp,
    Help,
    ServiceDetails,
    StartupBoot,
    RunTask,
    Affinity,
    ResourceLimits,
    Diagnostic,
    FirstRun,
    Containers,
    SystemHealth,
    SmartDetails,
    AlertRules,
    Events,
    SavedViews,
    Columns,
    Workbench,
    FileOccupation,
    PortBrowser,
}

impl ViewModel {
    /// Boot evidence shares the existing inspector slot.
    #[must_use]
    pub fn startup_boot_open(&self) -> bool {
        self.local_bar == LocalBar::StartupBoot
    }

    /// A host may reserve its detail area only when there is a panel to show.
    #[must_use]
    pub fn has_panel(&self) -> bool {
        self.local_bar != LocalBar::None || self.properties.is_some()
    }
}

impl Session {
    /// Open a frontend-local panel. An armed confirmation owns input until
    /// explicitly cancelled or confirmed; a stale click may not cover it.
    pub(super) fn show_bar(&mut self, bar: LocalBar) -> bool {
        if self.confirmation_active() || self.failed.is_some() {
            return false;
        }
        if self.local_bar != bar {
            self.dismiss_panel();
            self.finish_search();
            self.cancel_col_drag();
            self.local_bar = bar;
        }
        true
    }

    /// Close only the current panel. In particular, the generic close button
    /// must never resolve a newly arrived confirmation or a detached chart.
    pub fn dismiss_panel(&mut self) {
        if self.confirmation_active() {
            return;
        }
        match self.local_bar {
            LocalBar::None => {
                if self.shell.process_properties_target().is_some() {
                    self.close_properties();
                }
            }
            LocalBar::About => self.close_about(),
            LocalBar::AboutApp => self.close_about_app(),
            LocalBar::Affinity => self.close_affinity(),
            LocalBar::AlertRules => self.close_alert_rules(),
            LocalBar::Alerts => self.close_alerts(),
            LocalBar::Columns => self.close_columns(),
            LocalBar::Containers => self.close_containers(),
            LocalBar::Diagnostic => self.close_diagnostic(),
            LocalBar::Events => self.close_alert_events(),
            LocalBar::FileOccupation => self.close_file_occupation(),
            LocalBar::PortBrowser => self.close_port_browser(),
            LocalBar::FirstRun => self.close_first_run(),
            LocalBar::Help => self.close_help(),
            LocalBar::ResourceLimits => self.close_resource_limits(),
            LocalBar::RunTask => self.close_run_task(),
            LocalBar::SavedViews => self.close_saved_views(),
            LocalBar::ServiceDetails => self.close_service_details(),
            LocalBar::Settings => self.close_settings(),
            LocalBar::SmartDetails => self.close_smart_details(),
            LocalBar::StartupBoot => self.close_bar(LocalBar::StartupBoot),
            LocalBar::SystemHealth => self.close_health(),
            LocalBar::Workbench => self.close_workbench(),
        }
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_panels_tests.rs"]
mod tests;
