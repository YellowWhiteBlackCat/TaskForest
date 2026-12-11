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
use taskforest_core::core::process::{FrozenProcessIdentity, ProcessItem};
use taskforest_core::core::time::LocalTimeRulesObservation;
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::t;
use taskmanager_application::process_details_vm::{
    DetailValue, ProcessDetailsField, detail_value, process_details_rows_with_local_time,
};
use taskmanager_application::{
    ProcessInsightFacet, ProcessInsightFacetState, ProjectedProcessInsights,
};
use taskmanager_shell::presentation::{
    handle_leak_trend_summary, memory_leak_trend_summary, missing_value,
};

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
const EXTRA_FIELDS: [(ProcessDetailsField, &str); 12] = [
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

/// Fold the open properties target into its text block, or `None` when
/// the frozen identity no longer matches a live row.
pub(super) fn properties_text(
    target: Option<&FrozenProcessIdentity>,
    processes: Option<&Arc<Vec<ProcessItem>>>,
    insights: Option<&ProjectedProcessInsights>,
    prefs: UnitPreferences,
) -> Option<String> {
    target.and_then(|target| {
        let item = processes.and_then(|rows| {
            rows.iter().find(|item| {
                item.pid == target.pid
                    && item.current_start_token() == target.authoritative_start_token()
            })
        })?;
        let vm = process_details_rows_with_local_time(
            item,
            &prefs,
            &LocalTimeRulesObservation::unsupported(0),
        );
        let mut out = target.name.clone();
        for (field, key) in OVERVIEW_FIELDS.iter().chain(EXTRA_FIELDS.iter()) {
            let value = match detail_value(&vm, *field) {
                DetailValue::Text(text) => text.clone(),
                DetailValue::Missing => missing_value(),
            };
            out.push_str(&format!("\n{}: {}", t(key), value));
        }
        if let Some(trend) = memory_leak_trend_summary(&item.mem_history) {
            out.push_str(&format!("\n{}: {}", t("proc_insights.memory_trend"), trend));
        }
        if let Some(trend) = handle_leak_trend_summary(&item.handle_history) {
            out.push_str(&format!("\n{}: {}", t("proc_insights.handle_trend"), trend));
        }
        if let Some(insights) = insights.filter(|projection| projection.target == *target) {
            let mut ready = 0_usize;
            let mut facet = |text: String, is_ready: bool| {
                if is_ready {
                    ready += 1;
                }
                out.push_str(&format!("\n{text}"));
            };
            let (text, is_ready) = facet_text(
                ProcessInsightFacet::Network,
                &insights.network,
                |snapshot| network_facet_text(snapshot, prefs),
            );
            facet(text, is_ready);
            let (text, is_ready) =
                facet_text(ProcessInsightFacet::Gpu, &insights.gpu, |snapshot| {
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
                ProcessInsightFacetState::Pending | ProcessInsightFacetState::Unavailable(_) => {
                    None
                }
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
        }
        Some(out)
    })
}
