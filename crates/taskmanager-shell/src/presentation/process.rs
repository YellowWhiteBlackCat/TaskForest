//! Process-list presentation summaries shared by all frontends.

use crate::presentation::{MISSING_VALUE, bytes};
use taskforest_core::LimitValue;
use taskforest_core::ProcessItem;
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::percent::{percent_text, precise_percent_text};
use taskforest_core::core::process::{format_ancestor_lineage, process_ancestor_lineage};
use taskforest_core::core::process_telemetry::{
    DeviceNodeClass, EpollSubscription, KernelEventNotifier, KernelNotifierKind, OpenFileEntry,
    OpenFileKind, ProcessResourceSnapshot, ProcessThreadInfo, ThreadPoolRole, ThreadState,
    ThreadWaitKind,
};
use taskmanager_application::{ProcessInsightFacet, i18n, i18n::t, project_process_resources};

/// Retrieve and format the ancestor lineage for a target PID from a process inventory.
#[must_use]
pub fn process_ancestor_lineage_summary(
    processes: Option<&[ProcessItem]>,
    target_pid: u32,
) -> String {
    processes.map_or_else(
        || "—".to_string(),
        |items| format_ancestor_lineage(&process_ancestor_lineage(items, target_pid)),
    )
}

/// Count live processes in Linux's uninterruptible `D` state. The count is
/// derived from the shared process projection so a missing snapshot remains
/// distinguishable from a measured zero.
/// Whether the process table's swap column earns its place.
///
/// Only a **measured zero** swap total proves the host has no swap device;
/// unknown telemetry (and the absence of a snapshot) keeps the column
/// visible, so absence is never fabricated into a hidden column. Every
/// frontend renders the processes table with the same answer.
#[must_use]
pub fn swap_column_visible(snapshot: Option<&SystemSnapshot>) -> bool {
    snapshot.is_none_or(|snapshot| snapshot.memory.current_swap_total_bytes() != Some(0))
}

#[must_use]
pub fn uninterruptible_process_count(processes: Option<&[ProcessItem]>) -> Option<usize> {
    processes.map(|items| {
        items
            .iter()
            .filter(|process| process.status_kind().is_uninterruptible())
            .count()
    })
}

/// Share of the observed process inventory currently in uninterruptible sleep.
/// A missing or empty inventory has no denominator and therefore no ratio.
#[must_use]
pub fn uninterruptible_process_ratio(processes: Option<&[ProcessItem]>) -> Option<f32> {
    let processes = processes.filter(|items| !items.is_empty())?;
    let count = processes
        .iter()
        .filter(|process| process.status_kind().is_uninterruptible())
        .count();
    Some(count as f32 / processes.len() as f32 * 100.0)
}

/// Compact aggregate diagnostic for the process-page subtitle. It is omitted
/// only when the inventory has not arrived or is empty. A measured zero stays
/// visible with its true zero-percent ratio instead of disappearing.
#[must_use]
pub fn uninterruptible_process_summary(processes: Option<&[ProcessItem]>) -> Option<String> {
    let count = uninterruptible_process_count(processes)?;
    let ratio = uninterruptible_process_ratio(processes)?;
    Some(format!(
        "{} {count} · {}",
        i18n::t("proc.d_state"),
        precise_percent_text(ratio)
    ))
}

/// Zombie-thread diagnostic for one process's thread facet: a
/// measured zero (or an empty thread list) yields no line — the
/// caller omits it instead of claiming a leak that is not there.
/// Only `Z` threads count; stopped/traced/dead states are distinct
/// lifecycle facts rendered per row by the facet itself.
#[must_use]
pub fn zombie_thread_summary(threads: &[ProcessThreadInfo]) -> Option<String> {
    let count = threads
        .iter()
        .filter(|thread| thread.state == ThreadState::Zombie)
        .count();
    (count > 0).then(|| format!("{}: {count}", i18n::t("proc_insights.zombie_threads")))
}

/// Off-CPU blocking breakdown over one process's threads: per
/// wait kind (runqueue, kernel lock, uninterruptible I/O, other),
/// the blocked-thread count and summed run-queue wait when sampled.
/// Kinds with no threads are omitted; no classified waits at all
/// yields no line.
#[must_use]
pub fn off_cpu_blocking_summary(threads: &[ProcessThreadInfo]) -> Option<String> {
    const KINDS: [ThreadWaitKind; 4] = [
        ThreadWaitKind::RunQueue,
        ThreadWaitKind::KernelLock,
        ThreadWaitKind::UninterruptibleIo,
        ThreadWaitKind::Other,
    ];
    let mut parts: Vec<String> = Vec::new();
    for kind in KINDS {
        let mut count = 0usize;
        let mut total_ns: u64 = 0;
        let mut sampled = false;
        for thread in threads
            .iter()
            .filter(|thread| thread.wait_kind == Some(kind))
        {
            count += 1;
            if let Some(ns) = thread.run_queue_wait_ns {
                sampled = true;
                total_ns = total_ns.saturating_add(ns);
            }
        }
        if count == 0 {
            continue;
        }
        parts.push(if sampled {
            format!(
                "{} {count} · {:.1}ms",
                kind.as_str(),
                total_ns as f64 / 1_000_000.0
            )
        } else {
            format!("{} {count}", kind.as_str())
        });
    }
    (!parts.is_empty()).then(|| {
        format!(
            "{}: {}",
            i18n::t("proc_insights.off_cpu"),
            parts.join(" · ")
        )
    })
}

/// Worker-pool census over one process's threads: the active, standby, and
/// unsampled-unknown role counts derived from the shared thread projection.
///
/// An empty inventory or a fully-unsampled inventory renders no line; the
/// caller omits the summary rather than claiming a worker pool that the
/// projection does not support. A measured zero standby thread stays visible
/// as a real zero, never dropped.
#[must_use]
pub fn thread_pool_worker_summary(threads: &[ProcessThreadInfo]) -> Option<String> {
    if threads.is_empty() {
        return None;
    }
    let mut active = 0_usize;
    let mut standby = 0_usize;
    let mut unknown = 0_usize;
    for thread in threads {
        match thread.pool_role() {
            ThreadPoolRole::Active => active += 1,
            ThreadPoolRole::Standby => standby += 1,
            ThreadPoolRole::Unknown => unknown += 1,
        }
    }
    // A fully-unsampled inventory has no classifiable worker pool to report;
    // the caller omits the line instead of counting only unknown roles.
    if active + standby == 0 {
        return None;
    }
    Some(format!(
        "{}: {} {} · {} {} · {} {}",
        i18n::t("proc_insights.pool_workers"),
        ThreadPoolRole::Active,
        active,
        ThreadPoolRole::Standby,
        standby,
        ThreadPoolRole::Unknown,
        unknown
    ))
}

/// Render the context-switch trigger census: voluntary vs involuntary
/// switch totals, and the observed lock waits, I/O sleeps, and preempted
/// threads. Returns `None` when no trigger was observed; zero-valued
/// trigger categories are omitted rather than rendered as fabricated
/// measurements.
#[must_use]
pub fn context_switch_triggers_summary(threads: &[ProcessThreadInfo]) -> Option<String> {
    let census = taskforest_core::context_switch_trigger_census(threads)?;
    let mut parts = vec![
        format!(
            "{} {}",
            i18n::t("proc_insights.cs_voluntary"),
            census.voluntary_total
        ),
        format!(
            "{} {}",
            i18n::t("proc_insights.cs_involuntary"),
            census.involuntary_total
        ),
    ];
    if census.lock_waits > 0 {
        parts.push(format!(
            "{} {}",
            i18n::t("proc_insights.cs_lock_waits"),
            census.lock_waits
        ));
    }
    if census.io_sleeps > 0 {
        parts.push(format!(
            "{} {}",
            i18n::t("proc_insights.cs_io_sleeps"),
            census.io_sleeps
        ));
    }
    if census.preempted > 0 {
        parts.push(format!(
            "{} {}",
            i18n::t("proc_insights.cs_preempted"),
            census.preempted
        ));
    }
    Some(format!(
        "{}: {}",
        i18n::t("proc_insights.cs_triggers"),
        parts.join(" · ")
    ))
}

/// Render the futex contention census: the total waiting threads and each
/// shared futex word address with its waiting tids. Returns `None` when no
/// thread was observed blocked in a futex wait.
#[must_use]
pub fn futex_contention_summary(threads: &[ProcessThreadInfo]) -> Option<String> {
    let groups = taskforest_core::futex_contention_groups(threads);
    if groups.is_empty() {
        return None;
    }
    let waiting: usize = groups.iter().map(|group| group.tids.len()).sum();
    let mut parts = vec![format!(
        "{} {waiting}",
        i18n::t("proc_insights.futex_waiting")
    )];
    for group in &groups {
        let tids = group
            .tids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        parts.push(format!(
            "{} 0x{:x} [{} {tids}]",
            i18n::t("proc_insights.futex_uaddr"),
            group.uaddr,
            i18n::t("proc_insights.futex_waiters"),
        ));
    }
    Some(format!(
        "{}: {}",
        i18n::t("proc_insights.futex_contention"),
        parts.join(" · ")
    ))
}

/// Render the normalized per-thread CPU contribution slices: each thread's
/// observed `cpu_percent` share of the process's total sampled rate. Returns
/// `None` when no thread carried an observed sample.
#[must_use]
pub fn thread_cpu_slice_summary(threads: &[ProcessThreadInfo]) -> Option<String> {
    let slices = taskforest_core::thread_cpu_slices(threads);
    if slices.is_empty() {
        return None;
    }
    Some(format!(
        "{}: {}",
        i18n::t("proc_insights.cpu_slices"),
        slices
            .iter()
            .map(|slice| format!(
                "{} {}",
                slice.tid,
                precise_percent_text(slice.share_percent)
            ))
            .collect::<Vec<_>>()
            .join(" · ")
    ))
}

/// Render the static TLS block sizing from the executable's ELF `PT_TLS`
/// header: the per-thread static block size, its initialized portion, and
/// its alignment. Returns `None` when no sizing counter was observed.
#[must_use]
pub fn thread_local_storage_summary(
    tls: &taskforest_core::ThreadLocalStorageSizing,
) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(value) = tls.static_block_bytes {
        parts.push(format!(
            "{} {}",
            i18n::t("proc_insights.tls_static_block"),
            crate::presentation::bytes(value)
        ));
    }
    if let Some(value) = tls.initialized_bytes {
        parts.push(format!(
            "{} {}",
            i18n::t("proc_insights.tls_initialized"),
            crate::presentation::bytes(value)
        ));
    }
    if let Some(value) = tls.align_bytes {
        parts.push(format!(
            "{} {}",
            i18n::t("proc_insights.tls_align"),
            crate::presentation::bytes(value)
        ));
    }
    (!parts.is_empty()).then(|| format!("{}: {}", i18n::t("proc_insights.tls"), parts.join(" · ")))
}

/// Render the thread lifecycle churn against the previous topology frame.
/// Returns `None` when no frame pair produced thread lifecycle events (no
/// warning when the observed thread set did not churn).
#[must_use]
pub fn thread_churn_summary(churn: &taskforest_core::ThreadChurn) -> Option<String> {
    if churn.total() == 0 {
        return None;
    }
    Some(format!(
        "{}: {} {} · {} {}",
        i18n::t("proc_insights.thread_churn"),
        i18n::t("proc_insights.spawned"),
        churn.spawned,
        i18n::t("proc_insights.exited"),
        churn.exited,
    ))
}

/// Long-term memory trend over one process's shared history samples
/// (bytes): compares the first-third and last-third finite-sample
/// means. A relative move of at least 5% classifies as growing or
/// shrinking; anything smaller is stable. Fewer than six finite
/// samples (or a non-positive first-third mean) have no trend — the
/// caller omits the row instead of fabricating a verdict.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TrendDirection {
    Growing,
    Shrinking,
    Stable,
}

/// Shared first-third vs last-third classifier behind the trend
/// summaries: fewer than six finite samples (or a non-positive
/// first-third mean) have no trend.
fn trend_direction(samples: &[f32]) -> Option<TrendDirection> {
    let finite: Vec<f32> = samples.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.len() < 6 {
        return None;
    }
    let third = finite.len() / 3;
    let mean = |part: &[f32]| part.iter().sum::<f32>() / part.len() as f32;
    let first = mean(&finite[..third]);
    let last = mean(&finite[finite.len() - third..]);
    if first <= 0.0 {
        return None;
    }
    let delta = (last - first) / first;
    Some(if delta >= 0.05 {
        TrendDirection::Growing
    } else if delta <= -0.05 {
        TrendDirection::Shrinking
    } else {
        TrendDirection::Stable
    })
}

#[must_use]
pub fn memory_leak_trend_summary(samples: &[f32]) -> Option<String> {
    let key = match trend_direction(samples)? {
        TrendDirection::Growing => "proc_insights.memory_trend_growing",
        TrendDirection::Shrinking => "proc_insights.memory_trend_shrinking",
        TrendDirection::Stable => "proc_insights.memory_trend_stable",
    };
    Some(i18n::t(key).to_owned())
}

/// Descriptor/handle trend over one process's shared history
/// samples (counts): the same first-third vs last-third
/// classifier as the memory trend, so a monotonic handle leak
/// reads Growing while churn-flat counts stay Stable.
#[must_use]
pub fn handle_leak_trend_summary(samples: &[f32]) -> Option<String> {
    let key = match trend_direction(samples)? {
        TrendDirection::Growing => "proc_insights.handle_trend_growing",
        TrendDirection::Shrinking => "proc_insights.handle_trend_shrinking",
        TrendDirection::Stable => "proc_insights.handle_trend_stable",
    };
    Some(i18n::t(key).to_owned())
}

/// Format the open-file descriptor count against the process's soft/hard limits
/// from the shared resource projection.
///
/// When limits are available, formats:
/// - Both finite & differing: `"{count} / {soft} ({pct}%) [max {hard}]"`
/// - Both finite & equal: `"{count} / {soft} ({pct}%)"`
/// - Soft finite, hard unlimited: `"{count} / {soft} ({pct}%) [max {unlimited_label}]"`
/// - Soft unlimited: `"{count} / {unlimited_label}"`
///
/// Returns `None` if neither soft nor hard limit is available.
#[must_use]
pub fn format_open_files_saturation(
    count: u64,
    soft: Option<LimitValue>,
    hard: Option<LimitValue>,
    unlimited_label: &str,
) -> Option<String> {
    match (soft, hard) {
        (None, None) => None,
        (Some(LimitValue::Unlimited), _) => Some(format!("{count} / {unlimited_label}")),
        (Some(LimitValue::Value(soft_val)), Some(LimitValue::Value(hard_val))) => {
            let pct = (count as f64 / soft_val.max(1) as f64) * 100.0;
            if soft_val == hard_val {
                Some(format!("{count} / {soft_val} ({})", percent_text(pct)))
            } else {
                Some(format!(
                    "{count} / {soft_val} ({}) [max {hard_val}]",
                    percent_text(pct)
                ))
            }
        }
        (Some(LimitValue::Value(soft_val)), Some(LimitValue::Unlimited)) => {
            let pct = (count as f64 / soft_val.max(1) as f64) * 100.0;
            Some(format!(
                "{count} / {soft_val} ({}) [max {unlimited_label}]",
                percent_text(pct)
            ))
        }
        (Some(LimitValue::Value(soft_val)), None) => {
            let pct = (count as f64 / soft_val.max(1) as f64) * 100.0;
            Some(format!("{count} / {soft_val} ({})", percent_text(pct)))
        }
        (None, Some(LimitValue::Value(hard_val))) => Some(format!("{count} [max {hard_val}]")),
        (None, Some(LimitValue::Unlimited)) => Some(format!("{count} [max {unlimited_label}]")),
    }
}

#[cfg(test)]
#[path = "../../tests/headless/presentation_process_tests.rs"]
mod tests;

/// Neutral labels for the independent process-inspection selectors.
#[must_use]
pub fn process_insight_facet_label(facet: ProcessInsightFacet) -> &'static str {
    i18n::t(match facet {
        ProcessInsightFacet::Network => "common.network",
        ProcessInsightFacet::Gpu => "common.gpu",
        ProcessInsightFacet::Resources => "proc_insights.resource_limits",
        ProcessInsightFacet::Isolation => "proc_insights.isolation",
        ProcessInsightFacet::Threads => "proc_insights.threads",
        ProcessInsightFacet::OpenFiles => "proc_insights.open_files",
        ProcessInsightFacet::Environment => "prop.environment",
        ProcessInsightFacet::MemoryMaps => "proc_insights.memory_maps",
    })
}

/// Complete current resource limits with quantity units and typed missing values.
pub fn process_resource_rows(resources: &ProcessResourceSnapshot) -> Vec<(String, String)> {
    let projection = project_process_resources(resources);
    let memory = match (projection.memory_usage_bytes, projection.memory_limit) {
        (Some(used), Some(LimitValue::Value(limit))) => {
            Some(format!("{} / {}", bytes(used), bytes(limit)))
        }
        (Some(used), Some(LimitValue::Unlimited)) => Some(format!("{} / ∞", bytes(used))),
        (Some(used), None) => Some(bytes(used)),
        (None, Some(LimitValue::Value(limit))) => Some(format!("— / {}", bytes(limit))),
        (None, Some(LimitValue::Unlimited)) => Some("— / ∞".to_owned()),
        (None, None) => None,
    };
    let memory = projection
        .memory_limit
        .and_then(|limit| limit.usage_percent(projection.memory_usage_bytes))
        .map_or(memory.clone(), |percent| {
            memory.map(|value| format!("{value} ({})", percent_text(percent)))
        });
    let memory_high = projection.memory_high_limit.map(|limit| match limit {
        LimitValue::Unlimited => "∞".to_owned(),
        LimitValue::Value(limit) => bytes(limit),
    });
    let cpu_quota = match (
        projection.cpu_time_quota_micros,
        projection.cpu_time_period_micros,
    ) {
        (Some(LimitValue::Unlimited), _) => Some("CPU ∞".to_owned()),
        (Some(LimitValue::Value(quota)), Some(period)) if period > 0 => Some(format!(
            "CPU {}",
            percent_text((quota as f64 / period as f64) * 100.0)
        )),
        (Some(LimitValue::Value(quota)), _) => Some(format!("CPU {quota}µs")),
        (None, _) => None,
    };
    let pids = match (projection.process_count, projection.process_limit) {
        (Some(count), Some(LimitValue::Value(limit))) => {
            Some(format!("{count} / {limit} {}", t("proc_insights.pids")))
        }
        (Some(count), Some(LimitValue::Unlimited)) => {
            Some(format!("{count} / ∞ {}", t("proc_insights.pids")))
        }
        (Some(count), None) => Some(format!("{count} {}", t("proc_insights.pids"))),
        (None, Some(LimitValue::Value(limit))) => {
            Some(format!("— / {limit} {}", t("proc_insights.pids")))
        }
        (None, Some(LimitValue::Unlimited)) => Some(format!("— / ∞ {}", t("proc_insights.pids"))),
        (None, None) => None,
    };
    let pids = projection
        .process_limit
        .and_then(|limit| limit.usage_percent(projection.process_count))
        .map_or(pids.clone(), |percent| {
            pids.map(|value| format!("{value} ({})", percent_text(percent)))
        });
    let resource_group = projection.resource_group.map(ToOwned::to_owned);

    [
        ("common.memory", memory),
        ("proc_insights.memory_high", memory_high),
        ("proc_insights.cpu_quota", cpu_quota),
        ("proc_insights.pids", pids),
        ("proc_insights.resource_group", resource_group),
    ]
    .into_iter()
    .map(|(label, value)| {
        (
            t(label).to_owned(),
            value.unwrap_or_else(|| MISSING_VALUE.to_owned()),
        )
    })
    .collect()
}

/// Format a single process item as tab-separated values (TSV).
#[must_use]
pub fn process_to_tsv(process: &ProcessItem) -> String {
    let user = process
        .current_user()
        .unwrap_or_else(|| MISSING_VALUE.to_owned());
    let cpu = process
        .current_cpu_percentage()
        .map_or_else(|| MISSING_VALUE.to_owned(), precise_percent_text);
    let memory = process
        .current_memory_bytes()
        .map_or_else(|| MISSING_VALUE.to_owned(), bytes);
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}",
        process.pid,
        process.name,
        cpu,
        memory,
        if user.is_empty() { "—" } else { &user },
        process.status,
    )
}

/// Format multiple processes as multi-row TSV with a header.
#[must_use]
pub fn processes_to_tsv(processes: &[ProcessItem]) -> String {
    let mut output = String::from("PID\tName\tCPU\tMemory\tUser\tStatus\n");
    for proc in processes {
        output.push_str(&process_to_tsv(proc));
        output.push('\n');
    }
    output
}

/// Render one open-file descriptor row: `fd {fd} [{kind}] → {target}`.
///
/// This is the SINGLE open-file row spelling (ADR-020): the GPUI Properties
/// dialog, the TUI Insights preview, and the Iced Insights facet must not
/// disagree about how the same descriptor reads. The `fd` prefix names the
/// number's meaning, the bracketed kind is the typed handle class, and the
/// arrow separates the descriptor from its resolved path.
///
/// A descriptor whose readlink failed keeps its row: the target falls back to
/// the caller's typed unreadable marker, never a blank cell and never a
/// fabricated path. A deleted descriptor keeps its target and gains the
/// `[deleted]` marker, so the row stays honest about what the host reported.
#[must_use]
pub fn format_open_file_row(entry: &OpenFileEntry, unreadable: &str) -> String {
    let target = entry
        .target
        .clone()
        .unwrap_or_else(|| unreadable.to_string());
    let kind = match entry.resolved_kind() {
        OpenFileKind::Device => match entry.device_class() {
            Some(class) if class != DeviceNodeClass::Other => {
                format!("device:{}", class.as_str())
            }
            _ => "device".to_owned(),
        },
        kind => kind.as_str().to_owned(),
    };
    let mut row = if entry.deleted {
        format!("fd {} [{kind}] → {target} [deleted]", entry.fd)
    } else {
        format!("fd {} [{kind}] → {target}", entry.fd)
    };
    if let Some(seals) = entry.seals {
        let names = memfd_seal_names(seals);
        let decoded = if names.is_empty() {
            i18n::t("proc_insights.seals_none")
        } else {
            names.as_str()
        };
        row.push_str(&format!(" · {} {decoded}", i18n::t("proc_insights.seals")));
    }
    row
}

/// Render the kernel asynchronous-notification inventory of one process's
/// open descriptors: a shared header with the observed count and one line
/// per notifier naming its descriptor, primitive kind, and the typed fdinfo
/// facts that were observed. Absent counters are omitted, never fabricated.
///
/// An empty inventory yields `None` so the caller omits the section instead
/// of claiming an event-notifier surface with no notifier.
#[must_use]
pub fn kernel_event_notifier_summary(notifiers: &[KernelEventNotifier]) -> Option<String> {
    if notifiers.is_empty() {
        return None;
    }
    let mut lines = vec![format!(
        "{} · {}",
        i18n::t("proc_insights.kernel_notifiers"),
        notifiers.len()
    )];
    for notifier in notifiers {
        let mut parts = vec![format!("fd {} [{}]", notifier.fd, notifier.kind.as_str())];
        match notifier.kind {
            KernelNotifierKind::Eventfd => {
                if let Some(count) = notifier.eventfd_count {
                    parts.push(format!(
                        "{} {count}",
                        i18n::t("proc_insights.notifier_count")
                    ));
                }
                if notifier.eventfd_semaphore == Some(true) {
                    parts.push(i18n::t("proc_insights.notifier_semaphore").to_owned());
                }
            }
            KernelNotifierKind::Signalfd => {
                if let Some(mask) = notifier.signal_mask {
                    parts.push(format!(
                        "{} 0x{mask:x}",
                        i18n::t("proc_insights.notifier_signal_mask")
                    ));
                }
            }
            KernelNotifierKind::Timerfd => {
                if let Some(clock_id) = notifier.timer_clock_id {
                    parts.push(format!(
                        "{} {clock_id}",
                        i18n::t("proc_insights.notifier_timer_clock")
                    ));
                }
            }
        }
        lines.push(parts.join(" · "));
    }
    Some(lines.join("\n"))
}

/// Render the epoll(7) subscription inventory of one process's open
/// descriptors: a shared header with the observed count and one line per
/// watch naming the epoll instance, the watched descriptor, the verbatim
/// kernel interest mask, the read/write interest the mask requests, and the
/// stored userdata when it was observed. Absent facts are omitted, never
/// fabricated.
///
/// An empty inventory yields `None` so the caller omits the section instead
/// of claiming a hotspot surface with no watch.
#[must_use]
pub fn epoll_subscription_summary(subscriptions: &[EpollSubscription]) -> Option<String> {
    if subscriptions.is_empty() {
        return None;
    }
    let mut lines = vec![format!(
        "{} · {}",
        i18n::t("proc_insights.epoll_subscriptions"),
        subscriptions.len()
    )];
    for subscription in subscriptions {
        let mut parts = vec![
            format!(
                "epoll {} ← {} {}",
                subscription.epoll_fd,
                subscription.watched_fd,
                i18n::t("proc_insights.watched")
            ),
            format!(
                "{} 0x{:x}",
                i18n::t("proc_insights.interest_mask"),
                subscription.events
            ),
        ];
        if subscription.is_read_interested() {
            parts.push(i18n::t("proc_insights.read_interest").to_owned());
        }
        if subscription.is_write_interested() {
            parts.push(i18n::t("proc_insights.write_interest").to_owned());
        }
        if let Some(data) = subscription.data {
            parts.push(format!(
                "{} {data}",
                i18n::t("proc_insights.watch_userdata")
            ));
        }
        lines.push(parts.join(" · "));
    }
    Some(lines.join("\n"))
}

/// Decode an `F_SEAL_*` bitmask into seal names joined by `+`.
/// Unknown bits render as their hex value so nothing is silently
/// dropped; a zero mask yields an empty string.
#[must_use]
pub fn memfd_seal_names(seals: u32) -> String {
    const KNOWN: [(u32, &str); 4] = [
        (0x0001, "F_SEAL_WRITE"),
        (0x0002, "F_SEAL_SHRINK"),
        (0x0004, "F_SEAL_GROW"),
        (0x0008, "F_SEAL_SEAL"),
    ];
    let mut parts: Vec<String> = KNOWN
        .iter()
        .filter(|(bit, _)| seals & bit != 0)
        .map(|(_, name)| (*name).to_owned())
        .collect();
    let unknown = seals & !0x000f;
    if unknown != 0 {
        parts.push(format!("0x{unknown:x}"));
    }
    parts.join("+")
}
