//! The larger Properties facet tables, restricted to the owner's requested row page.

use taskforest_core::core::metrics::ListeningSocket;
use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::process_telemetry::{
    ConnectionTransport, MutexContentionProjection, ProcessConnection, ProcessThreadInfo,
    SocketConnectionAuditHistory, ThreadWaitKind, VmaSnapshotState,
};
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::i18n::{self, t};
use taskmanager_application::process_details_vm::render_environment_value;
use taskmanager_application::project_process_resources;
use taskmanager_shell::presentation::{
    allocator_inference_summary, application_protocol_summary, code_injection_summary,
    connection_audit_rows, connection_audit_summary, connection_transport_label,
    context_switch_triggers_summary, epoll_subscription_summary, format_open_file_row,
    format_open_files_saturation, futex_contention_summary, kernel_event_notifier_summary,
    malicious_connection_summary, memory_probe_rows, memory_probe_summary, memory_rollup_summary,
    missing_value, mutex_contention_summary, network_connection_counters_summary,
    off_cpu_blocking_summary, orphan_socket_leak_summary, pipe_graph_rows, pipe_graph_summary,
    pipe_peer_rows, pipe_peer_summary, process_energy_impact_summary,
    process_wakeup_frequency_summary, thread_churn_summary, thread_cpu_slice_summary,
    thread_local_storage_summary, thread_pool_worker_summary, uds_peer_rows, uds_peer_summary,
    vma_diff_rows, vma_diff_summary, writeback_pressure_summary, zombie_thread_summary,
};
use zhuge_ui_core::row_page::RowPage;

use super::{is_healthy, metric, status_label};
use crate::text::one_line;

/// `format_connection` parity: transport/family spelling, loopback
/// scope, and the finite non-negative RTT suffix.
fn format_connection(connection: &ProcessConnection) -> String {
    let transport = connection_transport_label(connection);
    let scope = if connection.is_loopback() {
        "LOOPBACK"
    } else {
        "EXTERNAL"
    };
    let rtt = connection
        .rtt_ms
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map_or_else(String::new, |value| {
            format!(" · {} {value:.1} ms", i18n::t("net.rtt"))
        });
    let queue = if connection.send_queue_bytes.is_some() || connection.recv_queue_bytes.is_some() {
        let send = connection
            .send_queue_bytes
            .map_or_else(missing_value, |value| value.to_string());
        let recv = connection
            .recv_queue_bytes
            .map_or_else(missing_value, |value| value.to_string());
        format!(
            " · {} {send}/{recv}",
            i18n::t("proc_insights.queue_backlog")
        )
    } else {
        String::new()
    };
    format!(
        "{transport} [{} · {scope}]  {} → {}{rtt}{queue}",
        connection.state, connection.local, connection.remote
    )
}

/// The GPUI `format_rate` fold: the owner quantity spelling, or the
/// typed availability label when the counter was not observed.
fn format_rate(units: UnitPreferences, value: Option<u64>, unavailable: &str) -> String {
    value
        .map(|value| units.format_quantity(value, QuantityFamily::Network, true))
        .unwrap_or_else(|| unavailable.to_string())
}

pub(in crate::bridge::properties) fn network_facet_text(
    snapshot: &taskforest_core::core::process_telemetry::ProcessNetworkSnapshot,
    prefs: UnitPreferences,
    rows: RowPage,
    listening: &[ListeningSocket],
    audit: Option<&SocketConnectionAuditHistory>,
) -> String {
    let title = t("proc_insights.network_throughput");
    let availability = status_label(snapshot.traffic_state.status);
    let mut out = format!(
        "{title}: {} {}",
        metric(
            t("proc_insights.received"),
            format_rate(prefs, snapshot.rx_bytes_per_sec, availability)
        ),
        metric(
            t("proc_insights.sent"),
            format_rate(prefs, snapshot.tx_bytes_per_sec, availability)
        ),
    );
    if let Some(summary) = snapshot
        .connection_counters
        .as_ref()
        .and_then(network_connection_counters_summary)
    {
        out.push_str(&format!("\n{}", metric(title, summary)));
    }
    if let Some(summary) = application_protocol_summary(&snapshot.connections) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = orphan_socket_leak_summary(&snapshot.connections, listening) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = malicious_connection_summary(&snapshot.connections) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(audit) = audit {
        if let Some(summary) = connection_audit_summary(audit) {
            out.push_str(&format!("\n{summary}"));
        }
        for row in connection_audit_rows(audit) {
            out.push('\n');
            out.push_str(&one_line(&row));
        }
    }
    if snapshot.connections.is_empty() {
        out.push_str(&format!("\n{}", t("proc_insights.no_connections")));
    } else {
        out.push_str(&format!(
            "\n{} · {}",
            t("proc_insights.connections"),
            snapshot.connections.len()
        ));
        for connection in snapshot.connections[rows.range()].iter() {
            out.push_str(&format!("\n{}", one_line(&format_connection(connection))));
        }
    }
    // Keep the provider's Unix-socket facts tied to the same connection
    // page: an off-page socket isn't reachable through a second hidden list.
    let sockets = snapshot.connections[rows.range()]
        .iter()
        .filter(|connection| connection.transport == ConnectionTransport::Local);
    if sockets.clone().next().is_some() {
        let total = snapshot
            .connections
            .iter()
            .filter(|connection| connection.transport == ConnectionTransport::Local)
            .count();
        out.push_str(&format!("\n{} · {total}", t("proc_insights.unix_sockets")));
        for connection in sockets {
            let inode = connection
                .provider_key
                .as_ref()
                .and_then(|key| key.as_numeric())
                .map_or_else(missing_value, |value| value.to_string());
            let socket = format!("{} · {} · ino {inode}", connection.local, connection.state);
            out.push('\n');
            out.push_str(&one_line(&socket));
        }
    }
    out
}

fn format_thread(thread: &ProcessThreadInfo) -> String {
    let cpu = thread
        .cpu_time_secs
        .map(|value| format!("{value:.1}s"))
        .unwrap_or_else(missing_value);
    let cpu_percent = thread
        .cpu_percent
        .map(precise_percent_text)
        .unwrap_or_else(missing_value);
    let comm = if thread.comm.is_empty() {
        missing_value()
    } else {
        thread.comm.clone()
    };
    let wait = thread.run_queue_wait_ns.map(|nanos| {
        let kind = thread
            .wait_kind
            .map(ThreadWaitKind::as_str)
            .unwrap_or("wait");
        format!("{kind} {:.1}ms", nanos as f64 / 1_000_000.0)
    });
    let mut line = format!(
        "{}  {}  {}  {}  {}",
        thread.tid,
        comm,
        thread.state.as_short_label(),
        cpu,
        cpu_percent,
    );
    if let Some(wchan) = &thread.wchan {
        line = format!(
            "{}  {}  {}  {}  {}  [{}]",
            thread.tid,
            comm,
            thread.state.as_short_label(),
            cpu,
            cpu_percent,
            wchan,
        );
    }
    if let Some(wait) = wait {
        line.push_str("  ");
        line.push_str(&wait);
    }
    if thread.voluntary_context_switches.is_some() || thread.involuntary_context_switches.is_some()
    {
        let voluntary = thread
            .voluntary_context_switches
            .map_or_else(missing_value, |value| value.to_string());
        let involuntary = thread
            .involuntary_context_switches
            .map_or_else(missing_value, |value| value.to_string());
        line.push_str(&format!(
            "  {} {voluntary}/{involuntary}",
            t("proc_insights.ctx_switches")
        ));
    }
    if let Some(scheduling) = scheduling_facts_text(thread) {
        line.push_str("  ");
        line.push_str(&scheduling);
    }
    line
}

/// Render one thread's scheduling facts (nice priority and CPU affinity) as
/// a compact `Nice n · CPUs list` suffix. Returns `None` when neither fact
/// was observed; an absent fact is never rendered as a default.
fn scheduling_facts_text(thread: &ProcessThreadInfo) -> Option<String> {
    let nice = thread
        .nice
        .map(|value| format!("{} {}", t("proc_insights.thread_nice"), value));
    let cpus = thread
        .cpu_affinity
        .as_ref()
        .map(|list| format!("{} {}", t("proc_insights.thread_cpus"), list.range_text()));
    match (nice, cpus) {
        (Some(nice), Some(cpus)) => Some(format!("{nice} · {cpus}")),
        (Some(nice), None) => Some(nice),
        (None, Some(cpus)) => Some(cpus),
        (None, None) => None,
    }
}

pub(in crate::bridge::properties) fn threads_facet_text(
    threads: &taskforest_core::core::process_telemetry::ProcessThreads,
    gpu: Option<&taskforest_core::core::process_telemetry::ProcessGpuSnapshot>,
    mutex_projection: Option<&MutexContentionProjection>,
    rows: RowPage,
) -> String {
    let title = t("proc_insights.threads");
    if !is_healthy(threads.state.status) {
        return format!("{title}: {}", status_label(threads.state.status));
    }
    if threads.threads.is_empty() {
        return format!("{title}: {}", t("proc_insights.no_threads"));
    }
    let mut out = format!("{title} · {}", threads.threads.len());
    if let Some(summary) = zombie_thread_summary(&threads.threads) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = off_cpu_blocking_summary(&threads.threads) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = thread_pool_worker_summary(&threads.threads) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = context_switch_triggers_summary(&threads.threads) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = process_wakeup_frequency_summary(threads) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = process_energy_impact_summary(threads, gpu) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = futex_contention_summary(&threads.threads) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = mutex_projection.and_then(mutex_contention_summary) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = thread_cpu_slice_summary(&threads.threads) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = threads.tls.as_ref().and_then(thread_local_storage_summary) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = threads.churn.as_ref().and_then(thread_churn_summary) {
        out.push_str(&format!("\n{summary}"));
    }
    out.push_str(&format!(
        "\n{}  {}  {}  {}  {}  {}  {}  {}",
        t("proc_insights.thread_id_fallback"),
        t("common.name"),
        t("proc_insights.thread_state_fallback"),
        t("proc_insights.thread_cpu_time"),
        t("proc_insights.thread_wait"),
        t("proc_insights.thread_cpu_percent"),
        t("proc_insights.thread_nice"),
        t("proc_insights.thread_cpus"),
    ));
    for thread in &threads.threads[rows.range()] {
        out.push_str(&format!("\n{}", one_line(&format_thread(thread))));
    }
    out
}

pub(in crate::bridge::properties) fn open_files_facet_text(
    snapshot: &taskforest_core::core::process_telemetry::ProcessOpenFiles,
    resources: Option<&taskforest_core::core::process_telemetry::ProcessResourceSnapshot>,
    local_pid: Option<u32>,
    rows: RowPage,
) -> String {
    let title = t("proc_insights.open_files");
    if !is_healthy(snapshot.state.status) {
        return format!("{title}: {}", status_label(snapshot.state.status));
    }
    if snapshot.entries.is_empty() {
        return format!("{title}: {}", t("proc_insights.no_open_files"));
    }
    let projected = resources.map(project_process_resources);
    let count = snapshot.entries.len() as u64;
    let saturation = projected.as_ref().and_then(|resources| {
        format_open_files_saturation(
            count,
            resources.open_files_soft_limit,
            resources.open_files_hard_limit,
            t("proc_insights.unlimited"),
        )
    });
    let count_label = saturation.unwrap_or_else(|| snapshot.entries.len().to_string());
    let mut out = if snapshot.unreadable_count > 0 {
        format!(
            "{title} · {count_label} · {} {}",
            snapshot.unreadable_count,
            t("proc_insights.unreadable")
        )
    } else {
        format!("{title} · {count_label}")
    };
    // The notifier and epoll sections sit above the paginated rows so they
    // stay inside the bounded row window instead of falling past it.
    if let Some(summary) = kernel_event_notifier_summary(&snapshot.notifiers) {
        out.push('\n');
        out.push_str(&summary);
    }
    if let Some(summary) = epoll_subscription_summary(&snapshot.epoll_subscriptions) {
        out.push('\n');
        out.push_str(&summary);
    }
    if let Some(summary) = pipe_peer_summary(&snapshot.pipe_peer_links) {
        out.push('\n');
        out.push_str(&summary);
        for row in pipe_peer_rows(&snapshot.pipe_peer_links) {
            out.push('\n');
            out.push_str(&one_line(&row));
        }
    }
    if let Some(summary) = pipe_graph_summary(local_pid, &snapshot.pipe_peer_links) {
        out.push('\n');
        out.push_str(&one_line(&summary));
        for row in pipe_graph_rows(local_pid, &snapshot.pipe_peer_links) {
            out.push('\n');
            out.push_str(&one_line(&row));
        }
    }
    if let Some(summary) = uds_peer_summary(&snapshot.uds_peer_links) {
        out.push('\n');
        out.push_str(&one_line(&summary));
        for row in uds_peer_rows(&snapshot.uds_peer_links) {
            out.push('\n');
            out.push_str(&one_line(&row));
        }
    }
    for entry in &snapshot.entries[rows.range()] {
        out.push_str(&format!(
            "\n{}",
            one_line(&format_open_file_row(entry, t("proc_insights.unreadable")))
        ));
    }
    out
}

pub(in crate::bridge::properties) fn memory_maps_facet_text(
    maps: &taskforest_core::core::process_telemetry::ProcessMemoryMaps,
    vma_state: Option<&VmaSnapshotState>,
    rows: RowPage,
) -> String {
    let title = t("proc_insights.memory_maps");
    if !is_healthy(maps.state.status) {
        return format!("{title}: {}", status_label(maps.state.status));
    }
    if maps.regions.is_empty() {
        return format!("{title}: {}", t("proc_insights.no_memory_regions"));
    }
    let header = if maps.truncated_count > 0 {
        format!(
            "{title} · {} · +{}",
            maps.regions.len(),
            maps.truncated_count,
        )
    } else {
        format!("{title} · {}", maps.regions.len())
    };
    let mut out = header;
    if let Some(state) = vma_state {
        out.push_str(&format!("\n{}", vma_diff_summary(state)));
        for row in vma_diff_rows(state) {
            out.push_str(&format!("\n{row}"));
        }
    }
    if let Some(rollup) = &maps.rollup {
        if let Some(summary) = memory_rollup_summary(rollup) {
            out.push_str(&format!("\n{}", t("proc_insights.memory_rollup")));
            out.push_str(&format!("\n{summary}"));
        }
        if let Some(summary) = writeback_pressure_summary(rollup) {
            out.push_str(&format!("\n{}", t("proc_insights.writeback_pressure")));
            out.push_str(&format!("\n{summary}"));
        }
    }
    if let Some(summary) = code_injection_summary(&maps.regions) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(summary) = allocator_inference_summary(&maps.regions) {
        out.push_str(&format!("\n{summary}"));
    }
    if let Some(probe) = &maps.string_probe {
        out.push_str(&format!("\n{}", one_line(&memory_probe_summary(probe))));
        for row in memory_probe_rows(probe) {
            out.push_str(&format!("\n{}", one_line(&row)));
        }
    }
    for region in &maps.regions[rows.range()] {
        let perms = format!(
            "{}{}{}{}",
            if region.readable { "r" } else { "-" },
            if region.writable { "w" } else { "-" },
            if region.executable { "x" } else { "-" },
            if region.shared { "s" } else { "p" },
        );
        let path = region
            .pathname
            .as_deref()
            .map_or_else(missing_value, |path| path.to_owned());
        out.push_str(&format!(
            "\n{} {perms} {}",
            one_line(&path),
            region.size_bytes()
        ));
    }
    out
}

pub(in crate::bridge::properties) fn environment_facet_text(
    environment: &taskforest_core::core::process_telemetry::ProcessEnvironment,
    rows: RowPage,
) -> String {
    let title = t("prop.environment");
    if !is_healthy(environment.state.status) {
        return format!("{title}: {}", status_label(environment.state.status));
    }
    if environment.entries.is_empty() {
        return format!("{title}: {}", t("proc_insights.no_environment"));
    }
    let header = if environment.truncated_count > 0 {
        format!(
            "{title} · {} · +{}",
            environment.entries.len(),
            environment.truncated_count,
        )
    } else {
        format!("{title} · {}", environment.entries.len())
    };
    let mut out = header;
    for entry in &environment.entries[rows.range()] {
        out.push_str(&format!(
            "\n{} {}",
            one_line(&entry.key),
            one_line(&render_environment_value(&entry.key, &entry.value)),
        ));
    }
    out
}
