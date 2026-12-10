//! Process-properties text folded from the owner details VM.
//!
//! Field order and label keys mirror the GPUI details renderer; values
//! come from `process_details_rows_with_local_time` verbatim.

use std::sync::Arc;

use taskforest_core::config::Config;
use taskforest_core::core::process::{FrozenProcessIdentity, ProcessItem};
use taskforest_core::core::time::LocalTimeRulesObservation;
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::t;
use taskmanager_application::process_details_vm::{
    ProcessDetailsField, process_details_rows_with_local_time,
};
use taskmanager_application::{
    ProcessInsightFacet, ProcessInsightFacetState, ProcessInsightUnavailable,
    ProjectedProcessInsights, project_process_resources,
};
use taskmanager_shell::presentation::{
    format_open_files_saturation, observed_precise_percentage, process_insight_facet_label,
    process_resource_rows,
};

/// Properties-bar field order with owner locale label keys, mirroring
/// the GPUI details renderer's Overview + Command sections.
const DETAILS_FIELDS: [(ProcessDetailsField, &str); 21] = [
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
    (ProcessDetailsField::Exe, "prop.location"),
    (ProcessDetailsField::Cmdline, "prop.command_line"),
    (ProcessDetailsField::Cpu, "common.cpu"),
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
        for (field, key) in DETAILS_FIELDS {
            let value = vm
                .iter()
                .find(|row| row.field == field)
                .and_then(|row| row.value.as_str())
                .unwrap_or("—");
            out.push_str(&format!("\n{}: {}", t(key), value));
        }
        if let Some(insights) = insights.filter(|projection| projection.target == *target) {
            let mut ready = 0_usize;
            let mut facet = |text: String, is_ready: bool| {
                if is_ready {
                    ready += 1;
                }
                out.push_str(&format!("\n{text}"));
            };
            let saturation = match (&insights.open_files, &insights.resources) {
                (
                    ProcessInsightFacetState::Current(open_files),
                    ProcessInsightFacetState::Current(resources),
                ) => {
                    let projected = project_process_resources(resources);
                    format_open_files_saturation(
                        open_files.entries.len() as u64,
                        projected.open_files_soft_limit,
                        projected.open_files_hard_limit,
                        "∞",
                    )
                }
                _ => None,
            };
            let (text, is_ready) = facet_text(
                ProcessInsightFacet::Network,
                &insights.network,
                |snapshot| {
                    format!(
                        "{} · ↓{} ↑{}",
                        snapshot.connections.len(),
                        snapshot
                            .rx_bytes_per_sec
                            .map_or_else(|| "—".to_owned(), |value| value.to_string()),
                        snapshot
                            .tx_bytes_per_sec
                            .map_or_else(|| "—".to_owned(), |value| value.to_string()),
                    )
                },
            );
            facet(text, is_ready);
            let (text, is_ready) =
                facet_text(ProcessInsightFacet::Gpu, &insights.gpu, |snapshot| {
                    format!("{} · {:?}", snapshot.devices.len(), snapshot.state)
                });
            facet(text, is_ready);
            let (text, is_ready) = facet_text(
                ProcessInsightFacet::Resources,
                &insights.resources,
                |snapshot| {
                    process_resource_rows(snapshot)
                        .iter()
                        .take(4)
                        .map(|(label, value)| format!("{label} {value}"))
                        .collect::<Vec<_>>()
                        .join("; ")
                },
            );
            facet(text, is_ready);
            let (text, is_ready) = facet_text(
                ProcessInsightFacet::Isolation,
                &insights.isolation,
                |snapshot| {
                    format!(
                        "{} · {} · {}",
                        snapshot
                            .kind
                            .as_ref()
                            .map_or_else(|| "—".to_owned(), |kind| format!("{kind:?}")),
                        snapshot.container_id.as_deref().unwrap_or("—"),
                        snapshot
                            .sandboxed
                            .map_or_else(|| "—".to_owned(), |value| value.to_string()),
                    )
                },
            );
            facet(text, is_ready);
            let (text, is_ready) = facet_text(
                ProcessInsightFacet::Threads,
                &insights.threads,
                |snapshot| {
                    let rows = snapshot
                        .threads
                        .iter()
                        .take(3)
                        .map(|thread| {
                            let cpu = observed_precise_percentage(thread.cpu_percent);
                            format!("{} {cpu}", thread.tid)
                        })
                        .collect::<Vec<_>>()
                        .join(" · ");
                    if rows.is_empty() {
                        snapshot.threads.len().to_string()
                    } else {
                        format!("{} · {rows}", snapshot.threads.len())
                    }
                },
            );
            facet(text, is_ready);
            let (text, is_ready) = facet_text(
                ProcessInsightFacet::OpenFiles,
                &insights.open_files,
                |snapshot| {
                    let count_label = saturation
                        .clone()
                        .unwrap_or_else(|| snapshot.entries.len().to_string());
                    let mut text = format!("{count_label} · {}", snapshot.unreadable_count);
                    for entry in snapshot.entries.iter().take(4) {
                        text.push_str(&format!("\n{} {}", entry.fd, entry.target_or("—")));
                    }
                    text
                },
            );
            facet(text, is_ready);
            let (text, is_ready) = facet_text(
                ProcessInsightFacet::Environment,
                &insights.environment,
                |snapshot| {
                    format!(
                        "{} · {}",
                        snapshot
                            .working_directory
                            .as_ref()
                            .map_or_else(|| "—".to_owned(), |path| path.display().to_string()),
                        snapshot.entries.len(),
                    )
                },
            );
            facet(text, is_ready);
            out.push_str(&format!("\n{}: {ready}/7", t("prop.insights")));
        }
        Some(out)
    })
}

/// One facet line: owner label plus its typed summary, honest absence
/// for pending, and the typed reason kind when unavailable.
fn facet_text<T>(
    facet: ProcessInsightFacet,
    state: &ProcessInsightFacetState<T>,
    summarize: impl Fn(&T) -> String,
) -> (String, bool) {
    let label = process_insight_facet_label(facet);
    match state {
        ProcessInsightFacetState::Current(snapshot) => {
            (format!("{label}: {}", summarize(snapshot)), true)
        }
        ProcessInsightFacetState::Pending => (format!("{label}: —"), false),
        ProcessInsightFacetState::Unavailable(kind) => (
            format!(
                "{label}: {}",
                match kind {
                    ProcessInsightUnavailable::Provider(failure) => format!("{failure:?}"),
                    ProcessInsightUnavailable::Submission(kind) => format!("{kind:?}"),
                }
            ),
            false,
        ),
    }
}
