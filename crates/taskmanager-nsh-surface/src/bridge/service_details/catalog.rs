//! Services page policy and its common table/toolbar vocabulary. Neither
//! host guesses which service a control will affect or why it is unavailable.

use taskforest_contract::CapabilityId;
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::services::ServiceAction;
use taskforest_core::core::source::SourceStatus;
use taskmanager_application::i18n::{
    control_error_detail, control_outcome_text, service_action_label, t,
};
use taskmanager_application::{AppPage, SourceStateKind, merge_source_lines, source_line};

use taskmanager_shell::{
    InfoSortCol, InfoTable, InventoryRowAnchor, InventoryRowId, SortDir,
    presentation::MISSING_VALUE,
};

use super::super::inventory::actions::unavailable_inventory;
use super::super::{ListRow, Session};
use crate::text::one_line;

/// Columns in the native GPUI Services table order. Supervisor states are
/// separate facts under Details, not overloaded into the table's status cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ServiceColumn {
    Status,
    Name,
    Description,
}

impl ServiceColumn {
    pub const ALL: [Self; 3] = [Self::Status, Self::Name, Self::Description];

    #[must_use]
    pub const fn sort(self) -> Option<InfoSortCol> {
        match self {
            Self::Status => Some(InfoSortCol::Status),
            Self::Name => Some(InfoSortCol::Name),
            Self::Description => None,
        }
    }

    #[must_use]
    pub fn heading(self, sort: Option<(InfoSortCol, SortDir)>) -> String {
        let label = t(match self {
            Self::Status => "common.status",
            Self::Name => "common.name",
            Self::Description => "common.description",
        });
        match sort.filter(|(column, _)| Some(*column) == self.sort()) {
            Some((_, SortDir::Asc)) => format!("{label} ↑"),
            Some((_, SortDir::Desc)) => format!("{label} ↓"),
            None => label.to_owned(),
        }
    }

    #[must_use]
    pub fn value(self, row: &ListRow) -> &str {
        match self {
            Self::Status => row
                .service_status
                .map_or(MISSING_VALUE, |status| status.as_str()),
            Self::Name => &row.title,
            Self::Description => &row.detail,
        }
    }
}

/// The lower application's merged severity and retry policy plus copy for
/// all failing providers. Stale rows remain visible beside this notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServicesSourceNotice {
    pub kind: SourceStateKind,
    pub title: &'static str,
    pub details: Vec<String>,
    pub retryable: bool,
}

pub(in crate::bridge) fn source_notice(sources: &[SourceStatus]) -> Option<ServicesSourceNotice> {
    let merged = merge_source_lines(sources)?;
    let details = sources
        .iter()
        .map(source_line)
        .filter_map(|line| {
            let failure = line.failure?;
            let origin = one_line(&line.origin);
            Some(format!("{origin}: {}", control_error_detail(failure)))
        })
        .collect();
    Some(ServicesSourceNotice {
        kind: merged.kind,
        title: t(merged.kind.banner_title_key()),
        details,
        retryable: merged.notice.is_retryable(),
    })
}

/// Reason the current row cannot provide lifecycle actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceControlBlock {
    Unselected,
    ReadOnly,
    Provider(FailureKind),
}

impl ServiceControlBlock {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Unselected => t("hint.select_service"),
            Self::ReadOnly => t("health.read_only"),
            Self::Provider(failure) => control_error_detail(failure),
        }
    }

    /// Whether the surface can never take the lifecycle action.
    ///
    /// A denied capability is not a transient failure: the lifecycle
    /// buttons would stay refused for good, so the shared catalog offers
    /// only the read-only Details choice instead of advertising an action
    /// it will never accept. A provider that is merely unavailable or
    /// waiting for escalation keeps its slots — those may still succeed.
    #[must_use]
    pub(crate) const fn is_denied(self) -> bool {
        matches!(self, Self::Provider(FailureKind::PermissionDenied))
    }
}

/// Menu order and target, shared across hosts. The daemon reload uses the
/// selected service anchor but keeps the existing shared confirmation/receipt
/// owner; both hosts therefore expose the same action vocabulary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceControls {
    pub target: Option<InventoryRowAnchor>,
    pub actions: &'static [ServiceAction],
    pub blocked: Option<ServiceControlBlock>,
    pub feedback: Option<String>,
}

impl ServiceControls {
    const ROW_ACTIONS: &'static [ServiceAction] = &[
        ServiceAction::Start,
        ServiceAction::Stop,
        ServiceAction::Restart,
        ServiceAction::Enable,
        ServiceAction::Disable,
        ServiceAction::ReloadDaemon,
    ];

    /// Full lifecycle order used by desktop action bars even when the
    /// current row is unavailable. Hosts may filter disabled choices.
    pub(crate) const fn all_actions() -> &'static [ServiceAction] {
        Self::ROW_ACTIONS
    }

    #[must_use]
    pub fn notice(&self) -> Option<&'static str> {
        self.blocked.map(ServiceControlBlock::label)
    }
}

impl Session {
    pub(in crate::bridge) fn service_controls(&self, row: Option<&ListRow>) -> ServiceControls {
        let target = row
            .and_then(|row| row.anchor.as_ref())
            .filter(|anchor| self.shell.resolve_inventory_row_anchor(anchor).is_some())
            .cloned();
        let blocked = if target.is_some() {
            self.service_control_failure()
                .map(ServiceControlBlock::Provider)
        } else if row.is_some() {
            Some(ServiceControlBlock::ReadOnly)
        } else {
            Some(ServiceControlBlock::Unselected)
        };
        let actions = if blocked.is_none() && !self.confirmation_active() {
            ServiceControls::ROW_ACTIONS
        } else {
            &[]
        };
        let feedback = self.shell.service_control_feedback().map(|outcome| {
            let name = self
                .shell
                .projection()
                .services
                .as_deref()
                .and_then(|rows| rows.iter().find(|row| row.id == outcome.service_id))
                .map_or_else(|| outcome.service_id.as_str(), |row| row.name.as_str());
            let text = control_outcome_text(
                service_action_label(outcome.action),
                name,
                false,
                outcome.result,
            );
            one_line(&text).into_owned()
        });
        ServiceControls {
            target,
            actions,
            blocked,
            feedback,
        }
    }

    pub(in crate::bridge) fn service_control_failure(&self) -> Option<FailureKind> {
        let sources = self
            .shell
            .projection()
            .services_source
            .as_deref()
            .unwrap_or_default();
        unavailable_inventory(sources)
            .or_else(|| self.inventory_capability_failure(&CapabilityId::SERVICE_CONTROL))
    }

    /// Header activation routes to the existing Shell sort authority.
    pub fn sort_services(&mut self, column: ServiceColumn) {
        if self.shell.page() == AppPage::Services
            && !self.confirmation_active()
            && let Some(column) = column.sort()
        {
            self.shell.set_info_sort(InfoTable::Services, column);
        }
    }

    /// Use the shell's inventory column order and direction (terminal s/S).
    pub fn cycle_service_sort(&mut self, reverse: bool) {
        if self.shell.page() != AppPage::Services || self.confirmation_active() {
            return;
        }
        if reverse {
            self.shell.toggle_info_sort_direction(InfoTable::Services);
        } else {
            self.shell.cycle_info_sort_column(InfoTable::Services);
        }
    }

    /// Delayed toolbar/menu events bind the row that supplied the controls.
    /// The row must still be the current semantic selection at activation.
    pub fn request_service_control_for(
        &mut self,
        target: &InventoryRowAnchor,
        action: ServiceAction,
    ) {
        if self.service_is_selected(target) {
            self.request_service_control(action);
        }
    }

    pub(in crate::bridge) fn service_is_selected(&self, target: &InventoryRowAnchor) -> bool {
        self.shell.resolve_inventory_row_anchor(target).is_some()
            && self.selected_service().is_some_and(
                |service| matches!(target.id(), InventoryRowId::Service(id) if id == &service.id),
            )
    }

    pub(in crate::bridge) fn supports_service_action(action: ServiceAction) -> bool {
        ServiceControls::ROW_ACTIONS.contains(&action)
    }
}
