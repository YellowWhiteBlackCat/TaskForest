//! Bounded, typed read-only observation payloads and redaction for the local
//! web dashboard (OPS-0917).
//!
//! Every scalar is optional: a value the provider could not observe stays
//! `None` instead of becoming zero, and a completely unavailable observation
//! travels as [`WebDashboardProviderOutcome::Unavailable`] with a typed
//! evidence state and reason. Payloads are redacted with the shared default
//! deny [`McpRedactionPolicy`] and row-bounded before serialization.

use serde::{Deserialize, Serialize};

use super::routes::{MAX_WEB_DASHBOARD_HISTORY_POINTS, MAX_WEB_DASHBOARD_ROWS, WebDashboardRoute};
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::mcp_service::{MAX_MCP_FIELD_CHARS, McpRedactionPolicy};

/// Typed reason an observation is unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebDashboardUnavailableReason {
    NoObservation,
    PermissionRequired,
    PlatformUnsupported,
    ExternalProviderBlocked,
    HistoryUnavailable,
}

impl WebDashboardUnavailableReason {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::NoObservation => "no_observation",
            Self::PermissionRequired => "permission_required",
            Self::PlatformUnsupported => "platform_unsupported",
            Self::ExternalProviderBlocked => "external_provider_blocked",
            Self::HistoryUnavailable => "history_unavailable",
        }
    }
}

/// Typed provider outcome: an observed page payload or a typed unavailable state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum WebDashboardProviderOutcome {
    Observed {
        payload: WebDashboardPagePayload,
    },
    Unavailable {
        state: DiagnosticEvidenceState,
        reason: WebDashboardUnavailableReason,
    },
}

/// One redacted snapshot process row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WebDashboardProcessRow {
    pub pid: u32,
    pub start_token: Option<u64>,
    pub name: String,
    pub executable: Option<String>,
    pub command_line: Option<String>,
    pub owner: Option<String>,
    pub cpu_usage_pct: Option<f64>,
    pub memory_bytes: Option<u64>,
}

/// Read-only snapshot page payload; absent scalars stay `None`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SnapshotPagePayload {
    pub captured_at_ms: Option<u64>,
    pub cpu_usage_pct: Option<f64>,
    pub memory_used_bytes: Option<u64>,
    pub memory_total_bytes: Option<u64>,
    pub process_count: Option<u32>,
    pub load_average_1m: Option<f64>,
    pub host_label: Option<String>,
    pub note: Option<String>,
    pub top_processes: Vec<WebDashboardProcessRow>,
    pub truncated: bool,
}

/// One bounded history point; `value: None` is an honest gap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WebDashboardHistoryPoint {
    pub observed_at_ms: u64,
    pub value: Option<f64>,
}

/// Read-only history page payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryPagePayload {
    pub metric: String,
    pub points: Vec<WebDashboardHistoryPoint>,
    pub truncated: bool,
}

/// One redacted health finding row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WebDashboardHealthFindingRow {
    pub code: String,
    pub summary: String,
}

/// Read-only health page payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HealthPagePayload {
    pub captured_at_ms: Option<u64>,
    pub score: Option<u16>,
    pub grade: Option<String>,
    pub findings: Vec<WebDashboardHealthFindingRow>,
    pub truncated: bool,
}

/// Tagged union of every read-only page payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "page", rename_all = "snake_case")]
pub enum WebDashboardPagePayload {
    Snapshot(SnapshotPagePayload),
    History(HistoryPagePayload),
    Health(HealthPagePayload),
}

impl WebDashboardPagePayload {
    /// Whitelisted route that owns this payload shape.
    #[must_use]
    pub const fn route(&self) -> WebDashboardRoute {
        match self {
            Self::Snapshot(_) => WebDashboardRoute::SnapshotPage,
            Self::History(_) => WebDashboardRoute::HistoryPage,
            Self::Health(_) => WebDashboardRoute::HealthPage,
        }
    }

    /// Number of bounded rows currently carried by this payload.
    #[must_use]
    pub fn row_count(&self) -> usize {
        match self {
            Self::Snapshot(snapshot) => snapshot.top_processes.len(),
            Self::History(history) => history.points.len(),
            Self::Health(health) => health.findings.len(),
        }
    }

    /// Drop rows past `keep`, marking the payload truncated when rows were
    /// dropped.
    pub fn truncate_rows(&mut self, keep: usize) {
        match self {
            Self::Snapshot(snapshot) => {
                cap_rows(&mut snapshot.top_processes, keep, &mut snapshot.truncated)
            }
            Self::History(history) => {
                cap_rows(&mut history.points, keep, &mut history.truncated);
            }
            Self::Health(health) => {
                cap_rows(&mut health.findings, keep, &mut health.truncated);
            }
        }
    }

    /// Apply the default-deny redaction policy and hard row caps to every field.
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
                for row in &mut snapshot.top_processes {
                    redact_process_row(row, policy);
                }
                cap_rows(
                    &mut snapshot.top_processes,
                    MAX_WEB_DASHBOARD_ROWS,
                    &mut snapshot.truncated,
                );
            }
            Self::History(history) => {
                history.metric = policy.sanitize_text(&history.metric, MAX_MCP_FIELD_CHARS);
                for point in &mut history.points {
                    point.value = finite(point.value);
                }
                cap_rows(
                    &mut history.points,
                    MAX_WEB_DASHBOARD_HISTORY_POINTS,
                    &mut history.truncated,
                );
            }
            Self::Health(health) => {
                sanitize_opt(&mut health.grade, policy);
                for finding in &mut health.findings {
                    finding.code = policy.sanitize_text(&finding.code, MAX_MCP_FIELD_CHARS);
                    finding.summary = policy.sanitize_text(&finding.summary, MAX_MCP_FIELD_CHARS);
                }
                cap_rows(
                    &mut health.findings,
                    MAX_WEB_DASHBOARD_ROWS,
                    &mut health.truncated,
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

fn redact_process_row(row: &mut WebDashboardProcessRow, policy: McpRedactionPolicy) {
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
