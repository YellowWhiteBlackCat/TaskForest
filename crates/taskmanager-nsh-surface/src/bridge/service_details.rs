//! The NSH service-session adapters reuse the shell's existing lifecycle
//! and correlation. Shared catalog and document projections serve both hosts.

pub(crate) mod catalog;
mod document;

pub use catalog::{ServiceColumn, ServiceControlBlock, ServiceControls, ServicesSourceNotice};
pub use document::{
    ServiceDetailSection, ServiceDetailsLease, ServiceDetailsView, ServiceLogAction,
    ServiceLogControl, ServiceLogLine, ServiceLogSource, ServiceLogView,
};

use std::time::SystemTime;
use taskforest_contract::CapabilityId;
use taskforest_core::core::services::ServiceLogEntry;
use taskforest_core::core::services::{
    ServiceItem, ServiceLogErrorKind, ServiceLogFailure, ServiceLogLevelFilter,
    ServiceLogTimeFilter, ServiceStatus,
};
use taskforest_core::core::time::unix_millis;
use taskmanager_application::i18n::{service_scope_label, t};
use taskmanager_application::service_submission_failure;
use taskmanager_shell::InventoryRowAnchor;
use taskmanager_shell::presentation::ALERT_MARKER;

use crate::text::one_line;
use taskmanager_shell::service_cycle_members;
use taskmanager_shell::{InventoryRowId, ShellApp, queue_effect_result};

use super::{ListRow, LocalBar, MAX_ROWS, Session};

impl Session {
    /// Open details for the same target that supplied an action button.
    pub fn open_service_details_for(&mut self, target: &InventoryRowAnchor) {
        if self.service_is_selected(target) {
            self.open_service_details();
        }
    }

    /// Open the frontend-local service-details bar for the cursor service:
    /// dependencies through the shared shell effect, then the shell-owned
    /// log stream (initial query) plus a one-shot snapshot fill — the
    /// renderer-neutral composed-track path every frontend drives.
    pub fn open_service_details(&mut self) {
        if self.local_bar == LocalBar::ServiceDetails {
            return;
        }
        let Some(service) = self.selected_service().cloned() else {
            return;
        };
        if !self.show_bar(LocalBar::ServiceDetails) {
            return;
        }
        self.service_details_opening = self.service_details_opening.wrapping_add(1);
        self.service_log_copy_feedback = None;
        self.service_log_export_notice = None;
        if self.shell.service_dependencies.target() != Some(&service.id)
            && self
                .inventory_capability_failure(&CapabilityId::SERVICE_DEPENDENCIES)
                .is_none()
        {
            let effect = ShellApp::request_service_dependencies(service.id.clone());
            self.queue(Some(effect));
        }
        let can_follow = self
            .inventory_capability_failure(&CapabilityId::SERVICE_LOG_STREAM)
            .is_none();
        let can_snapshot = self
            .inventory_capability_failure(&CapabilityId::SERVICE_LOGS)
            .is_none();
        if can_follow || can_snapshot {
            let stream_effect = self.shell.open_service_log_for(service.id.clone());
            if can_follow {
                self.queue(stream_effect);
            }
            if can_snapshot {
                self.refresh_service_logs();
            }
        }
    }

    /// Close the service-details bar and its log stream.
    pub fn close_service_details(&mut self) {
        self.shell.service_dependencies.close();
        self.shell.close_service_log();
        if let Some(session) = self.service_log_export.as_mut() {
            session.close();
        }
        self.service_log_export_notice = None;
        self.close_bar(LocalBar::ServiceDetails);
    }

    /// Refresh the open log stream with a fresh one-shot snapshot.
    pub fn refresh_service_logs(&mut self) {
        if self.shell.pending_confirmation().is_some()
            || self
                .inventory_capability_failure(&CapabilityId::SERVICE_LOGS)
                .is_some()
        {
            return;
        }
        let Some(service_id) = self
            .selected_log_service()
            .map(|service| service.id.clone())
        else {
            return;
        };
        let effect = ShellApp::request_service_log_snapshot(service_id);
        if let Some(platform) = self.platform.as_mut()
            && let Err(kind) = queue_effect_result(&mut self.shell, platform, effect)
            && let Some(open) = self.shell.service_log.as_mut()
        {
            let failure = service_submission_failure(kind);
            open.feed.observe_snapshot_failure(ServiceLogFailure {
                kind: ServiceLogErrorKind::from_failure(failure),
                detail: None,
            });
        }
    }

    fn accepts_service_log(&self, lease: &ServiceDetailsLease) -> bool {
        self.log_controls_ready()
            && self.service_details_opening == lease.opening
            && self
                .selected_log_service()
                .is_some_and(|service| service.id == lease.id)
    }

    /// Dispatch only from the still-open inspector that painted the item.
    /// Copy returns exactly the current visible entries for the host port.
    pub fn service_log_action_for(
        &mut self,
        lease: &ServiceDetailsLease,
        action: ServiceLogAction,
    ) -> Option<String> {
        let now_micros = unix_millis(SystemTime::now()) * 1000;
        if !self.accepts_service_log(lease) || !self.allows_service_log_action(action, now_micros) {
            return None;
        }
        match action {
            ServiceLogAction::Refresh => self.refresh_service_logs(),
            ServiceLogAction::Follow => self.toggle_service_log_follow(),
            ServiceLogAction::Pause => self.toggle_service_log_pause(),
            ServiceLogAction::Level => self.cycle_service_log_level(),
            ServiceLogAction::Time => self.cycle_service_log_time(),
            ServiceLogAction::Copy => return self.service_log_copy_text(now_micros),
            ServiceLogAction::Export => self.export_service_logs(now_micros),
        }
        None
    }

    /// A delayed clipboard receipt belongs to this exact panel opening,
    /// not a newly opened panel for the very same service.
    pub fn finish_service_log_copy(
        &mut self,
        lease: &ServiceDetailsLease,
        feedback: ServiceLogCopyFeedback,
    ) {
        if self.accepts_service_log(lease) && !self.demo {
            self.service_log_copy_feedback = Some(feedback);
        }
    }

    pub(super) fn log_controls_ready(&self) -> bool {
        self.local_bar == LocalBar::ServiceDetails
            && !self.confirmation_active()
            && self.selected_log_service().is_some()
    }
}

/// Transient copy-outcome feedback for the service-log section
/// (GPUI `ServiceLogCopyFeedback` parity).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceLogCopyFeedback {
    Copied,
    Requested,
    NoData,
    Failed,
}

impl ServiceLogCopyFeedback {
    /// Owner locale key for the feedback line.
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Copied => "hint.copied",
            Self::Requested => "svc.logs_copy_requested",
            Self::NoData => "svc.logs_nothing_to_copy",
            Self::Failed => "svc.logs_copy_failed",
        }
    }
}

/// Status filter for the Services list (GPUI `ServiceFilter` parity:
/// frontend-local state over the shell-owned query/sort projection).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ServiceFilter {
    #[default]
    All,
    Active,
    Inactive,
    Failed,
}

impl ServiceFilter {
    fn matches(self, status: ServiceStatus) -> bool {
        match self {
            Self::All => true,
            Self::Active => status == ServiceStatus::Active,
            Self::Inactive => status == ServiceStatus::Inactive,
            Self::Failed => status == ServiceStatus::Failed,
        }
    }

    pub const ALL: [Self; 4] = [Self::All, Self::Active, Self::Inactive, Self::Failed];

    /// Owner locale key for the filter pill label.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::All => "common.all",
            Self::Active => "svc.active",
            Self::Inactive => "svc.inactive",
            Self::Failed => "svc.failed",
        }
    }

    /// Stable view-model token for the active filter.
    #[must_use]
    pub const fn id_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Active => "active",
            Self::Inactive => "inactive",
            Self::Failed => "failed",
        }
    }
}

/// Shared order for navigation, control validation, and the painted page.
pub(super) fn filtered_services(
    mut visible: Vec<&ServiceItem>,
    filter: ServiceFilter,
) -> Vec<&ServiceItem> {
    visible.retain(|service| filter.matches(service.status));
    visible
}

/// Bound visible service rows in shared sort/query order with the
/// status filter applied: typed status token + description detail,
/// and the warning marker on dependency-cycle members (GPUI paints
/// the same membership as a warning icon on the name cell).
pub(super) fn service_rows(shell: &ShellApp, filter: ServiceFilter, start: usize) -> Vec<ListRow> {
    let visible = shell.visible_services();
    let cycle_members = service_cycle_members(visible.iter().copied());
    filtered_services(visible, filter)
        .into_iter()
        .skip(start)
        .take(MAX_ROWS)
        .map(|service| ListRow {
            inventory_facts: None,
            anchor: InventoryRowId::from_service(service)
                .and_then(|id| shell.anchor_inventory_row(&id)),
            key: service.id.as_str().to_owned(),
            title: if cycle_members.contains(&service.id) {
                format!("{ALERT_MARKER} {}", one_line(&service.name))
            } else {
                one_line(&service.name).into_owned()
            },
            detail: match service.scope {
                Some(scope) => format!(
                    "[{}] {}",
                    service_scope_label(scope),
                    one_line(&service.description)
                ),
                None => one_line(&service.description).into_owned(),
            },
            service_status: Some(service.status),
            enabled: false,
        })
        .collect()
}

/// GPUI log pill labels for the feed level filter.
pub(super) fn log_level_label(filter: ServiceLogLevelFilter) -> &'static str {
    match filter {
        ServiceLogLevelFilter::All => t("svc.logs_level_all"),
        ServiceLogLevelFilter::Errors => t("svc.logs_level_errors"),
        ServiceLogLevelFilter::WarningsAndErrors => t("svc.logs_level_warnings"),
        ServiceLogLevelFilter::InfoAndAbove => t("svc.logs_level_info"),
    }
}

/// GPUI log pill labels for the feed time filter.
pub(super) fn log_time_label(filter: ServiceLogTimeFilter) -> &'static str {
    match filter {
        ServiceLogTimeFilter::All => t("svc.logs_time_all"),
        ServiceLogTimeFilter::LastHour => t("svc.logs_time_hour"),
        ServiceLogTimeFilter::LastDay => t("svc.logs_time_day"),
    }
}

/// Visible feed entries in GPUI's `[Level] message` spelling; `None`
/// when the feed shows nothing (the copy-outcome no-data case).
pub(super) fn visible_log_lines(shell: &ShellApp, now_micros: u64) -> Option<Vec<String>> {
    match shell.visible_service_log_entries(now_micros) {
        Some(entries) if !entries.is_empty() => {
            Some(entries.iter().map(|entry| log_entry_text(entry)).collect())
        }
        _ => None,
    }
}

fn log_entry_text(entry: &ServiceLogEntry) -> String {
    format!("[{:?}] {}", entry.level, one_line(&entry.message))
}

/// GPUI export file name: the display name sanitized to
/// `[A-Za-z0-9_-]` (everything else `-`) under the
/// `taskmanager-{name}-logs.json` pattern.
pub(super) fn service_logs_export_file_name(display_name: &str) -> String {
    let safe_name: String = display_name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || "-_".contains(character) {
                character
            } else {
                '-'
            }
        })
        .collect();
    format!("taskmanager-{safe_name}-logs.json")
}

/// GPUI export payload: the pretty JSON serialization of the visible
/// entries (the same typed facts, never the rendered text lines).
pub(super) fn service_logs_export_contents(entries: &[ServiceLogEntry]) -> Result<String, String> {
    serde_json::to_string_pretty(entries).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_service_workspace_tests.rs"]
mod tests;
