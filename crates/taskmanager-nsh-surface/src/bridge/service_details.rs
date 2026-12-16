//! Selected-service details text for the ServiceDetails bar.
//!
//! Row order and spellings replicate GPUI's `render_details`: name,
//! description, typed status, load/active/sub states, supervisor
//! diagnostic rows, then the four dependency relations with GPUI's
//! 80-character truncation. The GPUI journal/log feed section is not
//! yet replicated (NSH-0701 Stage 3b); dependency failure folds to
//! empty relations exactly as GPUI's projected-default does. The log
//! section renders the shell-owned feed (`visible_service_log_entries`)
//! with the composed-track availability mapping for the empty states.

use taskforest_core::core::services::ServiceLogEntry;
use taskforest_core::core::services::{
    ServiceDeps, ServiceItem, ServiceLogAvailability, ServiceLogLevelFilter, ServiceLogTimeFilter,
    ServiceRelationKind, ServiceStatus,
};
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::{ALERT_MARKER, missing_value, service_diagnostics_rows};
use taskmanager_shell::service_cycle_members;
use taskmanager_shell::{InventoryRowId, ShellApp};

use super::{ListRow, LocalBar, MAX_ROWS, Session};

impl Session {
    /// Open the frontend-local service-details bar for the cursor service:
    /// dependencies through the shared shell effect, then the shell-owned
    /// log stream (initial query) plus a one-shot snapshot fill — the
    /// renderer-neutral composed-track path every frontend drives.
    pub fn open_service_details(&mut self) {
        let Some(service) = self.selected_service().cloned() else {
            return;
        };
        if !self.show_bar(LocalBar::ServiceDetails) {
            return;
        }
        self.service_log_copy_feedback = None;
        self.service_log_export_notice = None;
        let effect = ShellApp::request_service_dependencies(service.id.clone());
        self.queue(Some(effect));
        let stream_effect = self.shell.open_service_log_for(service.id.clone());
        self.queue(stream_effect);
        self.queue(Some(ShellApp::request_service_log_snapshot(
            service.id.clone(),
        )));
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
        let Some(service_id) = self
            .selected_log_service()
            .map(|service| service.id.clone())
        else {
            return;
        };
        self.queue(Some(ShellApp::request_service_log_snapshot(service_id)));
    }
}

/// Transient copy-outcome feedback for the service-log section
/// (GPUI `ServiceLogCopyFeedback` parity).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceLogCopyFeedback {
    Copied,
    NoData,
}

impl ServiceLogCopyFeedback {
    /// Owner locale key for the feedback line.
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Copied => "hint.copied",
            Self::NoData => "svc.logs_nothing_to_copy",
        }
    }
}

/// Selected-service details text for the ServiceDetails bar.
pub(super) fn service_details_text(
    shell: &ShellApp,
    service: Option<&ServiceItem>,
    now_micros: u64,
) -> String {
    service
        .map(|service| {
            let mut out = format!(
                "{}\n{}: {}\n{}: {}\n{}: {}\n{}: {}\n{}: {}\n{}: {}",
                t("dialog.service_details"),
                t("common.name"),
                service.name,
                t("common.description"),
                service.description,
                t("common.status"),
                service.status,
                t("svc.load_state"),
                service.load_state,
                t("svc.active_state"),
                service.active_state,
                t("svc.sub_state"),
                service.sub_state,
            );
            for (label, value) in service_diagnostics_rows(service.diagnostics()) {
                out.push_str(&format!("\n{label}: {value}"));
            }
            let dependencies = &shell.service_dependencies;
            let own_target = dependencies.target() == Some(&service.id);
            let projected = if own_target {
                dependencies.projected().cloned().unwrap_or_default()
            } else {
                ServiceDeps::default()
            };
            for (key, kind) in [
                ("svc.requires", ServiceRelationKind::Requires),
                ("svc.wants", ServiceRelationKind::Wants),
                ("svc.wanted_by", ServiceRelationKind::WantedBy),
                ("svc.after", ServiceRelationKind::After),
            ] {
                out.push_str(&format!(
                    "\n{}: {}",
                    t(key),
                    format_dependencies(&projected, &kind)
                ));
            }
            if own_target && dependencies.is_loading() {
                out.push_str(&format!("\n{}", t("svc.details_loading")));
            }
            if shell
                .service_log
                .as_ref()
                .and_then(|stream| stream.service_id())
                == Some(&service.id)
            {
                out.push_str(&format!("\n{}", t("svc.logs")));
                for line in log_lines(shell, now_micros) {
                    out.push_str(&format!("\n{line}"));
                }
            }
            out
        })
        .unwrap_or_else(|| t("feedback.target_changed").to_owned())
}

/// GPUI `format_dependencies`: space-joined targets, the shared dash
/// when empty, and an 80-character truncation with an ellipsis.
fn format_dependencies(dependencies: &ServiceDeps, kind: &ServiceRelationKind) -> String {
    const MAX_CHARS: usize = 80;
    let joined = dependencies
        .relation_targets(kind)
        .map(|target| target.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    if joined.is_empty() {
        missing_value()
    } else if joined.chars().count() > MAX_CHARS {
        format!("{}…", joined.chars().take(MAX_CHARS).collect::<String>())
    } else {
        joined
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
            anchor: InventoryRowId::from_service(service)
                .and_then(|id| shell.anchor_inventory_row(&id)),
            key: service.id.as_str().to_owned(),
            title: if cycle_members.contains(&service.id) {
                format!("{ALERT_MARKER} {}", service.name)
            } else {
                service.name.clone()
            },
            detail: format!("{} · {}", service.status.as_str(), service.description),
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

/// Log lines for the details section: visible feed entries in GPUI's
/// `[Level] message` spelling, or the single typed empty-state line
/// for the open stream's provider availability.
fn log_lines(shell: &ShellApp, now_micros: u64) -> Vec<String> {
    match visible_log_lines(shell, now_micros) {
        Some(lines) => lines,
        None => vec![log_empty_text(shell)],
    }
}

/// Visible feed entries in GPUI's `[Level] message` spelling; `None`
/// when the feed shows nothing (the copy-outcome no-data case).
pub(super) fn visible_log_lines(shell: &ShellApp, now_micros: u64) -> Option<Vec<String>> {
    match shell.visible_service_log_entries(now_micros) {
        Some(entries) if !entries.is_empty() => Some(
            entries
                .iter()
                .map(|entry| format!("[{:?}] {}", entry.level, entry.message))
                .collect(),
        ),
        _ => None,
    }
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

fn log_empty_text(shell: &ShellApp) -> String {
    match shell
        .service_log_provider_state()
        .map(|state| state.availability)
    {
        Some(ServiceLogAvailability::Empty) => t("svc.logs_empty").to_owned(),
        Some(ServiceLogAvailability::Loading) => t("svc.logs_loading").to_owned(),
        Some(ServiceLogAvailability::CaughtUp) => t("svc.logs_time_all").to_owned(),
        Some(
            ServiceLogAvailability::Disconnected
            | ServiceLogAvailability::Unavailable
            | ServiceLogAvailability::Stale,
        ) => t("svc.logs_failed").to_owned(),
        // Available with filters hiding every entry, or no provider
        // state yet: the loading spelling is the honest pending line
        // (no fabricated catalog-free text).
        Some(ServiceLogAvailability::Available) | None => t("svc.logs_loading").to_owned(),
    }
}
