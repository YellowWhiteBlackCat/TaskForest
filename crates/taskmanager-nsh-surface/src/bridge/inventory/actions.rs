//! One action catalog for Startup and Users. Hosts can show every slot or
//! render only enabled items; neither is an authority for submitting effects.

use taskforest_contract::{CapabilityId, CapabilityStatus};
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::session::SessionControlAction;
use taskforest_core::core::source::{SourceOutcome, SourceStatus};
use taskforest_core::core::startup::{StartupControlPolicy, StartupEntry};
use taskmanager_application::i18n::{
    control_error_detail, control_outcome_text, session_control_action_label, startup_action_label,
    startup_control_policy_label, t,
};
use taskmanager_shell::{InventoryRowAnchor, InventoryRowDomain};

use super::super::{ListRow, PageKind, Session, startup, users};
use crate::text::one_line;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryAction {
    /// Desired new state; never a late inversion of the latest provider row.
    Startup(bool),
    Session(SessionControlAction),
}

impl InventoryAction {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Startup(enabled) => startup_action_label(enabled),
            Self::Session(action) => session_control_action_label(action),
        }
    }

    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Startup(true) => "nsh-startup-enable",
            Self::Startup(false) => "nsh-startup-disable",
            Self::Session(action) => action.i18n_key(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InventoryActionItem {
    pub action: InventoryAction,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryControlBlock {
    NoSelection(PageKind),
    NoIdentity,
    StartupPolicy(StartupControlPolicy),
    Source(FailureKind),
}

impl InventoryControlBlock {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::NoSelection(PageKind::Startup) => t("hint.select_startup"),
            Self::NoSelection(_) => t("hint.select_session"),
            Self::NoIdentity => t("health.read_only"),
            Self::StartupPolicy(policy) => startup_control_policy_label(policy),
            Self::Source(failure) => control_error_detail(failure),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InventoryControls {
    pub target: Option<InventoryRowAnchor>,
    pub actions: Vec<InventoryActionItem>,
    pub blocked: Option<InventoryControlBlock>,
    /// Only the current page's correlated control receipt.
    pub feedback: Option<String>,
}

impl InventoryControls {
    #[must_use]
    pub fn notice(&self) -> Option<&'static str> {
        self.blocked.map(InventoryControlBlock::label)
    }

    /// Agreed order at both hosts: the actual action receipt precedes any
    /// explanation of why a new action cannot be taken right now.
    #[must_use]
    pub fn receipt_or_notice(&self) -> Option<&str> {
        self.feedback.as_deref().or_else(|| self.notice())
    }
}

/// Report the strongest actual failure only when no provider in the
/// inventory answered. A timing-only startup source never governs actions.
pub(in crate::bridge) fn unavailable_inventory<'a>(
    sources: impl IntoIterator<Item = &'a SourceStatus>,
) -> Option<FailureKind> {
    let mut failure = None;
    for source in sources {
        let SourceOutcome::Unavailable(current) = source.outcome else {
            return None;
        };
        failure = Some(FailureKind::strongest(failure, current));
    }
    failure
}

impl Session {
    pub(in crate::bridge) fn inventory_capability_failure(
        &self,
        capability: &CapabilityId,
    ) -> Option<FailureKind> {
        match self.shell.projection().capability_status(capability) {
            Some(CapabilityStatus::Available | CapabilityStatus::Degraded(_)) => None,
            Some(CapabilityStatus::Unsupported) => Some(FailureKind::Unsupported),
            Some(CapabilityStatus::PermissionRequired) => Some(FailureKind::PermissionDenied),
            Some(CapabilityStatus::RequiresEscalation) => Some(FailureKind::RequiresEscalation),
            Some(CapabilityStatus::MissingDependency) => Some(FailureKind::MissingDependency),
            None if self.demo => None,
            Some(CapabilityStatus::Stale | CapabilityStatus::TemporarilyUnavailable) | None => {
                Some(FailureKind::TemporarilyUnavailable)
            }
        }
    }

    pub(super) fn startup_write_block(
        &self,
        entry: &StartupEntry,
    ) -> Option<InventoryControlBlock> {
        if entry.control_policy == StartupControlPolicy::Unsupported {
            return Some(InventoryControlBlock::StartupPolicy(entry.control_policy));
        }
        let sources = self
            .shell
            .projection()
            .startup_source
            .as_deref()
            .unwrap_or_default();
        unavailable_inventory(
            sources
                .iter()
                .filter(|source| startup::is_inventory_source(source)),
        )
        .or_else(|| self.inventory_capability_failure(&CapabilityId::STARTUP_CONTROL))
        .map(InventoryControlBlock::Source)
    }

    pub(super) fn session_write_block(&self) -> Option<InventoryControlBlock> {
        let sources = self
            .shell
            .projection()
            .sessions_source
            .as_deref()
            .unwrap_or_default();
        unavailable_inventory(sources)
            .or_else(|| self.inventory_capability_failure(&CapabilityId::SESSION_CONTROL))
            .map(InventoryControlBlock::Source)
    }

    fn selected_startup_entry(&self) -> Option<&StartupEntry> {
        let index = self.selected_source_index(InventoryRowDomain::Startup)?;
        self.shell.sorted_startup_entry_at(index)
    }

    pub(in crate::bridge) fn inventory_controls(
        &self,
        startup: Option<&ListRow>,
        session: Option<&ListRow>,
    ) -> InventoryControls {
        let (page, row, actions) = match self.inventory_domain() {
            Some(InventoryRowDomain::Startup) => (
                PageKind::Startup,
                startup,
                [
                    InventoryAction::Startup(true),
                    InventoryAction::Startup(false),
                ],
            ),
            Some(InventoryRowDomain::Sessions) => (
                PageKind::Users,
                session,
                [
                    InventoryAction::Session(SessionControlAction::Disconnect),
                    InventoryAction::Session(SessionControlAction::Lock),
                ],
            ),
            _ => return InventoryControls::default(),
        };
        let target = row.and_then(|row| row.anchor.clone());
        let blocked = match (row, &target) {
            (None, _) => Some(InventoryControlBlock::NoSelection(page)),
            (Some(_), None) => Some(InventoryControlBlock::NoIdentity),
            (Some(_), Some(_)) if page == PageKind::Startup => self
                .selected_startup_entry()
                .map_or(Some(InventoryControlBlock::NoIdentity), |entry| {
                    self.startup_write_block(entry)
                }),
            _ => self.session_write_block(),
        };
        let interactive = blocked.is_none() && !self.confirmation_active() && self.failed.is_none();
        let actions = actions
            .into_iter()
            .map(|action| InventoryActionItem {
                action,
                enabled: interactive
                    && match action {
                        InventoryAction::Startup(desired) => {
                            row.is_some_and(|row| row.enabled != desired)
                        }
                        InventoryAction::Session(_) => true,
                    },
            })
            .collect();
        let feedback = if page == PageKind::Startup {
            self.shell.startup_control_feedback().map(|outcome| {
                control_outcome_text(
                    startup_action_label(outcome.enabled),
                    &one_line(&outcome.target_name),
                    false,
                    outcome.result,
                )
            })
        } else {
            self.shell
                .projection()
                .session_control_feedback
                .as_ref()
                .map(users::session_feedback_text)
        };
        InventoryControls {
            target,
            actions,
            blocked,
            feedback,
        }
    }

    /// Revalidate delayed clicks with the owner generation and active
    /// semantic selection. A stale desired state cannot invert a new row.
    pub fn request_inventory_action_for(
        &mut self,
        target: &InventoryRowAnchor,
        action: InventoryAction,
    ) {
        let domain = target.id().domain();
        let Some(index) = self.selected_source_index(domain) else {
            return;
        };
        if self.shell.resolve_inventory_row_anchor(target) != Some(index) {
            return;
        }
        match (domain, action) {
            (InventoryRowDomain::Startup, InventoryAction::Startup(enabled)) => {
                self.request_startup_enabled(enabled)
            }
            (InventoryRowDomain::Sessions, InventoryAction::Session(action)) => {
                self.request_session_control(action)
            }
            _ => {}
        }
    }

    fn request_startup_enabled(&mut self, enabled: bool) {
        if self.confirmation_active() || self.failed.is_some() {
            return;
        }
        let Some(entry) = self.selected_startup_entry().cloned() else {
            return;
        };
        if entry.enabled == enabled || self.startup_write_block(&entry).is_some() {
            return;
        }
        let effect = self.shell.request_startup_control_for(entry, enabled);
        self.queue(effect);
    }

    /// Synchronous toggle (for the existing key/router API).
    pub fn request_startup_toggle(&mut self) {
        if let Some(entry) = self.selected_startup_entry() {
            self.request_startup_enabled(!entry.enabled);
        }
    }

    /// Only the exact current provider-issued incarnation can arm a gate.
    pub fn request_session_control(&mut self, action: SessionControlAction) {
        if self.confirmation_active()
            || self.failed.is_some()
            || self.session_write_block().is_some()
        {
            return;
        }
        let Some(index) = self.selected_source_index(InventoryRowDomain::Sessions) else {
            return;
        };
        let Some(session) = users::unique_session_at(&self.shell, index) else {
            return;
        };
        let _ = self.shell.select_session_control(&session, action);
    }
}
