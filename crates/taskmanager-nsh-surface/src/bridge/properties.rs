//! Process-properties text folded from the owner details VM.
//!
//! Field order and label keys mirror the GPUI details renderer exactly:
//! the Overview section (18 fields, `OVERVIEW_FIELDS` parity), the fields
//! the GPUI Performance section graphs as current values, and the Command
//! section's location fields. Values come from
//! `process_details_rows_with_local_time` verbatim; missing values render
//! the shared owner dash, never a fabricated zero.
//!
//! The Insights section replicates the GPUI facet cards' formatters one
//! for one (network connections/throughput, GPU devices + engines,
//! resources, isolation, threads, open files, environment), so a field
//! the GPUI card paints is painted here with the same spelling. GPUI's
//! readiness contract is unary per facet (Pending renders the loading
//! panel, Unavailable renders the typed reason); NSH additionally
//! suffixes the ready count, which is presentation, not semantics.

use std::sync::Arc;

use taskforest_core::config::Config;
use taskforest_core::core::process::{FrozenProcessIdentity, ProcessItem, ProcessLiveKey};
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::{process_details_section_label, t};
use taskmanager_application::process_details_vm::{
    DetailValue, ProcessDetailsField, detail_value, process_details_rows_with_local_time,
};
use taskmanager_application::{
    ProcessDetailsSection, ProcessInsightFacet, ProcessInsightFacetState, ProjectedProcessInsights,
};
use taskmanager_shell::presentation::{
    command_identity_summary, handle_leak_trend_summary, memory_leak_trend_summary, missing_value,
};

use super::Session;
use super::projections::sparkline;
use crate::text::one_line;

mod facets;

use facets::{
    environment_facet_text, facet_text, gpu_facet_text, isolation_facet_text,
    memory_maps_facet_text, network_facet_text, open_files_facet_text, resources_facet_text,
    threads_facet_text,
};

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
const PERFORMANCE_FIELDS: [(ProcessDetailsField, &str); 10] = [
    (ProcessDetailsField::Container, "proc.container"),
    (ProcessDetailsField::Cpu, "common.cpu"),
    (ProcessDetailsField::Memory, "common.memory"),
    (ProcessDetailsField::Fds, "proc.fds"),
    (ProcessDetailsField::Nice, "proc.nice"),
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
    pub title: String,
    pub section_selected: ProcessDetailsSection,
    overview: String,
    performance: String,
    command: String,
    insights: String,
}

impl ProcessProperties {
    #[must_use]
    pub fn section(&self, section: ProcessDetailsSection) -> &str {
        match section {
            ProcessDetailsSection::Overview => &self.overview,
            ProcessDetailsSection::Performance => &self.performance,
            ProcessDetailsSection::Command => &self.command,
            ProcessDetailsSection::Insights => &self.insights,
        }
    }

    /// Continuous, scrollable rendition for a cell host.
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = self.title.clone();
        for section in ProcessDetailsSection::ALL {
            text.push('\n');
            text.push_str(process_details_section_label(section));
            text.push('\n');
            text.push_str(self.section(section));
        }
        text
    }
}

impl Session {
    /// The properties selection belongs to the shared surface, not to
    /// an independent desktop tab signal / terminal document cursor.
    pub fn select_process_details_section(&mut self, section: ProcessDetailsSection) {
        if self.properties_target().is_some() {
            self.details_section = section;
        }
    }

    /// Reuse the owner request and its in-flight deduplication. No
    /// properties action may re-resolve a PID or start a second lane.
    pub fn refresh_process_properties(&mut self) {
        if self.properties_target().is_some() {
            let effect = self.shell.request_properties_process_insights();
            self.queue(effect);
        }
    }

    fn properties_target(&self) -> Option<(&FrozenProcessIdentity, &ProcessItem)> {
        let target = self.shell.process_properties_target()?;
        let key = target.live_key()?;
        let item = self
            .shell
            .projection()
            .processes_slice()
            .iter()
            .find(|item| ProcessLiveKey::from_process(item) == Some(key))?;
        Some((target, item))
    }

    /// A vanished target must release the shell's modal input lease.
    /// Never substitute the process now occupying the same PID or row.
    pub(super) fn reconcile_properties(&mut self) {
        if self.shell.process_properties_target().is_some() && self.properties_target().is_none() {
            self.close_properties();
            self.proc_action_feedback = Some(t("feedback.target_changed").to_owned());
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
        let insights = self
            .shell
            .projection()
            .process_insights
            .as_ref()
            .filter(|projection| projection.target == *target)
            .map_or_else(missing_value, |projection| insight_text(projection, prefs));
        Some(Arc::new(ProcessProperties {
            title: one_line(&target.name).into_owned(),
            section_selected: self.details_section,
            overview: rows(&OVERVIEW_FIELDS),
            performance,
            command,
            insights,
        }))
    }
}

fn insight_text(insights: &ProjectedProcessInsights, prefs: UnitPreferences) -> String {
    let mut out = String::new();
    let mut ready = 0_usize;
    let mut facet = |text: String, is_ready: bool| {
        if is_ready {
            ready += 1;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&text);
    };
    let (text, is_ready) = facet_text(
        ProcessInsightFacet::Network,
        &insights.network,
        |snapshot| network_facet_text(snapshot, prefs),
    );
    facet(text, is_ready);
    let (text, is_ready) = facet_text(ProcessInsightFacet::Gpu, &insights.gpu, |snapshot| {
        gpu_facet_text(snapshot, prefs)
    });
    facet(text, is_ready);
    let (text, is_ready) = facet_text(
        ProcessInsightFacet::Resources,
        &insights.resources,
        |snapshot| resources_facet_text(snapshot, prefs),
    );
    facet(text, is_ready);
    let (text, is_ready) = facet_text(
        ProcessInsightFacet::Isolation,
        &insights.isolation,
        isolation_facet_text,
    );
    facet(text, is_ready);
    let (text, is_ready) = facet_text(
        ProcessInsightFacet::Threads,
        &insights.threads,
        threads_facet_text,
    );
    facet(text, is_ready);
    let open_files_resources = match &insights.resources {
        ProcessInsightFacetState::Current(resources) => Some(resources),
        ProcessInsightFacetState::Pending | ProcessInsightFacetState::Unavailable(_) => None,
    };
    let (text, is_ready) = facet_text(
        ProcessInsightFacet::OpenFiles,
        &insights.open_files,
        |snapshot| open_files_facet_text(snapshot, open_files_resources),
    );
    facet(text, is_ready);
    let (text, is_ready) = facet_text(
        ProcessInsightFacet::Environment,
        &insights.environment,
        environment_facet_text,
    );
    facet(text, is_ready);
    let (text, is_ready) = facet_text(
        ProcessInsightFacet::MemoryMaps,
        &insights.memory_maps,
        memory_maps_facet_text,
    );
    facet(text, is_ready);
    out.push_str(&format!("\n{}: {ready}/8", t("prop.insights")));
    out
}
