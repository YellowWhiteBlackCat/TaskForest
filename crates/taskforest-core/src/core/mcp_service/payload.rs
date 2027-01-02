//! Bounded, typed read-only observation payloads returned by MCP tools
//! (OPS-0910).
//!
//! Every scalar is optional: a value the provider could not observe stays
//! `None` instead of becoming zero, and a completely unavailable observation
//! travels as [`McpProviderOutcome::Unavailable`] with a typed evidence state
//! and reason. Payloads are redacted and row-bounded before serialization;
//! non-finite floats are dropped rather than serialized as `null` numbers.

use serde::{Deserialize, Serialize};

use super::redaction::{MAX_MCP_FIELD_CHARS, McpRedactionPolicy};
use super::tools::McpTool;
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;

/// Maximum rows retained in any list payload before truncation.
pub const MAX_MCP_RESULT_ROWS: usize = 128;
/// Maximum history points retained in one history payload.
pub const MAX_MCP_HISTORY_POINTS: usize = 256;

/// Typed reason an observation is unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpUnavailableReason {
    NoObservation,
    ProcessNotFound,
    PermissionRequired,
    PlatformUnsupported,
    ExternalProviderBlocked,
    HistoryUnavailable,
    RuleStoreUnavailable,
}

impl McpUnavailableReason {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::NoObservation => "no_observation",
            Self::ProcessNotFound => "process_not_found",
            Self::PermissionRequired => "permission_required",
            Self::PlatformUnsupported => "platform_unsupported",
            Self::ExternalProviderBlocked => "external_provider_blocked",
            Self::HistoryUnavailable => "history_unavailable",
            Self::RuleStoreUnavailable => "rule_store_unavailable",
        }
    }
}

/// Typed provider result: an observed payload or a typed unavailable state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum McpProviderOutcome {
    Observed {
        payload: ToolPayload,
    },
    Unavailable {
        state: DiagnosticEvidenceState,
        reason: McpUnavailableReason,
    },
}

/// Read-only snapshot summary; absent scalars stay `None`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SnapshotPayload {
    pub captured_at_ms: Option<u64>,
    pub cpu_usage_pct: Option<f64>,
    pub memory_used_bytes: Option<u64>,
    pub memory_total_bytes: Option<u64>,
    pub process_count: Option<u32>,
    pub load_average_1m: Option<f64>,
    pub host_label: Option<String>,
    pub note: Option<String>,
}

/// One redacted process row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcessRow {
    pub pid: u32,
    pub start_token: Option<u64>,
    pub name: String,
    pub executable: Option<String>,
    pub command_line: Option<String>,
    pub owner: Option<String>,
    pub cpu_usage_pct: Option<f64>,
    pub memory_bytes: Option<u64>,
}

/// Read-only process list payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcessListPayload {
    pub captured_at_ms: Option<u64>,
    pub processes: Vec<ProcessRow>,
    pub truncated: bool,
}

/// Read-only process detail payload for one identity-pinned process.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcessDetailPayload {
    pub pid: u32,
    pub start_token: u64,
    pub name: String,
    pub executable: Option<String>,
    pub command_line: Option<String>,
    pub owner: Option<String>,
    pub cpu_usage_pct: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub thread_count: Option<u32>,
    pub open_file_count: Option<u32>,
    pub note: Option<String>,
}

/// One bounded history point; `value: None` is an honest gap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryPoint {
    pub observed_at_ms: u64,
    pub value: Option<f64>,
}

/// Read-only history query payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryPayload {
    pub metric: String,
    pub points: Vec<HistoryPoint>,
    pub truncated: bool,
}

/// One redacted service row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServiceRow {
    pub name: String,
    pub state: Option<String>,
    pub load_state: Option<String>,
    pub pid: Option<u32>,
    pub summary: Option<String>,
}

/// Read-only service list payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServiceListPayload {
    pub services: Vec<ServiceRow>,
    pub truncated: bool,
}

/// One redacted startup entry row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StartupRow {
    pub name: String,
    pub scope: Option<String>,
    pub source: Option<String>,
    pub location: Option<String>,
    pub enabled: Option<bool>,
}

/// Read-only startup list payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StartupListPayload {
    pub entries: Vec<StartupRow>,
    pub truncated: bool,
}

/// One redacted diagnostics finding row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HealthFindingRow {
    pub code: String,
    pub summary: String,
}

/// Read-only diagnostics health payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HealthPayload {
    pub captured_at_ms: Option<u64>,
    pub score: Option<u16>,
    pub grade: Option<String>,
    pub findings: Vec<HealthFindingRow>,
    pub truncated: bool,
}

/// One redacted rule status row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleRow {
    pub rule_id: String,
    pub label: String,
    pub enabled: Option<bool>,
    pub status: Option<String>,
    pub last_fired_at_ms: Option<u64>,
}

/// Read-only rule status payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleStatusPayload {
    pub rules: Vec<RuleRow>,
    pub truncated: bool,
}

/// Tagged union of every read-only tool payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolPayload {
    Snapshot(SnapshotPayload),
    ProcessList(ProcessListPayload),
    ProcessDetail(ProcessDetailPayload),
    History(HistoryPayload),
    ServiceList(ServiceListPayload),
    StartupList(StartupListPayload),
    DiagnosticsHealth(HealthPayload),
    RuleStatus(RuleStatusPayload),
}

impl ToolPayload {
    /// Whitelisted tool that owns this payload shape.
    #[must_use]
    pub const fn tool(&self) -> McpTool {
        match self {
            Self::Snapshot(_) => McpTool::Snapshot,
            Self::ProcessList(_) => McpTool::ProcessList,
            Self::ProcessDetail(_) => McpTool::ProcessDetail,
            Self::History(_) => McpTool::HistoryQuery,
            Self::ServiceList(_) => McpTool::ServiceList,
            Self::StartupList(_) => McpTool::StartupList,
            Self::DiagnosticsHealth(_) => McpTool::DiagnosticsHealth,
            Self::RuleStatus(_) => McpTool::RuleStatus,
        }
    }

    /// Number of list rows currently carried by this payload.
    #[must_use]
    pub fn row_count(&self) -> usize {
        match self {
            Self::ProcessList(list) => list.processes.len(),
            Self::History(list) => list.points.len(),
            Self::ServiceList(list) => list.services.len(),
            Self::StartupList(list) => list.entries.len(),
            Self::DiagnosticsHealth(health) => health.findings.len(),
            Self::RuleStatus(status) => status.rules.len(),
            Self::Snapshot(_) | Self::ProcessDetail(_) => 0,
        }
    }

    /// Drop rows past `keep`, marking the payload truncated when rows were
    /// dropped. Payloads without rows are unchanged.
    pub fn truncate_rows(&mut self, keep: usize) {
        match self {
            Self::ProcessList(list) => cap_rows(&mut list.processes, keep, &mut list.truncated),
            Self::History(list) => cap_rows(&mut list.points, keep, &mut list.truncated),
            Self::ServiceList(list) => cap_rows(&mut list.services, keep, &mut list.truncated),
            Self::StartupList(list) => cap_rows(&mut list.entries, keep, &mut list.truncated),
            Self::DiagnosticsHealth(health) => {
                cap_rows(&mut health.findings, keep, &mut health.truncated);
            }
            Self::RuleStatus(status) => cap_rows(&mut status.rules, keep, &mut status.truncated),
            Self::Snapshot(_) | Self::ProcessDetail(_) => {}
        }
    }

    /// Apply the default-deny redaction policy and hard row bounds to every
    /// field of this payload.
    #[must_use]
    pub fn redacted(mut self, policy: McpRedactionPolicy) -> Self {
        match &mut self {
            Self::Snapshot(snapshot) => {
                snapshot.cpu_usage_pct = finite(snapshot.cpu_usage_pct);
                snapshot.load_average_1m = finite(snapshot.load_average_1m);
                snapshot.host_label = snapshot
                    .host_label
                    .take()
                    .map(|raw| policy.redact_host(&raw));
                sanitize_opt(&mut snapshot.note, policy);
            }
            Self::ProcessList(list) => {
                for row in &mut list.processes {
                    redact_process_row(row, policy);
                }
                cap_rows(
                    &mut list.processes,
                    MAX_MCP_RESULT_ROWS,
                    &mut list.truncated,
                );
            }
            Self::ProcessDetail(detail) => {
                detail.name = policy.sanitize_text(&detail.name, MAX_MCP_FIELD_CHARS);
                sanitize_opt(&mut detail.executable, policy);
                detail.command_line = detail
                    .command_line
                    .take()
                    .map(|raw| policy.redact_process_arguments(&raw));
                detail.owner = detail.owner.take().map(|raw| policy.redact_username(&raw));
                detail.cpu_usage_pct = finite(detail.cpu_usage_pct);
                sanitize_opt(&mut detail.note, policy);
            }
            Self::History(history) => {
                history.metric = policy.sanitize_text(&history.metric, MAX_MCP_FIELD_CHARS);
                for point in &mut history.points {
                    point.value = finite(point.value);
                }
                cap_rows(
                    &mut history.points,
                    MAX_MCP_HISTORY_POINTS,
                    &mut history.truncated,
                );
            }
            Self::ServiceList(list) => {
                for row in &mut list.services {
                    row.name = policy.sanitize_text(&row.name, MAX_MCP_FIELD_CHARS);
                    sanitize_opt(&mut row.state, policy);
                    sanitize_opt(&mut row.load_state, policy);
                    sanitize_opt(&mut row.summary, policy);
                }
                cap_rows(&mut list.services, MAX_MCP_RESULT_ROWS, &mut list.truncated);
            }
            Self::StartupList(list) => {
                for row in &mut list.entries {
                    row.name = policy.sanitize_text(&row.name, MAX_MCP_FIELD_CHARS);
                    sanitize_opt(&mut row.scope, policy);
                    sanitize_opt(&mut row.source, policy);
                    sanitize_opt(&mut row.location, policy);
                }
                cap_rows(&mut list.entries, MAX_MCP_RESULT_ROWS, &mut list.truncated);
            }
            Self::DiagnosticsHealth(health) => {
                sanitize_opt(&mut health.grade, policy);
                for finding in &mut health.findings {
                    finding.code = policy.sanitize_text(&finding.code, MAX_MCP_FIELD_CHARS);
                    finding.summary = policy.sanitize_text(&finding.summary, MAX_MCP_FIELD_CHARS);
                }
                cap_rows(
                    &mut health.findings,
                    MAX_MCP_RESULT_ROWS,
                    &mut health.truncated,
                );
            }
            Self::RuleStatus(status) => {
                for rule in &mut status.rules {
                    rule.rule_id = policy.sanitize_text(&rule.rule_id, MAX_MCP_FIELD_CHARS);
                    rule.label = policy.sanitize_text(&rule.label, MAX_MCP_FIELD_CHARS);
                    sanitize_opt(&mut rule.status, policy);
                }
                cap_rows(
                    &mut status.rules,
                    MAX_MCP_RESULT_ROWS,
                    &mut status.truncated,
                );
            }
        }
        self
    }
}

fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|number| number.is_finite())
}

fn sanitize_opt(value: &mut Option<String>, policy: McpRedactionPolicy) {
    *value = value
        .as_deref()
        .map(|text| policy.sanitize_text(text, MAX_MCP_FIELD_CHARS));
}

fn redact_process_row(row: &mut ProcessRow, policy: McpRedactionPolicy) {
    row.name = policy.sanitize_text(&row.name, MAX_MCP_FIELD_CHARS);
    sanitize_opt(&mut row.executable, policy);
    row.command_line = row
        .command_line
        .take()
        .map(|raw| policy.redact_process_arguments(&raw));
    row.owner = row.owner.take().map(|raw| policy.redact_username(&raw));
    row.cpu_usage_pct = finite(row.cpu_usage_pct);
}

fn cap_rows<T>(rows: &mut Vec<T>, max: usize, truncated: &mut bool) {
    if rows.len() > max {
        rows.truncate(max);
        *truncated = true;
    }
}
