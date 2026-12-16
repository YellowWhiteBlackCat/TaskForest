//! The larger Properties facet tables, restricted to the owner's requested row page.

use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionTransport, ProcessConnection, ProcessThreadInfo,
    ThreadWaitKind,
};
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::i18n::{self, t};
use taskmanager_application::process_details_vm::render_environment_value;
use taskmanager_application::project_process_resources;
use taskmanager_shell::presentation::{
    format_open_file_row, format_open_files_saturation, missing_value,
    network_connection_counters_summary, off_cpu_blocking_summary, zombie_thread_summary,
};
use zhuge_ui_core::row_page::RowPage;

use super::{is_healthy, metric, status_label};
use crate::text::one_line;

/// `format_connection` parity: transport/family spelling, loopback
/// scope, and the finite non-negative RTT suffix.
fn format_connection(connection: &ProcessConnection) -> String {
    let transport = match (&connection.transport, &connection.family) {
        (ConnectionTransport::Tcp, ConnectionAddressFamily::Ipv6) => "TCP6".to_string(),
        (ConnectionTransport::Udp, ConnectionAddressFamily::Ipv6) => "UDP6".to_string(),
        _ => connection.transport.to_string(),
    };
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
    line
}

pub(in crate::bridge::properties) fn threads_facet_text(
    threads: &taskforest_core::core::process_telemetry::ProcessThreads,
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
    out.push_str(&format!(
        "\n{}  {}  {}  {}  {}  {}",
        t("proc_insights.thread_id_fallback"),
        t("common.name"),
        t("proc_insights.thread_state_fallback"),
        t("proc_insights.thread_cpu_time"),
        t("proc_insights.thread_wait"),
        t("proc_insights.thread_cpu_percent"),
    ));
    for thread in &threads.threads[rows.range()] {
        out.push_str(&format!("\n{}", one_line(&format_thread(thread))));
    }
    out
}

pub(in crate::bridge::properties) fn open_files_facet_text(
    snapshot: &taskforest_core::core::process_telemetry::ProcessOpenFiles,
    resources: Option<&taskforest_core::core::process_telemetry::ProcessResourceSnapshot>,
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
