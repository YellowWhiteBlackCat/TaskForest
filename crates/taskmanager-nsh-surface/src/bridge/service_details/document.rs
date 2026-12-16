//! Shared service Details and Logs sections. The NSH views adapt layout,
//! never reclassify diagnostics, permissions, filters or empty outcomes.

use taskforest_contract::CapabilityId;
use taskforest_core::core::services::{
    ServiceItem, ServiceLogAvailability, ServiceLogErrorKind, ServiceLogLevelFilter,
    ServiceLogTimeFilter, ServiceRelationKind,
};
use taskforest_core::core::target::ServiceId;
use taskmanager_application::i18n::{control_error_detail, t};
use taskmanager_shell::presentation::{missing_value, service_diagnostics_rows};

use super::super::{LocalBar, Session};
use super::{log_entry_text, log_level_label, log_time_label};
use crate::text::one_line;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceDetailSection {
    pub title: &'static str,
    pub facts: Vec<(String, String)>,
    pub notice: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ServiceLogAction {
    Refresh,
    Follow,
    Pause,
    Level,
    Time,
    Copy,
    Export,
}

impl ServiceLogAction {
    const ALL: [Self; 7] = [
        Self::Refresh,
        Self::Follow,
        Self::Pause,
        Self::Level,
        Self::Time,
        Self::Copy,
        Self::Export,
    ];

    /// Terminal shortcuts for the exact same controls the desktop paints.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Refresh => "f5",
            Self::Follow => "f",
            Self::Pause => "p",
            Self::Level => "l",
            Self::Time => "t",
            Self::Copy => "c",
            Self::Export => "e",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceLogControl {
    pub action: ServiceLogAction,
    pub label: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceLogView {
    pub title: &'static str,
    pub controls: Vec<ServiceLogControl>,
    pub notice: Option<String>,
    pub rows: Vec<String>,
    pub copy_feedback: Option<&'static str>,
    pub export_notice: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceDetailsView {
    pub title: &'static str,
    pub id: ServiceId,
    pub sections: Vec<ServiceDetailSection>,
    pub logs: ServiceLogView,
}

impl ServiceDetailsView {
    /// Text evidence and the terminal document come from the same ordered
    /// sections and notices that the desktop binds to real rows.
    #[must_use]
    pub fn text(&self) -> String {
        let mut lines = vec![self.title.to_owned()];
        for section in &self.sections {
            lines.push(section.title.to_owned());
            lines.extend(
                section
                    .facts
                    .iter()
                    .map(|(label, value)| format!("{label}: {value}")),
            );
            lines.extend(section.notice.iter().cloned());
        }
        lines.push(self.logs.title.to_owned());
        let options = self
            .logs
            .controls
            .iter()
            .filter(|control| {
                control.enabled
                    && matches!(
                        control.action,
                        ServiceLogAction::Follow
                            | ServiceLogAction::Pause
                            | ServiceLogAction::Level
                            | ServiceLogAction::Time
                    )
            })
            .map(|control| control.label.as_str())
            .collect::<Vec<_>>();
        if !options.is_empty() {
            lines.push(options.join(" · "));
        }
        lines.extend(self.logs.notice.iter().cloned());
        lines.extend(self.logs.rows.iter().cloned());
        lines.extend(self.logs.copy_feedback.map(str::to_owned));
        lines.extend(self.logs.export_notice.iter().cloned());
        lines.join("\n")
    }
}

impl Session {
    pub(in crate::bridge) fn service_details_view(
        &self,
        now_micros: u64,
    ) -> Option<ServiceDetailsView> {
        if self.local_bar != LocalBar::ServiceDetails {
            return None;
        }
        let service = self.selected_service()?;
        let id = service.id.clone();
        let mut facts = vec![
            fact("common.name", &service.name),
            fact("common.description", &service.description),
            fact("common.status", service.status.as_str()),
            fact("svc.load_state", &service.load_state),
            fact("svc.active_state", &service.active_state),
            fact("svc.sub_state", &service.sub_state),
        ];
        facts.extend(
            service_diagnostics_rows(service.diagnostics())
                .into_iter()
                .map(|(label, value)| (label, one_line(&value).into_owned())),
        );
        Some(ServiceDetailsView {
            title: t("dialog.service_details"),
            id,
            sections: vec![
                ServiceDetailSection {
                    title: t("svc.lifecycle"),
                    facts,
                    notice: None,
                },
                self.dependencies_view(service),
            ],
            logs: self.service_log_view(now_micros),
        })
    }

    fn dependencies_view(&self, service: &ServiceItem) -> ServiceDetailSection {
        let dependencies = &self.shell.service_dependencies;
        let own_target = dependencies.target() == Some(&service.id);
        let projected = own_target.then(|| dependencies.projected()).flatten();
        let notice = if let Some(failure) = own_target
            .then(|| dependencies.failure())
            .flatten()
            .or_else(|| self.inventory_capability_failure(&CapabilityId::SERVICE_DEPENDENCIES))
        {
            Some(control_error_detail(failure).to_owned())
        } else if own_target && dependencies.is_loading() {
            Some(t("svc.details_loading").to_owned())
        } else {
            None
        };
        let facts = [
            ("svc.requires", ServiceRelationKind::Requires),
            ("svc.wants", ServiceRelationKind::Wants),
            ("svc.wanted_by", ServiceRelationKind::WantedBy),
            ("svc.after", ServiceRelationKind::After),
        ]
        .into_iter()
        .map(|(key, kind)| {
            let value = projected
                .map(|dependencies| {
                    dependencies
                        .relation_targets(&kind)
                        .map(|id| id.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            // Keep the same bounded dependency teaser as the old GPUI.
            const RELATION_PREVIEW_CHARS: usize = 80;
            let mut chars = value.chars();
            let mut preview = chars
                .by_ref()
                .take(RELATION_PREVIEW_CHARS)
                .collect::<String>();
            if chars.next().is_some() {
                preview.push('…');
            }
            fact(key, &preview)
        })
        .collect();
        ServiceDetailSection {
            title: t("svc.dependencies"),
            facts,
            notice,
        }
    }

    fn service_log_view(&self, now_micros: u64) -> ServiceLogView {
        let open = self
            .selected_log_service()
            .and(self.shell.service_log.as_ref());
        let feed = open.map(|open| &open.feed);
        let snapshot_failure = self.inventory_capability_failure(&CapabilityId::SERVICE_LOGS);
        let stream_failure = self.inventory_capability_failure(&CapabilityId::SERVICE_LOG_STREAM);
        let filtered = self
            .shell
            .visible_service_log_entries(now_micros)
            .filter(|_| feed.is_some())
            .unwrap_or_default();
        let rows: Vec<_> = filtered.iter().map(|entry| log_entry_text(entry)).collect();
        let rows_present = !rows.is_empty();
        let state = feed.map(|feed| &feed.provider);
        // The stream lane may be absent while one-shot snapshots still work.
        // An unsupported follow never hides a good snapshot.
        let notice = if let (Some(snapshot), Some(stream)) = (snapshot_failure, stream_failure) {
            Some(control_error_detail(snapshot.stronger(stream)).to_owned())
        } else if let Some(failure) = state.and_then(|state| state.failure.as_ref()) {
            Some(
                t(match failure.kind {
                    ServiceLogErrorKind::PermissionDenied => "svc.logs_permission_denied",
                    ServiceLogErrorKind::MissingTool | ServiceLogErrorKind::Unsupported => {
                        "svc.logs_unsupported"
                    }
                    ServiceLogErrorKind::TimedOut => "svc.logs_timeout",
                    ServiceLogErrorKind::ProviderFailed
                    | ServiceLogErrorKind::TemporarilyUnavailable => "svc.logs_failed",
                })
                .to_owned(),
            )
        } else if self.demo
            && !rows_present
            && state.is_some_and(|state| state.availability == ServiceLogAvailability::Loading)
        {
            Some(t("demo.no_host_actions").to_owned())
        } else {
            match state.map(|state| state.availability) {
                Some(
                    ServiceLogAvailability::Stale
                    | ServiceLogAvailability::Disconnected
                    | ServiceLogAvailability::Unavailable,
                ) => Some(t("svc.logs_failed").to_owned()),
                Some(ServiceLogAvailability::Loading) | None if !rows_present => {
                    Some(t("svc.logs_loading").to_owned())
                }
                _ if !rows_present => Some(t("svc.logs_empty").to_owned()),
                _ => None,
            }
        };
        let level = log_level_label(feed.map_or(ServiceLogLevelFilter::All, |feed| feed.level));
        let time = log_time_label(feed.map_or(ServiceLogTimeFilter::All, |feed| feed.time));
        let controls = ServiceLogAction::ALL
            .into_iter()
            .map(|action| {
                let enabled = feed.is_some()
                    && match action {
                        ServiceLogAction::Refresh => snapshot_failure.is_none(),
                        ServiceLogAction::Follow => stream_failure.is_none(),
                        ServiceLogAction::Copy | ServiceLogAction::Export => rows_present,
                        ServiceLogAction::Pause
                        | ServiceLogAction::Level
                        | ServiceLogAction::Time => true,
                    };
                let label = match action {
                    ServiceLogAction::Refresh => t("common.refresh").to_owned(),
                    ServiceLogAction::Copy => t("common.copy").to_owned(),
                    ServiceLogAction::Export => t("common.export").to_owned(),
                    ServiceLogAction::Follow => format!(
                        "{}: {}",
                        t("svc.logs_follow"),
                        t(if feed.is_some_and(|feed| feed.follow) && enabled {
                            "common.enabled"
                        } else {
                            "common.disabled"
                        })
                    ),
                    ServiceLogAction::Pause => t(if feed.is_some_and(|feed| feed.paused) {
                        "proc.resume"
                    } else {
                        "svc.logs_pause"
                    })
                    .to_owned(),
                    ServiceLogAction::Level => level.to_owned(),
                    ServiceLogAction::Time => time.to_owned(),
                };
                ServiceLogControl {
                    action,
                    label,
                    enabled,
                }
            })
            .collect();
        ServiceLogView {
            title: t("svc.logs"),
            controls,
            notice,
            rows,
            copy_feedback: self
                .service_log_copy_feedback
                .map(|feedback| t(feedback.label_key())),
            export_notice: self.service_log_export_notice.clone(),
        }
    }
}

fn fact(key: &'static str, value: &str) -> (String, String) {
    let value = one_line(value);
    let value = if value.is_empty() {
        missing_value()
    } else {
        value.into_owned()
    };
    (t(key).to_owned(), value)
}
