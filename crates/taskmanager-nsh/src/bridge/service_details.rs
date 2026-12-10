//! Selected-service details text for the ServiceDetails bar.
//!
//! Row order and spellings replicate GPUI's `render_details`: name,
//! description, typed status, load/active/sub states, supervisor
//! diagnostic rows, then the four dependency relations with GPUI's
//! 80-character truncation. The GPUI journal/log feed section is not
//! yet replicated (NSH-0701 Stage 3b); dependency failure folds to
//! empty relations exactly as GPUI's projected-default does.

use taskforest_core::core::services::{ServiceDeps, ServiceRelationKind, ServiceStatus};
use taskmanager_application::i18n::t;
use taskmanager_shell::ShellApp;
use taskmanager_shell::presentation::{ALERT_MARKER, missing_value, service_diagnostics_rows};
use taskmanager_shell::service_cycle_members;

use super::{ListRow, MAX_ROWS};

/// Selected-service details text for the ServiceDetails bar.
pub(super) fn service_details_text(shell: &ShellApp, cursor: usize) -> String {
    shell
        .visible_service_at(cursor)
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
            out
        })
        .unwrap_or_default()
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

/// Bound visible service rows in shared sort/query order with the
/// status filter applied: typed status token + description detail,
/// and the warning marker on dependency-cycle members (GPUI paints
/// the same membership as a warning icon on the name cell).
pub(super) fn service_rows(shell: &ShellApp, filter: ServiceFilter) -> Vec<ListRow> {
    let visible = shell.visible_services();
    let cycle_members = service_cycle_members(visible.iter().copied());
    visible
        .iter()
        .filter(|service| filter.matches(service.status))
        .take(MAX_ROWS)
        .map(|service| ListRow {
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
