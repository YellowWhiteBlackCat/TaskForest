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

use taskforest_contract::SubmissionErrorKind;
use taskforest_core::config::Config;
use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::core::percent::{percent_text, precise_percent_text};
use taskforest_core::core::process::{FrozenProcessIdentity, ProcessItem};
use taskforest_core::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionTransport, LimitValue, ProcessConnection,
    ProcessGpuEngineUsage, ProcessThreadInfo, ThreadWaitKind,
};
use taskforest_core::core::time::LocalTimeRulesObservation;
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::i18n;
use taskmanager_application::i18n::t;
use taskmanager_application::process_details_vm::{
    DetailValue, ProcessDetailsField, detail_value, process_details_rows_with_local_time,
    render_environment_value,
};
use taskmanager_application::{
    ProcessInsightFacet, ProcessInsightFacetState, ProcessInsightUnavailable,
    ProjectedProcessInsights, project_process_resources,
};
use taskmanager_shell::presentation::{
    capabilities_summary, format_engine_cycles, format_engine_time, format_open_file_row,
    format_open_files_saturation, missing_value, namespaces_summary,
    network_connection_counters_summary, process_insight_facet_label, sandbox_details_summary,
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

/// One insight facet's row budget, mirroring the GPUI cards'
/// `MAX_INSIGHT_CARD_ROWS` widget-materialization cap: the collected
/// data stays complete, only the painted rows are bounded, and the
/// hidden remainder is reported through the explicit count suffix.
const MAX_FACET_ROWS: usize = 200;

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
            out.push_str(&format!("\n{}: {ready}/7", t("prop.insights")));
        }
        Some(out)
    })
}

/// Whether a facet collection state is the GPUI cards' healthy state.
/// Mirrors the cards' `status != Healthy` early-return: a stale or
/// denied collection renders its typed status label, never its rows.
fn is_healthy(status: DeviceStatus) -> bool {
    status == DeviceStatus::Healthy
}

/// The GPUI `status_label` mapping (healthy/stale/denied/missing/
/// unsupported) over owner locale keys.
fn status_label(status: DeviceStatus) -> &'static str {
    t(match status {
        DeviceStatus::Healthy => "proc_insights.healthy",
        DeviceStatus::Stale => "proc_insights.stale",
        DeviceStatus::PermissionDenied => "proc_insights.permission_denied",
        DeviceStatus::MissingTool => "proc_insights.provider_unavailable",
        DeviceStatus::Unsupported => "proc_insights.unsupported",
    })
}

/// The GPUI `error_label` mapping for a typed unavailable reason:
/// submission kinds and provider failures fold to the same card copy
/// the reference facet panel paints.
fn unavailable_label(reason: &ProcessInsightUnavailable) -> &'static str {
    match reason {
        ProcessInsightUnavailable::Submission(kind) => match kind {
            SubmissionErrorKind::UnsupportedCapability => t("proc_insights.unsupported"),
            SubmissionErrorKind::RuntimeStopped => t("proc_insights.worker_disconnected"),
            SubmissionErrorKind::Busy | SubmissionErrorKind::InvalidRequest => {
                t("proc_insights.provider_unavailable")
            }
        },
        ProcessInsightUnavailable::Provider(failure) => match failure {
            taskforest_core::core::FailureKind::PermissionDenied
            | taskforest_core::core::FailureKind::RequiresEscalation => {
                t("proc_insights.permission_denied")
            }
            taskforest_core::core::FailureKind::Unsupported => t("proc_insights.unsupported"),
            taskforest_core::core::FailureKind::MissingDependency => {
                t("proc_insights.provider_unavailable")
            }
            _ => t("proc_insights.stale"),
        },
    }
}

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
    format!(
        "{transport} [{} · {scope}]  {} → {}{rtt}",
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

/// The GPUI `format_limit` fold over an injected value formatter.
fn format_limit(
    value: LimitValue,
    unlimited: &str,
    format_value: impl FnOnce(u64) -> String,
) -> String {
    match value {
        LimitValue::Unlimited => unlimited.to_string(),
        LimitValue::Value(value) => format_value(value),
    }
}

/// The GPUI `format_pair` fold: `current / maximum` with the shared
/// unknown dash for either missing side.
fn format_pair(current: Option<String>, maximum: Option<String>, unknown: &str) -> String {
    match (current, maximum) {
        (Some(current), Some(maximum)) => format!("{current} / {maximum}"),
        (Some(current), None) => format!("{current} / {unknown}"),
        (None, Some(maximum)) => format!("{unknown} / {maximum}"),
        (None, None) => unknown.to_string(),
    }
}

/// Join a metric row the way the GPUI cards spell it.
fn metric(label: &str, value: impl Into<String>) -> String {
    format!("{label}: {}", value.into())
}

fn more_rows_suffix(hidden: usize) -> String {
    if hidden == 0 {
        String::new()
    } else {
        format!(" … {hidden} more")
    }
}

fn network_facet_text(
    snapshot: &taskforest_core::core::process_telemetry::ProcessNetworkSnapshot,
    prefs: UnitPreferences,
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
        for connection in snapshot.connections.iter().take(MAX_FACET_ROWS) {
            out.push_str(&format!("\n{}", format_connection(connection)));
        }
        out.push_str(&more_rows_suffix(
            snapshot.connections.len().saturating_sub(MAX_FACET_ROWS),
        ));
    }
    out
}

fn gpu_facet_text(
    snapshot: &taskforest_core::core::process_telemetry::ProcessGpuSnapshot,
    prefs: UnitPreferences,
) -> String {
    let title = t("common.gpu");
    let format_bytes = |bytes: u64| prefs.format_quantity(bytes, QuantityFamily::Memory, false);
    let mut out = String::new();
    if snapshot.devices.is_empty() {
        let message = if is_healthy(snapshot.state.status) {
            t("proc_insights.no_gpu")
        } else {
            status_label(snapshot.state.status)
        };
        out.push_str(&format!("{title}: {message}"));
    } else {
        for device in &snapshot.devices {
            out.push_str(&format!(
                "\n{} {}",
                device.device_id,
                metric(
                    t("proc_insights.gpu_usage"),
                    device
                        .utilization_pct
                        .map(percent_text)
                        .unwrap_or_else(|| t("proc_insights.unknown").to_string()),
                )
            ));
            out.push_str(&format!(
                " {}",
                metric(
                    t("proc_insights.vram"),
                    device
                        .memory_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| t("proc_insights.unknown").to_string()),
                )
            ));
        }
        out = out.trim_start_matches('\n').to_owned();
    }
    if is_healthy(snapshot.engines.state.status) {
        if snapshot.engines.engines.is_empty() {
            out.push_str(&format!(
                "\n{}: {}",
                t("proc_insights.gpu_engines"),
                t("proc_insights.no_gpu_engines")
            ));
        } else {
            out.push_str(&format!(
                "\n{} · {}",
                t("proc_insights.gpu_engines"),
                snapshot.engines.engines.len()
            ));
            for engine in &snapshot.engines.engines {
                out.push_str(&format!("\n{}", format_engine_line(engine)));
            }
        }
    } else {
        out.push_str(&format!(
            "\n{}: {}",
            t("proc_insights.gpu_engines"),
            status_label(snapshot.engines.state.status)
        ));
    }
    out
}

fn format_engine_line(engine: &ProcessGpuEngineUsage) -> String {
    let unknown = t("proc_insights.unknown");
    let rate = engine
        .usage_pct
        .current_value()
        .copied()
        .map(percent_text)
        .unwrap_or_else(|| unknown.to_string());
    let cumulative = engine
        .engine_time_ns
        .current_value()
        .map(|value| format_engine_time(*value))
        .or_else(|| {
            engine
                .engine_cycles
                .current_value()
                .map(|value| format_engine_cycles(*value))
        })
        .unwrap_or_else(|| unknown.to_string());
    format!("{}  {rate}  {cumulative}", engine.name)
}

fn resources_facet_text(
    snapshot: &taskforest_core::core::process_telemetry::ProcessResourceSnapshot,
    prefs: UnitPreferences,
) -> String {
    let projected = project_process_resources(snapshot);
    let unknown = t("proc_insights.unknown");
    let unlimited = t("proc_insights.unlimited");
    let format_bytes = |bytes: u64| prefs.format_quantity(bytes, QuantityFamily::Memory, false);
    let memory = format_pair(
        projected.memory_usage_bytes.map(&format_bytes),
        projected
            .memory_limit
            .map(|value| format_limit(value, unlimited, format_bytes)),
        unknown,
    );
    let memory = projected
        .memory_usage_percent()
        .map_or(memory.clone(), |percent| {
            format!("{memory} ({})", percent_text(percent))
        });
    let cpu = match (
        projected.cpu_time_quota_micros,
        projected.cpu_time_period_micros,
    ) {
        (Some(LimitValue::Unlimited), _) => unlimited.to_string(),
        (Some(LimitValue::Value(quota)), Some(period)) if period > 0 => {
            percent_text(quota as f64 / period as f64 * 100.0)
        }
        _ => unknown.to_string(),
    };
    let pids = format_pair(
        projected.process_count.map(|value| value.to_string()),
        projected
            .process_limit
            .map(|value| format_limit(value, unlimited, |value| value.to_string())),
        unknown,
    );
    let pids = projected
        .process_usage_percent()
        .map_or(pids.clone(), |percent| {
            format!("{pids} ({})", percent_text(percent))
        });
    let resource_group = projected
        .resource_group
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| unknown.to_string());
    let title = t("proc_insights.resource_limits");
    format!(
        "{title}: {}\n{}\n{}\n{}",
        metric(t("common.memory"), memory),
        metric(t("proc_insights.cpu_quota"), cpu),
        metric(t("proc_insights.pids"), pids),
        metric(t("proc_insights.resource_group"), resource_group),
    )
}

fn isolation_label(kind: &taskforest_core::core::process_telemetry::IsolationKind) -> String {
    use taskforest_core::core::process_telemetry::IsolationKind;
    match kind {
        IsolationKind::Docker => "Docker".to_owned(),
        IsolationKind::Podman => "Podman".to_owned(),
        IsolationKind::Kubernetes => "Kubernetes".to_owned(),
        IsolationKind::Lxc => "LXC".to_owned(),
        IsolationKind::SystemdNspawn => "systemd-nspawn".to_owned(),
        IsolationKind::Flatpak => "Flatpak".to_owned(),
        IsolationKind::Snap => "Snap".to_owned(),
        IsolationKind::Wsl => "WSL".to_owned(),
        IsolationKind::OtherContainer => "Container".to_owned(),
    }
}

fn isolation_facet_text(
    isolation: &taskforest_core::core::process_telemetry::ProcessIsolation,
) -> String {
    let unknown = t("proc_insights.unknown");
    let yes = t("common.yes");
    let no = t("common.no");
    let identity = isolation
        .kind
        .as_ref()
        .map(isolation_label)
        .unwrap_or_else(|| t("proc_insights.host_process").to_string());
    let sandboxed = match isolation.sandboxed {
        Some(true) => yes,
        Some(false) => no,
        None => unknown,
    };
    let mut out = format!(
        "{}\n{}",
        metric(t("proc_insights.isolation"), &identity),
        metric(t("proc_insights.sandboxed"), sandboxed),
    );
    if let Some(container_id) = &isolation.container_id {
        out.push_str(&format!(
            "\n{}",
            metric(t("proc_insights.container_id"), container_id.clone())
        ));
    }
    let opt = |value: Option<String>| value.unwrap_or_else(|| unknown.to_string());
    let yes_no = |value: Option<bool>| match value {
        Some(true) => yes.to_string(),
        Some(false) => no.to_string(),
        None => unknown.to_string(),
    };
    out.push_str(&format!(
        "\n{}",
        metric(
            t("proc_insights.security_profile"),
            opt(isolation.security_profile.clone()),
        )
    ));
    out.push_str(&format!(
        "\n{}",
        metric(
            t("proc_insights.seccomp"),
            opt(isolation.seccomp_mode.map(|mode| mode.to_string())),
        )
    ));
    out.push_str(&format!(
        "\n{}",
        metric(
            t("proc_insights.no_new_privs"),
            yes_no(isolation.no_new_privs)
        )
    ));
    out.push_str(&format!(
        "\n{}",
        metric(
            t("proc_insights.ptrace_scope"),
            opt(isolation.yama_ptrace_scope.map(|scope| scope.to_string())),
        )
    ));
    out.push_str(&format!(
        "\n{}",
        metric(
            t("proc_insights.capabilities"),
            opt(isolation.capabilities.as_ref().map(capabilities_summary)),
        )
    ));
    out.push_str(&format!(
        "\n{}",
        metric(
            t("proc_insights.namespaces"),
            opt(isolation.namespaces.as_ref().map(namespaces_summary)),
        )
    ));
    if let Some(details) = sandbox_details_summary(isolation) {
        out.push_str(&format!(
            "\n{}",
            metric(t("proc_insights.sandbox_details"), details)
        ));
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
    line
}

fn threads_facet_text(
    threads: &taskforest_core::core::process_telemetry::ProcessThreads,
) -> String {
    let title = t("proc_insights.threads");
    if !is_healthy(threads.state.status) {
        return format!("{title}: {}", status_label(threads.state.status));
    }
    if threads.threads.is_empty() {
        return format!("{title}: {}", t("proc_insights.no_threads"));
    }
    let mut out = format!("{title} · {}", threads.threads.len());
    out.push_str(&format!(
        "\n{}  {}  {}  {}  {}  {}",
        t("proc_insights.thread_id_fallback"),
        t("common.name"),
        t("proc_insights.thread_state_fallback"),
        t("proc_insights.thread_cpu_time"),
        t("proc_insights.thread_wait"),
        t("proc_insights.thread_cpu_percent"),
    ));
    for thread in threads.threads.iter().take(MAX_FACET_ROWS) {
        out.push_str(&format!("\n{}", format_thread(thread)));
    }
    out.push_str(&more_rows_suffix(
        threads.threads.len().saturating_sub(MAX_FACET_ROWS),
    ));
    out
}

fn open_files_facet_text(
    snapshot: &taskforest_core::core::process_telemetry::ProcessOpenFiles,
    resources: Option<&taskforest_core::core::process_telemetry::ProcessResourceSnapshot>,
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
    for entry in snapshot.entries.iter().take(MAX_FACET_ROWS) {
        out.push_str(&format!(
            "\n{}",
            format_open_file_row(entry, t("proc_insights.unreadable"))
        ));
    }
    out.push_str(&more_rows_suffix(
        snapshot.entries.len().saturating_sub(MAX_FACET_ROWS),
    ));
    out
}

fn environment_facet_text(
    environment: &taskforest_core::core::process_telemetry::ProcessEnvironment,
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
    for entry in environment.entries.iter().take(MAX_FACET_ROWS) {
        out.push_str(&format!(
            "\n{} {}",
            entry.key,
            render_environment_value(&entry.key, &entry.value),
        ));
    }
    out.push_str(&more_rows_suffix(
        environment.entries.len().saturating_sub(MAX_FACET_ROWS),
    ));
    out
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
            // The GPUI cards own their titles (e.g. the throughput card
            // is titled by its metric, not by the facet name), so the
            // facet's own text becomes the block verbatim — no second
            // `Label:` prefix is prepended here.
            (summarize(snapshot), true)
        }
        ProcessInsightFacetState::Pending => (format!("{label}: —"), false),
        ProcessInsightFacetState::Unavailable(kind) => {
            (format!("{label}: {}", unavailable_label(kind)), false)
        }
    }
}
