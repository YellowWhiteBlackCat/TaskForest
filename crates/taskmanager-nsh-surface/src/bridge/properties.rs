//! Process-properties text folded from the owner details VM.
//!
//! Field order and label keys mirror the GPUI details renderer exactly:
//! the Overview section (18 fields, `OVERVIEW_FIELDS` parity), the fields
//! the GPUI Performance section graphs as current values, and the Command
//! section's location fields. Values come from
//! `process_details_rows_with_local_time` verbatim; missing values render
//! the shared owner dash, never a fabricated zero.
//!
//! Insights uses the selected original facet and its bounded row window.
//! Opening the same PID again still creates a new UI lease, so delayed
//! events from an old panel cannot act on the new panel.

use std::sync::Arc;

use taskforest_contract::{CapabilityId, CapabilityStatus};
use taskforest_core::config::Config;
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::process::{
    FrozenProcessIdentity, ProcessItem, ProcessLiveKey, process_custom_label_for,
};
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::{process_details_section_label, t};
use taskmanager_application::process_details_vm::{
    DetailValue, ProcessDetailsField, detail_value, process_details_rows_with_local_time,
};
use taskmanager_application::{
    NetworkEscalationState, ProcessDetailsSection, ProcessInsightFacet, ProcessInsightFacetState,
    ProcessInsightUnavailable, ProjectedProcessInsights,
};
use taskmanager_shell::ShellApp;
use taskmanager_shell::presentation::{
    command_identity_summary, handle_leak_trend_summary, memory_leak_trend_summary, missing_value,
};

use super::Session;
use super::process_labels::{ProcessLabelEditorState, properties_title};
use super::projections::sparkline;
use crate::text::one_line;

mod demo;
mod facets;
mod insights;
pub use insights::{InsightDirection, InsightPage, InsightState, ProcessInsightView};

/// Seed the same demo insights projection for an editor that uses the
/// shared per-process resources facet (never a second fixture path).
pub(super) fn seed_demo_process_insights(shell: &mut ShellApp, target: FrozenProcessIdentity) {
    demo::seed(shell, target);
}

/// The GPUI Overview section's field order (label keys + VM fields),
/// mirroring `OVERVIEW_FIELDS` in the GPUI chrome renderer one for one.
const OVERVIEW_FIELDS: [(ProcessDetailsField, &str); 18] = [
    (ProcessDetailsField::Name, "common.name"),
    (ProcessDetailsField::Pid, "proc.pid"),
    (ProcessDetailsField::ParentPid, "prop.parent_pid"),
    (
        ProcessDetailsField::AncestorLineage,
        "proc.ancestor_lineage",
    ),
    (ProcessDetailsField::User, "common.user"),
    (ProcessDetailsField::Status, "common.status"),
    (ProcessDetailsField::Threads, "common.threads"),
    (ProcessDetailsField::Pss, "proc.pss"),
    (ProcessDetailsField::Uss, "proc.uss"),
    (ProcessDetailsField::Swap, "proc.swap"),
    (ProcessDetailsField::Shared, "proc.shared"),
    (ProcessDetailsField::AnonHugePages, "proc.anon_huge_pages"),
    (ProcessDetailsField::SchedPolicy, "proc.sched_policy"),
    (ProcessDetailsField::OomScore, "proc.oom_score"),
    (ProcessDetailsField::PageFaults, "proc.page_faults"),
    (ProcessDetailsField::NetworkRate, "common.network"),
    (
        ProcessDetailsField::CancelledWriteBytes,
        "proc.cancelled_write",
    ),
    (ProcessDetailsField::StartTime, "prop.start_time"),
];

/// The remaining named detail fields, in the owner VM's canonical order.
/// GPUI graphs the CPU/Memory/Disk current values from its Performance
/// section and shows the Command section's location fields; NSH's text
/// surface paints the same fields so no fact the GPUI dialog shows is
/// absent here. The container badge and the cumulative disk totals are
/// the only VM fields no GPUI section paints as a value row today; they
/// are included so the text surface never hides a fact the VM folded.
const PERFORMANCE_FIELDS: [(ProcessDetailsField, &str); 11] = [
    (ProcessDetailsField::Container, "proc.container"),
    (ProcessDetailsField::Cpu, "common.cpu"),
    (ProcessDetailsField::Memory, "common.memory"),
    (ProcessDetailsField::Fds, "proc.fds"),
    (ProcessDetailsField::Nice, "proc.nice"),
    (ProcessDetailsField::IoPriority, "proc.io_priority"),
    (ProcessDetailsField::CpuTime, "proc.cpu_time"),
    (ProcessDetailsField::DiskReadRate, "proc.disk_read"),
    (ProcessDetailsField::DiskWriteRate, "proc.disk_write"),
    (ProcessDetailsField::DiskReadTotal, "proc.disk_read_total"),
    (ProcessDetailsField::DiskWriteTotal, "proc.disk_write_total"),
];

const COMMAND_FIELDS: [(ProcessDetailsField, &str); 2] = [
    (ProcessDetailsField::Exe, "prop.location"),
    (ProcessDetailsField::Cmdline, "prop.command_line"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PropertiesLease {
    pub(super) target: ProcessLiveKey,
    pub(super) opening: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertiesAction {
    Section(ProcessDetailsSection),
    Facet(ProcessInsightFacet),
    Page {
        facet: ProcessInsightFacet,
        number: usize,
        direction: InsightDirection,
    },
    AuthorizeNetwork,
    Refresh,
    Close,
}

pub(super) struct PropertiesState {
    pub(super) opening: u64,
    section: ProcessDetailsSection,
    facet: ProcessInsightFacet,
    page: usize,
    pub(super) custom_label: ProcessLabelEditorState,
}

impl Default for PropertiesState {
    fn default() -> Self {
        Self {
            opening: 0,
            section: ProcessDetailsSection::Overview,
            facet: ProcessInsightFacet::Network,
            page: 0,
            custom_label: ProcessLabelEditorState::default(),
        }
    }
}

/// Unit preferences projected from the owner configuration snapshot.
pub(super) fn unit_prefs(config: &Config) -> UnitPreferences {
    UnitPreferences {
        memory_use_bytes: config.memory_use_bytes,
        memory_use_base2: config.memory_use_base2,
        drive_use_bytes: config.drive_use_bytes,
        drive_use_base2: config.drive_use_base2,
        network_use_bytes: config.network_use_bytes,
        network_use_base2: config.network_use_base2,
    }
}

/// One identity and one projection for both hosts. Keep the sections
/// typed: a command line or a process name can itself contain newlines
/// and a localized section label, so parsing the terminal text is unsafe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessProperties {
    pub lease: PropertiesLease,
    pub title: String,
    pub section_selected: ProcessDetailsSection,
    pub insight: ProcessInsightView,
    /// Per-process custom alias/category/highlight editor state.
    pub custom_label: super::process_labels::ProcessLabelEditorView,
    network_requires_escalation: bool,
    network_escalation: Option<NetworkEscalationState>,
    overview: String,
    performance: String,
    command: String,
    snapshot_insights: String,
}

impl ProcessProperties {
    /// The existing owner request state, scoped to this exact Network facet.
    /// No second frontend lifecycle is introduced here.
    #[must_use]
    pub fn network_escalation_status(&self) -> Option<NetworkEscalationState> {
        (self.section_selected == ProcessDetailsSection::Insights
            && self.insight.facet == ProcessInsightFacet::Network
            && self.network_requires_escalation)
            .then_some(self.network_escalation)
            .flatten()
    }

    /// Return the one explicit authorization action when the owner is idle or
    /// has a retryable failure. Loading and Ready are rendered as status only.
    #[must_use]
    pub fn network_escalation_action(&self) -> Option<PropertiesAction> {
        matches!(
            self.network_escalation_status(),
            Some(NetworkEscalationState::Closed | NetworkEscalationState::Failed(_))
        )
        .then_some(PropertiesAction::AuthorizeNetwork)
    }

    #[must_use]
    pub fn section(&self, section: ProcessDetailsSection) -> &str {
        match section {
            ProcessDetailsSection::Overview => &self.overview,
            ProcessDetailsSection::Performance => &self.performance,
            ProcessDetailsSection::Command => &self.command,
            ProcessDetailsSection::Insights => &self.insight.body,
        }
    }

    /// Continuous, bounded text snapshot. The mounted hosts use the
    /// selected section; text exports retain all eight insight summaries.
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = self.title.clone();
        for section in ProcessDetailsSection::ALL {
            text.push('\n');
            text.push_str(process_details_section_label(section));
            text.push('\n');
            text.push_str(if section == ProcessDetailsSection::Insights {
                &self.snapshot_insights
            } else {
                self.section(section)
            });
        }
        text
    }
}

impl Session {
    pub(super) fn process_properties_opened(&mut self) {
        let Some((target, item)) = self.properties_target() else {
            return;
        };
        let fixture = (self.demo && self.platform.is_none()).then(|| target.clone());
        let custom_label =
            ProcessLabelEditorState::load(item, &self.config_snapshot.process_custom_labels);
        self.details = PropertiesState {
            opening: self.details.opening.saturating_add(1),
            custom_label,
            ..PropertiesState::default()
        };
        if let Some(target) = fixture {
            demo::seed(&mut self.shell, target);
        }
    }

    /// Exact frozen process and exact opening; a button from a closed
    /// Properties panel cannot select, refresh or close a later one.
    #[must_use]
    pub fn apply_process_properties(
        &mut self,
        lease: PropertiesLease,
        action: PropertiesAction,
    ) -> bool {
        let Some((target, _)) = self.properties_target() else {
            return false;
        };
        if self.confirmation_active()
            || target.live_key() != Some(lease.target)
            || self.details.opening != lease.opening
        {
            return false;
        }
        match action {
            PropertiesAction::Section(section) => self.details.section = section,
            PropertiesAction::Facet(facet)
                if self.details.section == ProcessDetailsSection::Insights =>
            {
                self.details.facet = facet;
                self.details.page = 0;
            }
            PropertiesAction::Page {
                facet,
                number,
                direction,
            } if self.details.section == ProcessDetailsSection::Insights
                && self.details.facet == facet =>
            {
                let Some(page) = self
                    .insights_for(target)
                    .and_then(|projection| insights::page(projection, facet, self.details.page))
                else {
                    return false;
                };
                let Some(next) = page.neighbor(direction).filter(|_| number == page.number())
                else {
                    return false;
                };
                self.details.page = next;
            }
            PropertiesAction::AuthorizeNetwork
                if self.network_escalation_action_allowed(target) =>
            {
                self.queue(Some(ShellApp::request_process_network_escalation()));
            }
            PropertiesAction::Refresh => self.refresh_process_properties(),
            PropertiesAction::Close => self.close_properties(),
            PropertiesAction::Facet(_)
            | PropertiesAction::Page { .. }
            | PropertiesAction::AuthorizeNetwork => return false,
        }
        true
    }

    fn network_escalation_action_allowed(&self, target: &FrozenProcessIdentity) -> bool {
        if self.details.section != ProcessDetailsSection::Insights
            || self.details.facet != ProcessInsightFacet::Network
            || !self.network_target_requires_escalation(target)
        {
            return false;
        }
        matches!(
            self.network_escalation_owner_state(),
            Some(NetworkEscalationState::Closed | NetworkEscalationState::Failed(_))
        )
    }

    /// Reuse the owner request and its in-flight deduplication. No
    /// properties action may re-resolve a PID or start a second lane.
    pub(super) fn refresh_process_properties(&mut self) {
        if self.properties_target().is_some() {
            let effect = self.shell.request_properties_process_insights();
            self.queue(effect);
        }
    }

    pub(super) fn properties_target(&self) -> Option<(&FrozenProcessIdentity, &ProcessItem)> {
        let target = self.shell.process_properties_target()?;
        let key = target.live_key()?;
        let mut candidates = self
            .shell
            .projection()
            .processes_slice()
            .iter()
            .filter(|item| item.pid == target.pid);
        let item = candidates.next()?;
        (ProcessLiveKey::from_process(item) == Some(key) && candidates.next().is_none())
            .then_some((target, item))
    }

    fn insights_for(&self, target: &FrozenProcessIdentity) -> Option<&ProjectedProcessInsights> {
        self.shell
            .projection()
            .process_insights
            .as_ref()
            .filter(|projection| projection.target == *target)
    }

    fn network_target_requires_escalation(&self, target: &FrozenProcessIdentity) -> bool {
        let Some(projection) = self.insights_for(target) else {
            return false;
        };
        match &projection.network {
            ProcessInsightFacetState::Current(snapshot) => {
                snapshot.traffic_failure == Some(FailureKind::RequiresEscalation)
            }
            ProcessInsightFacetState::Unavailable(ProcessInsightUnavailable::Provider(
                FailureKind::RequiresEscalation,
            )) => true,
            _ => false,
        }
    }

    fn network_escalation_owner_state(&self) -> Option<NetworkEscalationState> {
        let platform = self.platform.as_ref()?;
        let capabilities = platform.capabilities().snapshot();
        let descriptor = capabilities.get(&CapabilityId::PROCESS_NETWORK_ESCALATION)?;
        if descriptor.providers.is_empty()
            || !matches!(
                descriptor.status,
                CapabilityStatus::Available
                    | CapabilityStatus::Degraded(_)
                    | CapabilityStatus::RequiresEscalation
                    | CapabilityStatus::TemporarilyUnavailable
                    | CapabilityStatus::Stale
            )
        {
            return None;
        }
        Some(*self.shell.network_escalation_state())
    }

    /// A vanished target must release the shell's modal input lease.
    /// Never substitute the process now occupying the same PID or row.
    pub(super) fn reconcile_properties(&mut self) {
        if self.shell.process_properties_target().is_none() {
            return;
        }
        let Some((target, _)) = self.properties_target() else {
            self.close_properties();
            self.proc_action_feedback = Some(t("feedback.target_changed").to_owned());
            return;
        };
        if let Some(page) = self.insights_for(target).and_then(|projection| {
            insights::page(projection, self.details.facet, self.details.page)
        }) {
            self.details.page = page.number();
        }
    }

    pub(super) fn process_properties(
        &self,
        prefs: UnitPreferences,
    ) -> Option<Arc<ProcessProperties>> {
        let (target, item) = self.properties_target()?;
        let vm = process_details_rows_with_local_time(item, &prefs, &self.local_time_rules);
        let rows = |fields: &[(ProcessDetailsField, &'static str)]| {
            fields
                .iter()
                .map(|(field, key)| {
                    let value = match detail_value(&vm, *field) {
                        DetailValue::Text(text) => text.clone(),
                        DetailValue::Missing => missing_value(),
                    };
                    let samples: &[f32] = match field {
                        ProcessDetailsField::Cpu => &item.cpu_history,
                        ProcessDetailsField::Memory => &item.mem_history,
                        ProcessDetailsField::DiskReadRate => &item.disk_read_history,
                        ProcessDetailsField::DiskWriteRate => &item.disk_write_history,
                        _ => &[],
                    };
                    let mut line = format!("{}: {}", t(key), one_line(&value));
                    let history = sparkline(samples);
                    if !history.is_empty() {
                        line.push_str("  ");
                        line.push_str(&history);
                    }
                    line
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut performance = rows(&PERFORMANCE_FIELDS);
        if let Some(trend) = memory_leak_trend_summary(&item.mem_history) {
            performance.push_str(&format!("\n{}: {}", t("proc_insights.memory_trend"), trend));
        }
        if let Some(trend) = handle_leak_trend_summary(&item.handle_history) {
            performance.push_str(&format!("\n{}: {}", t("proc_insights.handle_trend"), trend));
        }
        let mut command = rows(&COMMAND_FIELDS);
        if let Some(identity) = command_identity_summary(item) {
            command.push_str(&format!(
                "\n{}: {}",
                t("proc_insights.command_identity"),
                one_line(&identity)
            ));
        }
        let projection = self.insights_for(target);
        let listening = self
            .shell
            .projection()
            .snapshot
            .as_ref()
            .map_or(&[][..], |snapshot| snapshot.listening_sockets.as_slice());
        let vma_state = self.shell.projection().vma_snapshot_state();
        let mutex_projection = self.shell.projection().mutex_contention_projection();
        let connection_audit = self.shell.projection().connection_audit_history();
        let insight_context = insights::InsightContext {
            prefs,
            listening,
            vma_state,
            mutex_projection,
            connection_audit,
            local_pid: Some(target.pid),
        };
        let insight = insights::project(
            projection,
            self.details.facet,
            self.details.page,
            insight_context,
        );
        let snapshot_insights = insights::summary(projection, &insight, insight_context);
        let network_requires_escalation =
            projection.is_some_and(|projection| match &projection.network {
                ProcessInsightFacetState::Current(snapshot) => {
                    snapshot.traffic_failure == Some(FailureKind::RequiresEscalation)
                }
                ProcessInsightFacetState::Unavailable(ProcessInsightUnavailable::Provider(
                    FailureKind::RequiresEscalation,
                )) => true,
                _ => false,
            });
        let network_escalation = self.network_escalation_owner_state();
        let custom_label =
            process_custom_label_for(item, &self.config_snapshot.process_custom_labels);
        let label_editor = self.process_label_editor_view(target, item);
        Some(Arc::new(ProcessProperties {
            lease: PropertiesLease {
                target: target.live_key()?,
                opening: self.details.opening,
            },
            title: properties_title(&target.name, custom_label.as_ref()),
            section_selected: self.details.section,
            insight,
            custom_label: label_editor,
            network_requires_escalation,
            network_escalation,
            overview: rows(&OVERVIEW_FIELDS),
            performance,
            command,
            snapshot_insights,
        }))
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_process_insights_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/headless/bridge_process_network_tests.rs"]
mod network_tests;
