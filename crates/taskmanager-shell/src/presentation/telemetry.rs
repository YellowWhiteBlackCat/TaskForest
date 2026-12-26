//! Shared presentation folds for pressure, load, kernel/service diagnostics,
//! network counters, process isolation, and system health.

use taskforest_core::SystemHealthScore;
use taskforest_core::core::hardware::HardwareInfo;
use taskforest_core::core::metrics::{
    ListeningSocket, PressureWindow, ResourcePressure, SystemLoadAverage, SystemPressureSnapshot,
    SystemSnapshot,
};
use taskforest_core::core::process::detect_process_anomalies;
use taskforest_core::core::process_telemetry::NetworkConnectionCounters;
use taskforest_core::core::process_telemetry::{
    CompilerHardeningAudit, LinuxNamespaceAudit, MountNamespaceRoot, MountRootEntry,
    NamespaceAuditStatus, PrivilegeAnomalyKind, ProcessCapabilities, ProcessConnection,
    ProcessIsolation, RelroProtection,
};
use taskforest_core::core::services::{ServiceDiagnostics, ServiceFailureCause};
use taskmanager_application::i18n;

use super::{MISSING_VALUE, service_exit};
use taskforest_core::ProcessItem;
use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::process_telemetry::CapabilityRiskLevel;
use taskmanager_application::process_details_vm::command_identity_comparison;

/// Compact shared process-anomaly banner. It is intentionally a triage hint:
/// the typed core heuristic owns the evidence and the renderer only localizes
/// the kind and identifies a process when the rule can do so.
#[must_use]
pub fn process_anomaly_summary(processes: Option<&[ProcessItem]>) -> Option<String> {
    let anomalies = detect_process_anomalies(processes?);
    if anomalies.is_empty() {
        return None;
    }
    let labels = anomalies
        .iter()
        .take(3)
        .map(|anomaly| {
            let label = i18n::t(anomaly.kind.i18n_key());
            anomaly
                .pid
                .map_or_else(|| label.to_owned(), |pid| format!("{label} PID{pid}"))
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let suffix = if anomalies.len() > 3 {
        format!(" · +{}", anomalies.len() - 3)
    } else {
        String::new()
    };
    Some(format!(
        "{}: {labels}{suffix}",
        i18n::t("proc.anomaly_summary")
    ))
}

/// Format host TCP open/retransmit counters that accompany a process socket
/// snapshot. The explicit `host` wording prevents aggregate kernel counters
/// from being misread as per-PID accounting.
#[must_use]
pub fn network_connection_counters_summary(counters: &NetworkConnectionCounters) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(value) = counters.active_opens {
        parts.push(format!("{} {value}", i18n::t("net.active_opens")));
    }
    if let Some(value) = counters.passive_opens {
        parts.push(format!("{} {value}", i18n::t("net.passive_opens")));
    }
    if let Some(value) = counters.retransmitted_segments {
        parts.push(format!("{} {value}", i18n::t("net.retransmits")));
    }
    (!parts.is_empty()).then(|| format!("{}: {}", i18n::t("net.host_tcp"), parts.join(" · ")))
}

/// Render the inferred application-layer protocols across a process's
/// connections, using only unambiguous destination-port mappings. Returns
/// `None` when no connection matched a known protocol.
#[must_use]
pub fn application_protocol_summary(connections: &[ProcessConnection]) -> Option<String> {
    let counts = taskforest_core::application_protocol_census(connections);
    if counts.is_empty() {
        return None;
    }
    let parts = counts
        .iter()
        .map(|item| format!("{} {}", item.protocol.label(), item.connections))
        .collect::<Vec<_>>()
        .join(" · ");
    Some(format!(
        "{}: {parts}",
        i18n::t("proc_insights.protocol_inference")
    ))
}

/// Summarize half-closed (`CLOSE_WAIT`) connection leaks and listening
/// sockets with no attributed owner process. Returns `None` when the audit
/// finds neither, so a clean snapshot raises no warning line.
#[must_use]
pub fn orphan_socket_leak_summary(
    connections: &[ProcessConnection],
    listening: &[ListeningSocket],
) -> Option<String> {
    let audit = taskforest_core::core::metrics::orphan_socket_leak_audit(connections, listening);
    if audit.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    if audit.half_closed_connections > 0 {
        parts.push(format!(
            "{} {}",
            audit.half_closed_connections,
            i18n::t("proc_insights.half_closed")
        ));
    }
    if !audit.orphan_listeners.is_empty() {
        let label = if audit.orphan_listeners.len() == 1 {
            i18n::t("proc_insights.orphan_listener")
        } else {
            i18n::t("proc_insights.orphan_listeners")
        };
        let endpoints = audit
            .orphan_listeners
            .iter()
            .map(|socket| format!("{} {}", socket.transport, socket.local))
            .collect::<Vec<_>>()
            .join(", ");
        parts.push(format!(
            "{} {} ({endpoints})",
            audit.orphan_listeners.len(),
            label
        ));
    }
    Some(format!(
        "{}: {}",
        i18n::t("proc_insights.socket_leak_audit"),
        parts.join(" · ")
    ))
}

/// Summarize the bounded native kernel-error capture. `None` remains an
/// unavailable source, while `Some(empty)` is an observed clean window.
#[must_use]
pub fn kernel_error_summary(hardware: &HardwareInfo) -> Option<String> {
    let errors = hardware.kernel_errors.as_ref()?;
    if errors.is_empty() {
        return Some(i18n::t("system.kernel_errors_none").to_owned());
    }
    let preview = errors
        .iter()
        .take(2)
        .map(|error| format!("[{}] {}", error.priority.number(), error.message))
        .collect::<Vec<_>>()
        .join(" · ");
    let suffix = if errors.len() > 2 {
        format!(" · +{}", errors.len() - 2)
    } else {
        String::new()
    };
    Some(format!(
        "{}: {preview}{suffix}",
        i18n::t("system.kernel_errors")
    ))
}

pub fn missing_value() -> String {
    MISSING_VALUE.to_owned()
}

/// Format one PSI moving-average window using the three kernel time horizons.
///
/// The values are already percentages from the typed provider observation;
/// this helper only joins them so every frontend presents the same 10s/60s/5m
/// evidence and never silently drops the longer-term signal.
#[must_use]
pub fn pressure_window_summary(window: &PressureWindow) -> String {
    format!(
        "10s {} · 60s {} · 5m {}",
        precise_percent_text(window.avg10),
        precise_percent_text(window.avg60),
        precise_percent_text(window.avg300)
    )
}

/// Dense-rail PSI summary. It retains all three horizons while removing the
/// leading zero from sub-percent values, keeping the complete value inside a
/// narrow label/value row instead of right-truncating the first horizon.
#[must_use]
pub fn pressure_window_compact_summary(window: &PressureWindow) -> String {
    let compact = |value: f32| compact_pressure_percent(value);
    format!(
        "10s {} · 60s {} · 5m {}",
        compact(window.avg10),
        compact(window.avg60),
        compact(window.avg300),
    )
}

/// Compact pressure values for a fixed label/value rail. The horizon order is
/// the same as [`pressure_window_summary`] (10s, 60s, 5m), but the labels are
/// omitted because the surrounding row already identifies the metric and this
/// keeps the beginning of the value from being clipped by right alignment.
#[must_use]
pub fn pressure_window_values_compact_summary(window: &PressureWindow) -> String {
    let compact = |value: f32| compact_pressure_percent(value);
    format!(
        "{} · {} · {}",
        compact(window.avg10),
        compact(window.avg60),
        compact(window.avg300),
    )
}

/// The dense-rail pressure spelling: the owner's precise percent with the
/// leading zero dropped (`0.5%` reads `.5%`), so three horizons fit a narrow
/// label/value row without right-truncating the first one.
fn compact_pressure_percent(value: f32) -> String {
    let text = precise_percent_text(value);
    text.strip_prefix("0.")
        .map_or(text.clone(), |tail| format!(".{tail}"))
}

/// Format PSI `some` and optional `full` windows without collapsing a missing
/// full observation into a successful zero. `full` is the severe all-tasks
/// stalled signal and is included only when the provider actually exposes it.
#[must_use]
pub fn pressure_summary(pressure: &ResourcePressure) -> String {
    let some = format!("some {}", pressure_window_summary(&pressure.some));
    pressure.full.as_ref().map_or(some.clone(), |full| {
        format!("{some} · full {}", pressure_window_summary(full))
    })
}

/// Format the load triple using the logical-processor-normalized values. The
/// raw values remain available in the typed fact and export; the compact UI
/// value is the portable quantity that can be compared across host sizes.
#[must_use]
pub fn load_average_summary(load: &SystemLoadAverage) -> String {
    format!(
        "{} {}",
        i18n::t("system.load_normalized"),
        load_average_values_summary(load),
    )
}

/// The normalized load values without the repeated row label. This is used
/// when a label/value component already owns the `Load` label.
#[must_use]
pub fn load_average_values_summary(load: &SystemLoadAverage) -> String {
    format!(
        "1m {:.2}× · 5m {:.2}× · 15m {:.2}×",
        load.normalized_one_minute, load.normalized_five_minutes, load.normalized_fifteen_minutes,
    )
}

/// Label-free load values for a fixed-width key/value row. The horizon order
/// remains 1m, 5m, 15m; omitting repeated labels keeps the row label visible
/// and prevents a right-aligned value from losing its first horizon.
#[must_use]
pub fn load_average_values_compact_summary(load: &SystemLoadAverage) -> String {
    format!(
        "{:.2}× · {:.2}× · {:.2}×",
        load.normalized_one_minute, load.normalized_five_minutes, load.normalized_fifteen_minutes,
    )
}

/// Explain the denominator behind a normalized load value. The physical-core
/// count is preferred when the native host provider proved it; otherwise the
/// wording names the logical fallback explicitly.
#[must_use]
pub fn load_average_basis_summary(load: &SystemLoadAverage) -> String {
    match load.physical_cores {
        Some(cores) => format!("{} {cores}", i18n::t("system.load_basis_physical")),
        None => format!(
            "{} {}",
            i18n::t("system.load_basis_logical"),
            load.logical_processors
        ),
    }
}

/// Ordered service diagnostic rows shared by all four service-detail surfaces.
/// The provider may expose only a subset of these facts; absent properties are
/// omitted, while a confirmed negative boolean remains a real value.
#[must_use]
pub fn service_diagnostics_rows(diagnostics: &ServiceDiagnostics) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if let Some(state) = diagnostics.unit_file_state.as_deref() {
        rows.push((i18n::t("svc.unit_file_state").to_owned(), state.to_owned()));
    }
    if !diagnostics.drop_in_paths.is_empty() {
        rows.push((
            i18n::t("svc.drop_in_paths").to_owned(),
            diagnostics.drop_in_paths.join(" "),
        ));
    }
    if let Some(result) = diagnostics.result.as_deref() {
        rows.push((i18n::t("svc.result").to_owned(), result.to_owned()));
    }
    if let Some(status) = diagnostics.exec_main_status {
        let value = service_exit::exit_status_text(status);
        rows.push((i18n::t("svc.exit_status").to_owned(), value));
    }
    if let Some(oom) = diagnostics.oom_killed {
        rows.push((
            i18n::t("svc.oom_killed").to_owned(),
            i18n::t(if oom { "common.yes" } else { "common.no" }).to_owned(),
        ));
    }
    if let Some(hit) = diagnostics.start_limit_hit {
        rows.push((
            i18n::t("svc.start_limit_hit").to_owned(),
            i18n::t(if hit { "common.yes" } else { "common.no" }).to_owned(),
        ));
    }
    if let Some(required) = diagnostics.daemon_reload_required {
        rows.push((
            i18n::t("svc.daemon_reload_required").to_owned(),
            i18n::t(if required { "common.yes" } else { "common.no" }).to_owned(),
        ));
    }
    if let Some(next) = diagnostics.next_trigger_realtime.as_deref() {
        rows.push((i18n::t("svc.next_trigger").to_owned(), next.to_owned()));
    } else if let Some(next) = diagnostics.next_trigger_monotonic_usec {
        rows.push((i18n::t("svc.next_trigger").to_owned(), format!("{next} µs")));
    }
    if let Some(restarts) = diagnostics.restart_count {
        rows.push((i18n::t("svc.restarts").to_owned(), restarts.to_string()));
    }
    if let Some(burst) = diagnostics.start_limit_burst {
        let interval = diagnostics
            .start_limit_interval_usec
            .map_or_else(String::new, |value| format!(" / {value} µs"));
        rows.push((
            i18n::t("svc.start_limit").to_owned(),
            format!("{burst}{interval}"),
        ));
    }
    if let Some(timeout) = diagnostics.timeout_usec {
        rows.push((i18n::t("svc.timeout").to_owned(), format!("{timeout} µs")));
    }
    if let Some(user) = diagnostics.user.as_deref() {
        rows.push((i18n::t("svc.user").to_owned(), user.to_owned()));
    }
    if let Some(current) = diagnostics.memory_current_bytes {
        let max_str = diagnostics
            .memory_max_bytes
            .map_or_else(|| "∞".to_owned(), super::bytes);
        rows.push((
            i18n::t("svc.memory_limit").to_owned(),
            format!("{} / {max_str}", super::bytes(current)),
        ));
    }
    if !diagnostics.triggers.is_empty() {
        rows.push((
            i18n::t("svc.triggers").to_owned(),
            diagnostics.triggers.join(" "),
        ));
    }
    if !diagnostics.triggered_by.is_empty() {
        rows.push((
            i18n::t("svc.triggered_by").to_owned(),
            diagnostics.triggered_by.join(" "),
        ));
    }
    if let Some(cause) = diagnostics.failure_cause() {
        let value = match cause {
            ServiceFailureCause::OomKilled => i18n::t("svc.failure_oom").to_owned(),
            ServiceFailureCause::StartLimitHit => i18n::t("svc.failure_start_limit").to_owned(),
            ServiceFailureCause::Timeout => i18n::t("svc.failure_timeout").to_owned(),
            ServiceFailureCause::ExitCode(status) => service_exit::exit_status_text(status),
            ServiceFailureCause::Result(result) => result,
        };
        rows.push((i18n::t("svc.failure_cause").to_owned(), value));
    }
    rows
}

/// Render the shared process-capability risk summary. The input is already a
/// typed, identity-bound observation; this helper only folds its risk level
/// and bounded effective capability names so every frontend uses one order and
/// one truncation rule.
#[must_use]
pub fn capabilities_summary(capabilities: &ProcessCapabilities) -> String {
    let risk = i18n::t(match capabilities.risk_level() {
        CapabilityRiskLevel::Unknown => "proc_insights.capabilities_unknown",
        CapabilityRiskLevel::None => "proc_insights.capabilities_none",
        CapabilityRiskLevel::Elevated => "proc_insights.capabilities_elevated",
        CapabilityRiskLevel::Critical => "proc_insights.capabilities_critical",
    });
    let Some(effective) = capabilities.effective_capabilities() else {
        return risk.to_owned();
    };
    if effective.is_empty() {
        return risk.to_owned();
    }
    let shown = effective
        .iter()
        .take(4)
        .map(|capability| capability.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    if effective.len() > 4 {
        format!("{risk}: {shown} (+{})", effective.len() - 4)
    } else {
        format!("{risk}: {shown}")
    }
}

/// Render all namespace comparison rows in one deterministic summary. An
/// unavailable class stays visible as `—`; the summary never infers isolation
/// from a missing read.
#[must_use]
pub fn namespaces_summary(audit: &LinuxNamespaceAudit) -> String {
    let rows = audit
        .entries
        .iter()
        .map(|entry| {
            let state = match entry.status {
                NamespaceAuditStatus::Host { .. } => i18n::t("proc_insights.namespace_host"),
                NamespaceAuditStatus::Isolated { .. } => {
                    i18n::t("proc_insights.namespace_isolated")
                }
                NamespaceAuditStatus::Unavailable(_) => MISSING_VALUE,
            };
            format!("{} {state}", entry.kind.as_str())
        })
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return i18n::t("proc_insights.namespaces_unknown").to_owned();
    }
    format!(
        "{}: {} · {} {}",
        i18n::t("proc_insights.namespaces"),
        rows.join(" · "),
        audit.isolated_count(),
        i18n::t("proc_insights.namespace_isolated_count")
    )
}

/// Render the process's mount-namespace root boundary from typed procfs facts:
/// the `/proc/<pid>/root` target, the process root mount entry, the host PID 1
/// root mount entry, and the typed divergence verdict. Absent observations
/// render the shared missing-value marker; they never default to the host root.
#[must_use]
pub fn mount_root_summary(root: &MountNamespaceRoot) -> String {
    let entry = |mount: Option<&MountRootEntry>| match mount {
        Some(mount) => format!("{} {} ({})", mount.fs_type, mount.fs_root, mount.source),
        None => MISSING_VALUE.to_owned(),
    };
    let verdict = match root.diverges_from_host() {
        Some(true) => i18n::t("proc_insights.mount_diverges").to_owned(),
        Some(false) => i18n::t("proc_insights.mount_shared").to_owned(),
        None => format!(
            "{} {}",
            i18n::t("proc_insights.mount_shared"),
            MISSING_VALUE
        ),
    };
    format!(
        "{} {} · {} {} · {} {} · {verdict}",
        i18n::t("proc_insights.mount_root_path"),
        root.root_path.as_deref().unwrap_or(MISSING_VALUE),
        i18n::t("proc_insights.root_mount"),
        entry(root.root_mount.as_ref()),
        i18n::t("proc_insights.host_root_mount"),
        entry(root.host_root_mount.as_ref()),
    )
}

/// Render dangerous-capability privilege anomalies derived from the
/// effective and permitted masks: critical effective capabilities, plus
/// critical permitted capabilities the process can re-enable itself. Returns
/// `None` when no anomaly applies, so a clean process raises no line.
#[must_use]
pub fn privilege_anomaly_summary(capabilities: &ProcessCapabilities) -> Option<String> {
    let anomalies = taskforest_core::privilege_anomalies(capabilities);
    if anomalies.is_empty() {
        return None;
    }
    let parts = anomalies
        .iter()
        .map(|anomaly| {
            let kind = i18n::t(match anomaly.kind {
                PrivilegeAnomalyKind::CriticalEffective => "proc_insights.anomaly_effective",
                PrivilegeAnomalyKind::CriticalPermitted => "proc_insights.anomaly_permitted",
            });
            format!("{} ({kind})", anomaly.capability.as_str())
        })
        .collect::<Vec<_>>()
        .join(" · ");
    Some(parts)
}

/// Render the decoded ELF compiler hardening mitigations: position
/// independence, non-executable stack, RELRO coverage, and the stack canary.
/// Unproven facts render the shared unknown label rather than an assumed
/// absence.
#[must_use]
pub fn compiler_hardening_summary(hardening: &CompilerHardeningAudit) -> String {
    let unknown = i18n::t("proc_insights.unknown");
    let yes = i18n::t("common.yes");
    let no = i18n::t("common.no");
    let flag = |value: Option<bool>| match value {
        Some(true) => yes.to_owned(),
        Some(false) => no.to_owned(),
        None => unknown.to_owned(),
    };
    let relro = match hardening.relro {
        Some(RelroProtection::Full) => i18n::t("proc_insights.relro_full").to_owned(),
        Some(RelroProtection::Partial) => i18n::t("proc_insights.relro_partial").to_owned(),
        Some(RelroProtection::Absent) => i18n::t("proc_insights.relro_absent").to_owned(),
        None => unknown.to_owned(),
    };
    format!(
        "{} {} · {} {} · {} {} · {} {}",
        i18n::t("proc_insights.pie"),
        flag(hardening.pie),
        i18n::t("proc_insights.nx_stack"),
        flag(hardening.nx_stack),
        i18n::t("proc_insights.relro"),
        relro,
        i18n::t("proc_insights.stack_canary"),
        flag(hardening.stack_canary),
    )
}

/// Render the additional container hardening facts that do not belong to the
/// namespace inode table: UID-0 mapping, rootfs mode, Snap confinement and
/// declared sandbox permissions. Empty facts are omitted; an observed false or
/// zero remains visible because callers pass typed values directly.
#[must_use]
pub fn sandbox_details_summary(isolation: &ProcessIsolation) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(uid) = isolation.root_uid_host {
        parts.push(format!("{} {uid}", i18n::t("proc_insights.root_uid_host")));
    }
    if let Some(read_only) = isolation.rootfs_read_only {
        parts.push(format!(
            "{} {}",
            i18n::t("proc_insights.rootfs"),
            i18n::t(if read_only {
                "proc_insights.read_only"
            } else {
                "proc_insights.read_write"
            })
        ));
    }
    if let Some(subreaper) = isolation.child_subreaper {
        parts.push(format!(
            "{} {}",
            i18n::t("proc_insights.child_subreaper"),
            i18n::t(if subreaper {
                "common.enabled"
            } else {
                "common.disabled"
            })
        ));
    }
    if let Some(confinement) = isolation.sandbox_confinement.as_deref() {
        parts.push(format!(
            "{} {confinement}",
            i18n::t("proc_insights.confinement")
        ));
    }
    if !isolation.sandbox_permissions.is_empty() {
        parts.push(format!(
            "{} {}",
            i18n::t("proc_insights.permissions"),
            isolation.sandbox_permissions.join(", ")
        ));
    }
    if isolation.has_privilege_escape_risk() {
        parts.push(i18n::t("proc_insights.privilege_escape_risk").to_owned());
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Calculate the system score from the same immutable snapshot every
/// frontend paints. This is a presentation join only; the score rules remain
/// pure and owned by core.
#[must_use]
pub fn health_score_for_snapshot(snapshot: &SystemSnapshot) -> Option<SystemHealthScore> {
    snapshot.health_score()
}

/// Render the score and a bounded deduction bill for dense status surfaces.
#[must_use]
pub fn health_score_summary(score: &SystemHealthScore) -> String {
    let grade = format!(
        "{}: {}",
        i18n::t("system.saturation_grade"),
        i18n::t(score.saturation_grade().i18n_key())
    );
    if score.deductions.is_empty() {
        return format!(
            "{}: {}/100 · {grade}",
            i18n::t("system.health_score"),
            score.score
        );
    }
    let deductions = score
        .deductions
        .iter()
        .take(3)
        .map(|deduction| format!("-{} {}", deduction.points, deduction.evidence))
        .collect::<Vec<_>>()
        .join(" · ");
    let suffix = if score.deductions.len() > 3 {
        format!(" · +{}", score.deductions.len() - 3)
    } else {
        String::new()
    };
    format!(
        "{}: {}/100 · {grade} · {}{}",
        i18n::t("system.health_score"),
        score.score,
        deductions,
        suffix
    )
}

/// USE-methodology bottleneck attribution over the shared PSI
/// snapshot: the resource whose `some` stall average (10s window) is
/// highest names the bottleneck. Ties break in cpu → memory → io
/// order. Returns `None` when no resource pressure is observed — a
/// missing attribution is never fabricated as a zero bottleneck.
#[must_use]
pub fn use_bottleneck_summary(pressure: &SystemPressureSnapshot) -> Option<String> {
    let candidates = [
        (
            "common.cpu",
            pressure.cpu.current_value().map(|p| p.some.avg10),
        ),
        (
            "common.memory",
            pressure.memory.current_value().map(|p| p.some.avg10),
        ),
        (
            "dashboard.disk_io",
            pressure.io.current_value().map(|p| p.some.avg10),
        ),
    ];
    let (label_key, value) = candidates
        .into_iter()
        .filter_map(|(key, value)| value.map(|value| (key, value)))
        .max_by(|left, right| {
            left.1
                .partial_cmp(&right.1)
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
    Some(format!(
        "{} {}",
        i18n::t(label_key),
        precise_percent_text(value)
    ))
}

/// Render the process executable/`argv[0]` mismatch warning using the shared
/// application comparison. It is intentionally an optional line: no warning
/// is emitted unless both physical path and command line were observed.
#[must_use]
pub fn command_identity_summary(item: &ProcessItem) -> Option<String> {
    let comparison = command_identity_comparison(item)?;
    Some(format!(
        "{}: {} ≠ {}",
        i18n::t("proc_insights.command_identity"),
        comparison.executable_name,
        comparison.argv0
    ))
}
