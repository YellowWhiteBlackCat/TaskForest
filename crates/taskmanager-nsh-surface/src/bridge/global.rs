//! Help, About and the app-wide read-only navigation routes.
//! LocalBar remains the only owner of document presence.

use std::time::SystemTime;

use taskforest_contract::{CapabilityId, CapabilityStatus};
use taskforest_core::core::time::unix_millis;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_application::{
    AppAction, AppPage, ShellUiActionIntent, UrlOpenRequest, request_submission_failure,
};
use taskmanager_assets::product::REPOSITORY_URL;

use super::{LocalBar, PageKind, Session, SessionStatus, SystemIntent, ViewModel};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobalPanel {
    Help,
    About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobalAction {
    Page(AppPage),
    Help,
    Settings,
    Alerts,
    Refresh,
    Search,
    Columns,
    SavedViews,
    About,
    SystemInformation,
    RunTask,
    Repository,
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunTaskAvailability {
    Available,
    Demo,
    #[default]
    Unavailable,
}

impl RunTaskAvailability {
    #[must_use]
    pub const fn reason_key(self) -> Option<&'static str> {
        match self {
            Self::Available => None,
            Self::Demo => Some("help.run_task_demo"),
            Self::Unavailable => Some("feedback.provider_unavailable"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Region {
    Page,
    Help,
    About,
    Settings,
    Columns,
    Other,
}

impl Region {
    const fn current(bar: LocalBar, shell_panel: bool) -> Self {
        match bar {
            LocalBar::None if !shell_panel => Self::Page,
            LocalBar::Help => Self::Help,
            LocalBar::AboutApp => Self::About,
            LocalBar::Settings => Self::Settings,
            LocalBar::Columns => Self::Columns,
            _ => Self::Other,
        }
    }

    const fn allows(self, action: GlobalAction) -> bool {
        match action {
            GlobalAction::Help => {
                matches!(self, Self::Page | Self::Help | Self::About | Self::Settings)
            }
            GlobalAction::Page(_)
            | GlobalAction::Settings
            | GlobalAction::About
            | GlobalAction::RunTask => matches!(self, Self::Page | Self::Help),
            GlobalAction::SavedViews => matches!(self, Self::Page | Self::Settings),
            GlobalAction::SystemInformation => matches!(self, Self::Page | Self::About),
            GlobalAction::Repository => matches!(self, Self::About),
            GlobalAction::Close => matches!(self, Self::Help | Self::About),
            GlobalAction::Columns => matches!(self, Self::Page | Self::Columns),
            GlobalAction::Alerts | GlobalAction::Refresh | GlobalAction::Search => {
                matches!(self, Self::Page)
            }
        }
    }
}

impl ViewModel {
    #[must_use]
    pub const fn global_panel(&self) -> Option<GlobalPanel> {
        match self.local_bar {
            LocalBar::Help => Some(GlobalPanel::Help),
            LocalBar::AboutApp => Some(GlobalPanel::About),
            _ => None,
        }
    }

    /// Both keymap adapters respect the same modal priority. The host still
    /// decides whether its focused editor owns the physical keystroke.
    #[must_use]
    pub fn shortcut_allowed(&self, action: GlobalAction) -> bool {
        self.overlay.is_none()
            && self.status != SessionStatus::Failed
            && (action != GlobalAction::Columns || self.page == PageKind::Applications)
            && (action != GlobalAction::SavedViews
                || matches!(self.page, PageKind::Applications | PageKind::System))
            && Region::current(self.local_bar, self.properties.is_some()).allows(action)
    }
}

impl Session {
    /// Dispatch typed shell routes, not a second command router. Search
    /// focus and the measured refresh affordance are handled by each host.
    pub fn global_action(&mut self, action: GlobalAction) {
        if self.confirmation_active()
            || self.failed.is_some()
            || !Region::current(self.local_bar, self.shell.interaction_surface().is_some())
                .allows(action)
        {
            return;
        }
        match action {
            GlobalAction::Page(page) => {
                self.dismiss_panel();
                self.act(AppAction::SelectPage(page));
            }
            GlobalAction::Help if self.local_bar == LocalBar::Help => self.close_help(),
            GlobalAction::Help => {
                self.finish_search();
                self.open_help();
            }
            GlobalAction::Settings => self.open_settings(),
            GlobalAction::About => self.open_about_app(),
            GlobalAction::Alerts => self.open_alerts(),
            GlobalAction::Columns if self.local_bar == LocalBar::Columns => self.close_columns(),
            GlobalAction::Columns => self.open_columns(),
            GlobalAction::SavedViews
                if matches!(self.shell.page(), AppPage::Applications | AppPage::System) =>
            {
                self.open_saved_views()
            }
            GlobalAction::SavedViews => {}
            GlobalAction::SystemInformation => {
                self.dismiss_panel();
                self.act(AppAction::SelectPage(AppPage::System));
                self.system_intent(SystemIntent::Section(SystemPageSection::Hardware));
            }
            GlobalAction::RunTask => self.open_run_task(),
            GlobalAction::Close => self.dismiss_panel(),
            GlobalAction::Repository => self.request_product_repository(),
            GlobalAction::Search | GlobalAction::Refresh => {}
        }
    }

    /// Registration is the initial authority for a one-shot integration
    /// port. A registered untouched provider starts TemporarilyUnavailable
    /// until its first result; requiring Available would make the first
    /// explicit request impossible. Known hard failures stay unavailable.
    fn integration_offered(&self, id: &CapabilityId) -> bool {
        !self.demo
            && self.platform.as_ref().is_some_and(|platform| {
                platform
                    .capabilities()
                    .snapshot()
                    .get(id)
                    .is_some_and(|descriptor| {
                        !descriptor.providers.is_empty()
                            && matches!(
                                descriptor.status,
                                CapabilityStatus::Available
                                    | CapabilityStatus::Degraded(_)
                                    | CapabilityStatus::TemporarilyUnavailable
                                    | CapabilityStatus::Stale
                            )
                    })
            })
    }

    pub(super) fn run_task_availability(&self) -> RunTaskAvailability {
        if self.demo {
            RunTaskAvailability::Demo
        } else if self.integration_offered(&CapabilityId::COMMAND_LAUNCH) {
            RunTaskAvailability::Available
        } else {
            RunTaskAvailability::Unavailable
        }
    }

    pub(super) fn repository_available(&self) -> bool {
        self.local_bar == LocalBar::AboutApp && self.integration_offered(&CapabilityId::URL_OPEN)
    }

    fn request_product_repository(&mut self) {
        if !self.repository_available() {
            return;
        }
        let Some(platform) = self.platform.as_mut() else {
            return;
        };
        let request = UrlOpenRequest {
            url: REPOSITORY_URL.to_owned(),
        };
        let attempt = self
            .shell
            .begin_shell_ui_action(ShellUiActionIntent::OpenUrl(request.clone()));
        match platform.submit_url_open(request, unix_millis(SystemTime::now())) {
            Ok(id) => {
                let _ = self.shell.accept_shell_ui_action(attempt, id);
            }
            Err(error) => {
                let _ = self
                    .shell
                    .reject_shell_ui_action(attempt, request_submission_failure(error.kind));
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_global_tests.rs"]
mod tests;
