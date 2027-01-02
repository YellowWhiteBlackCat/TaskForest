//! The NSH process-action vocabulary and its target lease. Desktop and
//! terminal render this same ordered menu. The shell owns control scope,
//! capability and confirmation; the host only places buttons or keys.

use std::hash::Hash;
use std::sync::Arc;

use taskforest_contract::{CapabilityId, CapabilityStatus};
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::process::{
    PriorityTier, ProcessBatchAction, ProcessIoPriority, ProcessItem, ProcessLiveKey, ProcessSignal,
};
use taskmanager_application::i18n::{control_error_detail, t};
use taskmanager_shell::ProcessControlAvailability;
use taskmanager_shell::presentation::priority_tier_tooltip_key;

use super::{LocalBar, Session};
use crate::text::one_line;

/// Which selected-process field a Copy action writes (GPUI Win11-TM
/// Copy group parity).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcCopyField {
    Name,
    Pid,
    Cmdline,
}

impl ProcCopyField {
    pub(super) const fn label_key(self) -> &'static str {
        match self {
            Self::Name => "common.name",
            Self::Pid => "proc.pid",
            Self::Cmdline => "prop.command_line",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessAction {
    End,
    EndTree,
    Batch(ProcessBatchAction),
    Properties,
    Affinity,
    ResourceLimits,
    Reveal,
    SearchOnline,
    Copy(ProcCopyField),
    ExportHistory,
    Signal(ProcessSignal),
}

impl ProcessAction {
    /// A stable ID as well as the sole catalog key for this action.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        use ProcessBatchAction::{
            End, EndProcessTree, Kill, Resume, SetEfficiencyMode, SetIoPriority, SetPriority,
            Suspend,
        };
        match self {
            Self::End | Self::Batch(End) => "proc.end_task",
            Self::EndTree | Self::Batch(EndProcessTree) => "proc.end_process_tree",
            Self::Batch(Kill) => "proc.kill",
            Self::Batch(Suspend) => "proc.suspend",
            Self::Batch(Resume) => "proc.resume",
            Self::Batch(SetPriority(tier)) => priority_tier_tooltip_key(tier),
            Self::Batch(SetIoPriority(priority)) => match priority.class {
                taskforest_core::core::process::ProcessIoPriorityClass::RealTime => {
                    "proc.io_priority_realtime"
                }
                taskforest_core::core::process::ProcessIoPriorityClass::BestEffort => {
                    "proc.io_priority_best_effort"
                }
                taskforest_core::core::process::ProcessIoPriorityClass::Idle => {
                    "proc.io_priority_idle"
                }
                taskforest_core::core::process::ProcessIoPriorityClass::None => {
                    "proc.io_priority_none"
                }
            },
            Self::Batch(SetEfficiencyMode(_)) => "proc.efficiency_mode",
            Self::Affinity => "proc.affinity",
            Self::ResourceLimits => "proc.resource_limits",
            Self::Properties => "dialog.properties",
            Self::Reveal => "proc.open_location",
            Self::SearchOnline => "proc.search_online",
            Self::Copy(ProcCopyField::Name) => "menu.copy_name",
            Self::Copy(ProcCopyField::Pid) => "menu.copy_pid",
            Self::Copy(ProcCopyField::Cmdline) => "menu.copy_command_line",
            Self::ExportHistory => "proc.batch_history_export",
            Self::Signal(ProcessSignal::Hangup) => "proc.send_sighup",
            Self::Signal(ProcessSignal::Interrupt) => "proc.send_sigint",
            Self::Signal(ProcessSignal::User1) => "proc.send_sigusr1",
            Self::Signal(ProcessSignal::User2) => "proc.send_sigusr2",
            Self::Signal(_) => "feedback.unsupported",
        }
    }

    /// The GPUI action-bar landmarks, also present in the full menu.
    #[must_use]
    pub const fn primary(self) -> bool {
        matches!(self, Self::End | Self::Properties | Self::Affinity)
    }

    const fn group(self) -> ProcessActionGroup {
        match self {
            Self::End
            | Self::EndTree
            | Self::Batch(
                ProcessBatchAction::End
                | ProcessBatchAction::EndProcessTree
                | ProcessBatchAction::Kill
                | ProcessBatchAction::Suspend
                | ProcessBatchAction::Resume,
            ) => ProcessActionGroup::Control,
            Self::Batch(_) | Self::Affinity | Self::ResourceLimits => {
                ProcessActionGroup::Scheduling
            }
            Self::Signal(_) => ProcessActionGroup::Signals,
            Self::Properties | Self::Reveal | Self::SearchOnline => ProcessActionGroup::Details,
            Self::Copy(_) => ProcessActionGroup::Copy,
            Self::ExportHistory => ProcessActionGroup::History,
        }
    }
}

/// The original GPUI row menu and toolbar actions in shared discoverable
/// order. Platform variants remain the existing Linux-only signal group.
const ACTIONS: &[ProcessAction] = &[
    ProcessAction::End,
    ProcessAction::EndTree,
    ProcessAction::Batch(ProcessBatchAction::Kill),
    ProcessAction::Batch(ProcessBatchAction::Suspend),
    ProcessAction::Batch(ProcessBatchAction::Resume),
    ProcessAction::Batch(ProcessBatchAction::SetPriority(PriorityTier::High)),
    ProcessAction::Batch(ProcessBatchAction::SetPriority(PriorityTier::Normal)),
    ProcessAction::Batch(ProcessBatchAction::SetPriority(PriorityTier::Low)),
    ProcessAction::Batch(ProcessBatchAction::SetIoPriority(
        ProcessIoPriority::REALTIME,
    )),
    ProcessAction::Batch(ProcessBatchAction::SetIoPriority(
        ProcessIoPriority::BEST_EFFORT,
    )),
    ProcessAction::Batch(ProcessBatchAction::SetIoPriority(ProcessIoPriority::IDLE)),
    ProcessAction::Batch(ProcessBatchAction::SetEfficiencyMode(true)),
    ProcessAction::Affinity,
    ProcessAction::ResourceLimits,
    #[cfg(target_os = "linux")]
    ProcessAction::Signal(ProcessSignal::Hangup),
    #[cfg(target_os = "linux")]
    ProcessAction::Signal(ProcessSignal::Interrupt),
    #[cfg(target_os = "linux")]
    ProcessAction::Signal(ProcessSignal::User1),
    #[cfg(target_os = "linux")]
    ProcessAction::Signal(ProcessSignal::User2),
    ProcessAction::Properties,
    ProcessAction::Reveal,
    ProcessAction::SearchOnline,
    ProcessAction::Copy(ProcCopyField::Name),
    ProcessAction::Copy(ProcCopyField::Pid),
    ProcessAction::Copy(ProcCopyField::Cmdline),
    ProcessAction::ExportHistory,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessActionGroup {
    Control,
    Scheduling,
    Signals,
    Details,
    Copy,
    History,
}

impl ProcessActionGroup {
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Control => "proc.actions",
            Self::Scheduling => "proc.priority",
            Self::Signals => "proc.signals",
            Self::Details => "common.details",
            Self::Copy => "common.copy",
            Self::History => "proc.batch_history",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessActionAvailability {
    Ready,
    Review,
    SingleOnly,
    MissingData,
    MissingName,
    Capability(FailureKind),
}

impl ProcessActionAvailability {
    #[must_use]
    pub const fn allows_request(self) -> bool {
        matches!(self, Self::Ready | Self::Review)
    }

    /// Secondary copy for the action, not the confirmation itself.
    #[must_use]
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Ready => None,
            Self::Review => Some(t("proc.action_requires_review")),
            Self::SingleOnly => Some(t("proc.action_single_only")),
            Self::MissingData => Some(t("hint.nothing_to_copy")),
            Self::MissingName => Some(t("hint.no_process_name")),
            Self::Capability(failure) => Some(control_error_detail(failure)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessActionItem {
    pub action: ProcessAction,
    pub group: ProcessActionGroup,
    pub label: String,
    pub availability: ProcessActionAvailability,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Selection {
    focus: ProcessLiveKey,
    marked: Vec<ProcessLiveKey>,
}

/// A lease on the exact focused process and marked set, not an index
/// or PID. A benign rerender may retain it, a changed target set may not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessActionMenu {
    target: Arc<Selection>,
    pub title: String,
    pub pid: u32,
    pub selected_count: usize,
    pub items: Vec<ProcessActionItem>,
}

impl ProcessActionMenu {
    /// Stable pointer-node key without exposing the provider start token.
    #[must_use]
    pub fn selection_key(&self) -> impl Hash + Eq + Clone + 'static + use<> {
        (self.target.clone(), self.title.clone())
    }

    #[must_use]
    pub fn same_selection(&self, other: &Self) -> bool {
        self.target == other.target && self.title == other.title
    }

    #[must_use]
    pub fn item(&self, action: ProcessAction) -> Option<&ProcessActionItem> {
        self.items.iter().find(|item| item.action == action)
    }

    /// Compare the rendered action with the current one. A newly disabled
    /// action, or one that no longer matches its painted scope, cannot fire.
    #[must_use]
    pub fn can_invoke(&self, current: &Self, action: ProcessAction) -> bool {
        self.same_selection(current)
            && self.item(action).is_some_and(|shown| {
                shown.availability.allows_request()
                    && current
                        .item(action)
                        .is_some_and(|now| now.availability == shown.availability)
            })
    }
}

/// The host writes this payload on user request. Never put the payload
/// in a status toast or report a success before the host replies.
#[derive(Clone, PartialEq, Eq)]
pub struct ProcessCopy {
    text: String,
    label_key: &'static str,
    target: Arc<Selection>,
}

impl ProcessCopy {
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessCopyStatus {
    Written,
    Requested,
    Failed,
}

#[must_use]
pub enum ProcessActionOutcome {
    Changed,
    Unavailable,
    Copy(ProcessCopy),
}

fn unsupported_reason(status: Option<CapabilityStatus>) -> FailureKind {
    match status {
        Some(CapabilityStatus::Unsupported) => FailureKind::Unsupported,
        Some(CapabilityStatus::PermissionRequired) => FailureKind::PermissionDenied,
        Some(CapabilityStatus::RequiresEscalation) => FailureKind::RequiresEscalation,
        Some(CapabilityStatus::Degraded(failure)) => failure,
        Some(CapabilityStatus::MissingDependency) => FailureKind::MissingDependency,
        _ => FailureKind::TemporarilyUnavailable,
    }
}

impl Session {
    fn menu_selection(&self) -> Option<Selection> {
        if !self.process_table_active() || self.local_bar != LocalBar::None || !self.marks_visible()
        {
            return None;
        }
        let focus = ProcessLiveKey::from_process(self.focused_process()?)?;
        let mut marked: Vec<_> = self.shell.selected_identities().iter().copied().collect();
        marked.sort_unstable();
        Some(Selection { focus, marked })
    }

    pub(super) fn optional_process_capability(
        &self,
        id: &CapabilityId,
    ) -> ProcessActionAvailability {
        let status = self.shell.projection().capability_status(id);
        match status {
            None | Some(CapabilityStatus::Available | CapabilityStatus::RequiresEscalation) => {
                ProcessActionAvailability::Ready
            }
            _ => ProcessActionAvailability::Capability(unsupported_reason(status)),
        }
    }

    fn process_action_availability(
        &self,
        action: ProcessAction,
        item: &ProcessItem,
        control: ProcessControlAvailability,
        count: usize,
    ) -> ProcessActionAvailability {
        let capability = match control {
            ProcessControlAvailability::CapabilityUnavailable { status, .. } => {
                ProcessActionAvailability::Capability(unsupported_reason(status))
            }
            _ if control.is_ready() => ProcessActionAvailability::Ready,
            _ => ProcessActionAvailability::Capability(FailureKind::IdentityChanged),
        };
        match action {
            ProcessAction::End
            | ProcessAction::EndTree
            | ProcessAction::Batch(_)
            | ProcessAction::Affinity
            | ProcessAction::ResourceLimits
            | ProcessAction::Signal(_)
                if !capability.allows_request() =>
            {
                capability
            }
            ProcessAction::End => ProcessActionAvailability::Review,
            ProcessAction::EndTree
            | ProcessAction::Affinity
            | ProcessAction::ResourceLimits
            | ProcessAction::Signal(_)
                if count != 1 =>
            {
                ProcessActionAvailability::SingleOnly
            }
            ProcessAction::EndTree => ProcessActionAvailability::Review,
            ProcessAction::Signal(signal) => self
                .signal_capability(signal)
                .map_or_else(ProcessActionAvailability::Capability, |_| {
                    ProcessActionAvailability::Review
                }),
            ProcessAction::Batch(action)
                if self.shell.selection_requires_batch_confirmation(action) =>
            {
                ProcessActionAvailability::Review
            }
            ProcessAction::Affinity => {
                let read = self.optional_process_capability(&CapabilityId::PROCESS_AFFINITY);
                if read.allows_request() {
                    self.optional_process_capability(&CapabilityId::PROCESS_AFFINITY_CONTROL)
                } else {
                    read
                }
            }
            ProcessAction::ResourceLimits => {
                let read =
                    self.optional_process_capability(&CapabilityId::PROCESS_INSIGHTS_RESOURCES);
                if read.allows_request() {
                    self.optional_process_capability(&CapabilityId::PROCESS_RESOURCE_CONTROL)
                } else {
                    read
                }
            }
            ProcessAction::Reveal => {
                self.optional_process_capability(&CapabilityId::RESOURCE_REVEAL)
            }
            ProcessAction::SearchOnline if item.name.trim().is_empty() => {
                ProcessActionAvailability::MissingName
            }
            ProcessAction::SearchOnline => {
                self.optional_process_capability(&CapabilityId::URL_OPEN)
            }
            ProcessAction::Copy(ProcCopyField::Name) if item.name.is_empty() => {
                ProcessActionAvailability::MissingData
            }
            ProcessAction::Copy(ProcCopyField::Cmdline) if item.cmdline.is_empty() => {
                ProcessActionAvailability::MissingData
            }
            ProcessAction::ExportHistory if self.batch_history.is_empty() => {
                ProcessActionAvailability::MissingData
            }
            _ => ProcessActionAvailability::Ready,
        }
    }

    pub(super) fn process_menu(&self) -> Option<Arc<ProcessActionMenu>> {
        let target = Arc::new(self.menu_selection()?);
        let process = self.focused_process()?;
        let control = self.shell.process_control_availability();
        let selected_count = target.marked.len().max(1);
        let items = ACTIONS
            .iter()
            .map(|&action| ProcessActionItem {
                action,
                group: action.group(),
                label: t(action.i18n_key()).to_owned(),
                availability: self.process_action_availability(
                    action,
                    process,
                    control,
                    selected_count,
                ),
            })
            .collect();
        Some(Arc::new(ProcessActionMenu {
            title: one_line(&process.name).into_owned(),
            pid: process.pid,
            target,
            selected_count,
            items,
        }))
    }

    pub fn run_process_action(
        &mut self,
        painted: &ProcessActionMenu,
        action: ProcessAction,
    ) -> ProcessActionOutcome {
        let current = self.process_menu();
        if !current
            .as_ref()
            .is_some_and(|menu| painted.can_invoke(menu, action))
        {
            if self.process_table_active() && self.local_bar == LocalBar::None {
                self.proc_action_feedback = Some(t("feedback.target_changed").to_owned());
            }
            return ProcessActionOutcome::Unavailable;
        }
        self.finish_search();
        self.proc_action_feedback = None;
        match action {
            ProcessAction::End => self.request_end_task(),
            ProcessAction::EndTree => self.request_process_tree_end(),
            ProcessAction::Batch(action) => self.request_process_batch(action),
            ProcessAction::Properties => self.open_properties(),
            ProcessAction::Affinity => self.open_affinity(),
            ProcessAction::ResourceLimits => self.open_resource_limits(),
            ProcessAction::Reveal => self.request_reveal_selected(),
            ProcessAction::SearchOnline => self.request_search_online_selected(),
            #[cfg(target_os = "linux")]
            ProcessAction::Signal(signal) => self.request_process_signal(signal),
            #[cfg(not(target_os = "linux"))]
            ProcessAction::Signal(_) => return ProcessActionOutcome::Unavailable,
            ProcessAction::Copy(field) => {
                let label_key = field.label_key();
                let text = self.selected_process_copy_text(field);
                return text.map_or(ProcessActionOutcome::Unavailable, |text| {
                    ProcessActionOutcome::Copy(ProcessCopy {
                        text,
                        label_key,
                        target: painted.target.clone(),
                    })
                });
            }
            ProcessAction::ExportHistory => {
                return match self.export_batch_history_text() {
                    Ok(text) => ProcessActionOutcome::Copy(ProcessCopy {
                        text,
                        label_key: "proc.batch_history",
                        target: painted.target.clone(),
                    }),
                    Err(_) => {
                        self.proc_action_feedback =
                            Some(t("proc.batch_history_export_failed").to_owned());
                        ProcessActionOutcome::Unavailable
                    }
                };
            }
        }
        ProcessActionOutcome::Changed
    }

    pub fn finish_process_copy(&mut self, copy: &ProcessCopy, status: ProcessCopyStatus) {
        if self.menu_selection().as_ref() != Some(copy.target.as_ref()) {
            return;
        }
        let key = match status {
            ProcessCopyStatus::Written => "proc.clipboard_written",
            ProcessCopyStatus::Requested => "proc.clipboard_requested",
            ProcessCopyStatus::Failed => "proc.clipboard_failed",
        };
        self.proc_action_feedback = Some(t(key).replace("{field}", t(copy.label_key)));
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_process_menu_tests.rs"]
mod tests;
