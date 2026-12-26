//! Shared service Details and Logs sections. The NSH views adapt layout,
//! never reclassify diagnostics, permissions, filters or empty outcomes.

use taskforest_contract::{CapabilityId, CapabilityStatus};
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::services::{
    ServiceItem, ServiceLogAvailability, ServiceLogErrorKind, ServiceLogFeed, ServiceLogLevel,
    ServiceLogLevelFilter, ServiceLogProviderState, ServiceLogTimeFilter, ServiceRelationKind,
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

    /// Display the full native shortcut, even on a compact NSH button.
    #[must_use]
    pub const fn shortcut(self) -> &'static str {
        match self {
            Self::Refresh => "F5",
            _ => self.key(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ServiceDetailsLease {
    pub(super) id: ServiceId,
    pub(super) opening: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceLogControl {
    pub action: ServiceLogAction,
    pub label: String,
    pub enabled: bool,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceLogLine {
    pub text: String,
    pub level: ServiceLogLevel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceLogSource {
    pub label: &'static str,
    pub status: String,
    pub registered: Vec<String>,
    pub degraded: bool,
}

impl ServiceLogSource {
    #[must_use]
    pub fn text(&self) -> String {
        if self.registered.is_empty() {
            self.status.clone()
        } else {
            format!(
                "{} · {}: {}",
                self.status,
                t("svc.logs_registered_sources"),
                self.registered.join(", ")
            )
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceLogView {
    pub title: &'static str,
    pub sources: [ServiceLogSource; 2],
    pub controls: Vec<ServiceLogControl>,
    pub notice: Option<String>,
    pub caution: bool,
    pub retained: bool,
    pub rows: Vec<ServiceLogLine>,
    pub copy_feedback: Option<&'static str>,
    pub export_notice: Option<String>,
}

impl ServiceLogView {
    #[must_use]
    pub fn action_for_shortcut(&self, key: &str) -> Option<ServiceLogAction> {
        self.controls
            .iter()
            .find(|control| control.enabled && control.action.key() == key)
            .map(|control| control.action)
    }

    /// Current filter and delivery state remains readable when a narrow
    /// host has room for key badges, but not the full control captions.
    #[must_use]
    pub fn status_line(&self) -> String {
        self.controls
            .iter()
            .filter(|item| item.enabled)
            .filter_map(|item| match item.action {
                ServiceLogAction::Follow | ServiceLogAction::Level | ServiceLogAction::Time => {
                    Some(item.label.as_str())
                }
                ServiceLogAction::Pause if item.selected => Some(t("common.paused")),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceDetailsView {
    pub title: &'static str,
    pub lease: ServiceDetailsLease,
    pub sections: Vec<ServiceDetailSection>,
    pub logs: ServiceLogView,
}

impl ServiceDetailsView {
    #[must_use]
    pub fn id(&self) -> &ServiceId {
        &self.lease.id
    }

    #[must_use]
    pub fn caption(&self) -> String {
        format!("{} · {}", self.title, one_line(self.id().as_str()))
    }
}

#[derive(Clone, Copy)]
struct LogGate {
    feed: bool,
    snapshot_failure: Option<FailureKind>,
    follow_failure: Option<FailureKind>,
    rows: bool,
    export: bool,
    copy: bool,
}

impl LogGate {
    fn visible(self, action: ServiceLogAction) -> bool {
        match action {
            ServiceLogAction::Copy => self.copy,
            ServiceLogAction::Export => self.export,
            _ => true,
        }
    }

    fn allows(self, action: ServiceLogAction) -> bool {
        self.feed
            && self.visible(action)
            && match action {
                ServiceLogAction::Refresh => self.snapshot_failure.is_none(),
                ServiceLogAction::Follow => self.follow_failure.is_none(),
                ServiceLogAction::Copy => self.rows,
                ServiceLogAction::Export => self.rows && self.export,
                ServiceLogAction::Pause | ServiceLogAction::Level | ServiceLogAction::Time => true,
            }
    }
}

fn log_source_failure(state: &ServiceLogProviderState) -> Option<String> {
    if let Some(failure) = &state.failure {
        let text = t(match failure.kind {
            ServiceLogErrorKind::PermissionDenied => "svc.logs_permission_denied",
            ServiceLogErrorKind::MissingTool | ServiceLogErrorKind::Unsupported => {
                "svc.logs_unsupported"
            }
            ServiceLogErrorKind::TimedOut => "svc.logs_timeout",
            ServiceLogErrorKind::ProviderFailed | ServiceLogErrorKind::TemporarilyUnavailable => {
                "svc.logs_failed"
            }
        });
        Some(
            failure
                .detail
                .as_deref()
                .filter(|detail| !detail.trim().is_empty())
                .map_or_else(
                    || text.to_owned(),
                    |detail| format!("{text}: {}", one_line(detail)),
                ),
        )
    } else if matches!(
        state.availability,
        ServiceLogAvailability::Stale
            | ServiceLogAvailability::Disconnected
            | ServiceLogAvailability::Unavailable
    ) {
        Some(t("svc.logs_failed").to_owned())
    } else {
        None
    }
}

impl Session {
    fn log_gate(&self, feed: bool, rows: bool) -> LogGate {
        LogGate {
            feed,
            snapshot_failure: self.inventory_capability_failure(&CapabilityId::SERVICE_LOGS),
            follow_failure: self.inventory_capability_failure(&CapabilityId::SERVICE_LOG_STREAM),
            rows,
            export: self.service_log_export.is_some(),
            copy: !self.demo,
        }
    }

    pub(super) fn allows_service_log_action(
        &self,
        action: ServiceLogAction,
        now_micros: u64,
    ) -> bool {
        let rows = self
            .shell
            .visible_service_log_entries(now_micros)
            .is_some_and(|rows| !rows.is_empty());
        self.log_gate(self.log_controls_ready(), rows)
            .allows(action)
    }

    fn log_source(
        &self,
        capability: &CapabilityId,
        label: &'static str,
        failure: Option<FailureKind>,
        observation: Option<&ServiceLogProviderState>,
    ) -> ServiceLogSource {
        let descriptor = self.shell.projection().capability_descriptor(capability);
        let registered = descriptor.map_or_else(Vec::new, |descriptor| {
            descriptor
                .providers
                .iter()
                .map(|id| one_line(id.as_str()).into_owned())
                .collect()
        });
        let observed_problem = failure
            .is_none()
            .then(|| observation.and_then(log_source_failure))
            .flatten();
        let (status, degraded) = if let Some(problem) = observed_problem {
            (problem, true)
        } else {
            let (text, degraded) = match (descriptor.map(|value| value.status), failure) {
                (Some(CapabilityStatus::Degraded(reason)), None) => {
                    (control_error_detail(reason), true)
                }
                (_, Some(reason)) => (control_error_detail(reason), true),
                (Some(CapabilityStatus::Available), _) => (t("svc.logs_source_available"), false),
                _ if self.demo => (t("svc.logs_source_demo"), false),
                _ => (t("svc.logs_source_unobserved"), true),
            };
            (text.to_owned(), degraded)
        };
        ServiceLogSource {
            label,
            status,
            registered,
            degraded,
        }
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
        if let Some(scope) = service.scope {
            facts.insert(1, fact("svc.scope", super::service_scope_label(scope)));
        }
        facts.extend(
            service_diagnostics_rows(service.diagnostics())
                .into_iter()
                .map(|(label, value)| (label, one_line(&value).into_owned())),
        );
        Some(ServiceDetailsView {
            title: t("dialog.service_details"),
            lease: ServiceDetailsLease {
                id,
                opening: self.service_details_opening,
            },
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
        let rows: Vec<_> = self
            .shell
            .visible_service_log_entries(now_micros)
            .filter(|_| feed.is_some())
            .unwrap_or_default()
            .iter()
            .map(|entry| ServiceLogLine {
                text: log_entry_text(entry),
                level: entry.level,
            })
            .collect();
        let rows_present = !rows.is_empty();
        let gate = self.log_gate(feed.is_some(), rows_present);
        let state = feed.map(ServiceLogFeed::provider_state);
        let observed_problem = state.and_then(log_source_failure);
        let caution = gate.snapshot_failure.is_some() && gate.follow_failure.is_some()
            || observed_problem.is_some();
        let notice =
            if let (Some(snapshot), Some(stream)) = (gate.snapshot_failure, gate.follow_failure) {
                Some(control_error_detail(snapshot.stronger(stream)).to_owned())
            } else if observed_problem.is_some() {
                observed_problem
            } else if self.demo
                && !rows_present
                && state.is_some_and(|state| state.availability == ServiceLogAvailability::Loading)
            {
                Some(t("demo.no_host_actions").to_owned())
            } else {
                match state.map(|state| state.availability) {
                    Some(ServiceLogAvailability::Loading) | None if !rows_present => {
                        Some(t("svc.logs_loading").to_owned())
                    }
                    _ if !rows_present && feed.is_some_and(|feed| !feed.entries().is_empty()) => {
                        Some(t("svc.logs_no_match").to_owned())
                    }
                    Some(ServiceLogAvailability::CaughtUp | ServiceLogAvailability::Available)
                        if !rows_present =>
                    {
                        Some(t("svc.logs_waiting_entries").to_owned())
                    }
                    _ if !rows_present => Some(t("svc.logs_empty").to_owned()),
                    _ => None,
                }
            };
        let level = log_level_label(feed.map_or(ServiceLogLevelFilter::All, |feed| feed.level));
        let time = log_time_label(feed.map_or(ServiceLogTimeFilter::All, |feed| feed.time));
        let controls = ServiceLogAction::ALL
            .into_iter()
            .filter(|&action| gate.visible(action))
            .map(|action| {
                let enabled = gate.allows(action);
                let selected = enabled
                    && feed.is_some_and(|feed| match action {
                        ServiceLogAction::Follow => feed.follow,
                        ServiceLogAction::Pause => feed.paused,
                        ServiceLogAction::Level => feed.level != ServiceLogLevelFilter::All,
                        ServiceLogAction::Time => feed.time != ServiceLogTimeFilter::All,
                        _ => false,
                    });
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
                    selected,
                }
            })
            .collect();
        ServiceLogView {
            title: t("svc.logs"),
            sources: [
                self.log_source(
                    &CapabilityId::SERVICE_LOGS,
                    t("svc.logs_source_snapshot"),
                    gate.snapshot_failure,
                    feed.and_then(ServiceLogFeed::snapshot_provider_state),
                ),
                self.log_source(
                    &CapabilityId::SERVICE_LOG_STREAM,
                    t("svc.logs_source_follow"),
                    gate.follow_failure,
                    feed.map(|feed| &feed.provider),
                ),
            ],
            controls,
            notice,
            caution,
            retained: caution && rows_present,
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
