//! Explicit read-only MCP tool whitelist, versioned tool schemas and argument
//! validation (OPS-0910).
//!
//! Write, control, remote-host, shell, file-write and credential tools are
//! absent from [`McpTool`] by construction: there is no variant, no parser
//! branch and no dispatcher arm for them. A name outside the whitelist is a
//! typed `ToolNotFound`, never a hidden or disabled handler.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::config::MCP_TOOL_SCHEMA_VERSION;
use super::payload::{MAX_MCP_HISTORY_POINTS, MAX_MCP_RESULT_ROWS};
use super::protocol::{McpError, McpErrorDetail};
use crate::core::history::HistoryMetric;
use crate::core::process::ProcessLiveKey;

/// Hard ceiling on the serialized `params` object of one request.
pub const MAX_MCP_PARAMS_BYTES: usize = 16 * 1024;
/// Hard ceiling on the wire tool name length.
pub const MAX_MCP_TOOL_NAME_CHARS: usize = 64;
/// Hard ceiling on a free-text process filter argument.
pub const MAX_MCP_FILTER_CHARS: usize = 64;
/// Default row limit for list tools.
pub const DEFAULT_MCP_LIMIT: usize = 64;
/// Hard ceiling on the process list limit argument.
pub const MAX_MCP_PROCESS_LIMIT: usize = MAX_MCP_RESULT_ROWS;
/// Hard ceiling on the history query limit argument.
pub const MAX_MCP_HISTORY_LIMIT: usize = MAX_MCP_HISTORY_POINTS;
const MAX_MCP_METRIC_SLUG_CHARS: usize = 64;

/// The complete read-only tool whitelist. Every variant is read-only; no
/// write, control, remote, shell, file-write or credential tool exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTool {
    Snapshot,
    ProcessList,
    ProcessDetail,
    HistoryQuery,
    ServiceList,
    StartupList,
    DiagnosticsHealth,
    RuleStatus,
}

impl McpTool {
    /// Every whitelisted tool, in canonical `tools/list` order.
    pub const ALL: [Self; 8] = [
        Self::Snapshot,
        Self::ProcessList,
        Self::ProcessDetail,
        Self::HistoryQuery,
        Self::ServiceList,
        Self::StartupList,
        Self::DiagnosticsHealth,
        Self::RuleStatus,
    ];

    /// Stable wire tool name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Snapshot => "snapshot",
            Self::ProcessList => "process_list",
            Self::ProcessDetail => "process_detail",
            Self::HistoryQuery => "history_query",
            Self::ServiceList => "service_list",
            Self::StartupList => "startup_list",
            Self::DiagnosticsHealth => "diagnostics_health",
            Self::RuleStatus => "rule_status",
        }
    }

    /// Stable versioned schema identifier for this tool's arguments/result.
    #[must_use]
    pub const fn schema_id(self) -> &'static str {
        match self {
            Self::Snapshot => "taskforest.mcp.tool.snapshot.v1",
            Self::ProcessList => "taskforest.mcp.tool.process_list.v1",
            Self::ProcessDetail => "taskforest.mcp.tool.process_detail.v1",
            Self::HistoryQuery => "taskforest.mcp.tool.history_query.v1",
            Self::ServiceList => "taskforest.mcp.tool.service_list.v1",
            Self::StartupList => "taskforest.mcp.tool.startup_list.v1",
            Self::DiagnosticsHealth => "taskforest.mcp.tool.diagnostics_health.v1",
            Self::RuleStatus => "taskforest.mcp.tool.rule_status.v1",
        }
    }

    /// Short static description; carries no localized prose.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Snapshot => "Read-only system snapshot summary.",
            Self::ProcessList => "Read-only bounded process list.",
            Self::ProcessDetail => "Read-only detail for one identity-pinned process.",
            Self::HistoryQuery => "Read-only bounded history series query.",
            Self::ServiceList => "Read-only bounded service inventory.",
            Self::StartupList => "Read-only bounded startup entry inventory.",
            Self::DiagnosticsHealth => "Read-only diagnostics health summary.",
            Self::RuleStatus => "Read-only rule engine status summary.",
        }
    }

    /// Parse a wire tool name. Anything outside the whitelist is `None`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.name() == name)
    }

    /// Versioned argument schema for this tool.
    #[must_use]
    pub fn argument_schemas(self) -> Vec<McpArgumentSchema> {
        let optional = |name: &str, spec: McpArgumentSpec| McpArgumentSchema {
            name: name.to_owned(),
            required: false,
            spec,
        };
        let required = |name: &str, spec: McpArgumentSpec| McpArgumentSchema {
            name: name.to_owned(),
            required: true,
            spec,
        };
        let limit = |maximum: u64| {
            optional(
                "limit",
                McpArgumentSpec::Unsigned {
                    minimum: 1,
                    maximum,
                },
            )
        };
        match self {
            Self::Snapshot | Self::DiagnosticsHealth | Self::RuleStatus => Vec::new(),
            Self::ProcessList => vec![
                limit(MAX_MCP_PROCESS_LIMIT as u64),
                optional(
                    "name_filter",
                    McpArgumentSpec::Text {
                        max_chars: MAX_MCP_FILTER_CHARS,
                    },
                ),
            ],
            Self::ProcessDetail => vec![
                required(
                    "pid",
                    McpArgumentSpec::Unsigned {
                        minimum: 1,
                        maximum: u64::from(u32::MAX),
                    },
                ),
                required(
                    "start_token",
                    McpArgumentSpec::Unsigned {
                        minimum: 1,
                        maximum: u64::MAX,
                    },
                ),
            ],
            Self::HistoryQuery => vec![
                required("metric", McpArgumentSpec::MetricSlug),
                limit(MAX_MCP_HISTORY_LIMIT as u64),
                optional(
                    "since_ms",
                    McpArgumentSpec::Unsigned {
                        minimum: 0,
                        maximum: u64::MAX,
                    },
                ),
                optional(
                    "until_ms",
                    McpArgumentSpec::Unsigned {
                        minimum: 0,
                        maximum: u64::MAX,
                    },
                ),
            ],
            Self::ServiceList | Self::StartupList => vec![limit(MAX_MCP_RESULT_ROWS as u64)],
        }
    }

    /// Published descriptor for this tool.
    #[must_use]
    pub fn descriptor(self) -> McpToolDescriptor {
        McpToolDescriptor {
            name: self,
            description: self.description().to_owned(),
            read_only: true,
            schema_id: self.schema_id().to_owned(),
            schema_version: MCP_TOOL_SCHEMA_VERSION,
            arguments: self.argument_schemas(),
        }
    }
}

/// Versioned schema descriptor published to MCP clients.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpToolDescriptor {
    pub name: McpTool,
    pub description: String,
    pub read_only: bool,
    pub schema_id: String,
    pub schema_version: u32,
    pub arguments: Vec<McpArgumentSchema>,
}

/// One declared argument of a tool schema.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpArgumentSchema {
    pub name: String,
    pub required: bool,
    pub spec: McpArgumentSpec,
}

/// Typed argument domain of a tool schema.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpArgumentSpec {
    Unsigned { minimum: u64, maximum: u64 },
    Text { max_chars: usize },
    MetricSlug,
}

/// Validated, typed arguments for one whitelisted tool call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum McpToolArguments {
    Snapshot,
    ProcessList {
        limit: usize,
        name_filter: Option<String>,
    },
    ProcessDetail {
        target: ProcessLiveKey,
    },
    HistoryQuery {
        metric: HistoryMetric,
        limit: usize,
        since_ms: Option<u64>,
        until_ms: Option<u64>,
    },
    ServiceList {
        limit: usize,
    },
    StartupList {
        limit: usize,
    },
    DiagnosticsHealth,
    RuleStatus,
}

impl McpToolArguments {
    /// Whitelisted tool these arguments belong to.
    #[must_use]
    pub const fn tool(&self) -> McpTool {
        match self {
            Self::Snapshot => McpTool::Snapshot,
            Self::ProcessList { .. } => McpTool::ProcessList,
            Self::ProcessDetail { .. } => McpTool::ProcessDetail,
            Self::HistoryQuery { .. } => McpTool::HistoryQuery,
            Self::ServiceList { .. } => McpTool::ServiceList,
            Self::StartupList { .. } => McpTool::StartupList,
            Self::DiagnosticsHealth => McpTool::DiagnosticsHealth,
            Self::RuleStatus => McpTool::RuleStatus,
        }
    }
}

/// Validate a `tools/call` `params` object into a whitelisted tool plus typed
/// arguments. Unknown tools are `ToolNotFound`; malformed, unknown, missing or
/// oversized arguments are typed `InvalidSchema` failures.
pub fn validate_tool_call(params: &Value) -> Result<(McpTool, McpToolArguments), McpError> {
    let encoded_len = serde_json::to_vec(params).map_or(usize::MAX, |bytes| bytes.len());
    if encoded_len > MAX_MCP_PARAMS_BYTES {
        return Err(McpError::invalid(McpErrorDetail::OversizedArgument));
    }
    let Value::Object(params) = params else {
        return Err(McpError::invalid(McpErrorDetail::MalformedEnvelope));
    };
    for key in params.keys() {
        if key != "name" && key != "arguments" {
            return Err(McpError::invalid(McpErrorDetail::UnknownArgument));
        }
    }
    let name = match params.get("name") {
        None => return Err(McpError::invalid(McpErrorDetail::MissingArgument)),
        Some(Value::String(name)) => name,
        Some(_) => return Err(McpError::invalid(McpErrorDetail::InvalidArgument)),
    };
    if name.chars().count() > MAX_MCP_TOOL_NAME_CHARS {
        return Err(McpError::invalid(McpErrorDetail::OversizedArgument));
    }
    let tool = McpTool::parse(name).ok_or_else(McpError::tool_not_found)?;
    let empty = Map::new();
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(map)) => map,
        Some(_) => return Err(McpError::invalid(McpErrorDetail::InvalidArgument)),
    };
    let arguments = validate_arguments(tool, arguments)?;
    Ok((tool, arguments))
}

fn allow_arguments(args: &Map<String, Value>, allowed: &[&str]) -> Result<(), McpError> {
    for key in args.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(McpError::invalid(McpErrorDetail::UnknownArgument));
        }
    }
    Ok(())
}

fn take_unsigned(
    args: &Map<String, Value>,
    key: &str,
    minimum: u64,
    maximum: u64,
) -> Result<Option<u64>, McpError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => {
            let Some(value) = number.as_u64() else {
                return Err(McpError::invalid(McpErrorDetail::InvalidArgument));
            };
            if value < minimum || value > maximum {
                return Err(McpError::invalid(McpErrorDetail::InvalidArgument));
            }
            Ok(Some(value))
        }
        Some(_) => Err(McpError::invalid(McpErrorDetail::InvalidArgument)),
    }
}

fn required_unsigned(
    args: &Map<String, Value>,
    key: &str,
    minimum: u64,
    maximum: u64,
) -> Result<u64, McpError> {
    take_unsigned(args, key, minimum, maximum)?
        .ok_or_else(|| McpError::invalid(McpErrorDetail::MissingArgument))
}

fn take_text(
    args: &Map<String, Value>,
    key: &str,
    max_chars: usize,
) -> Result<Option<String>, McpError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            if text.chars().count() > max_chars {
                return Err(McpError::invalid(McpErrorDetail::OversizedArgument));
            }
            if text.trim().is_empty() || text.chars().any(char::is_control) {
                return Err(McpError::invalid(McpErrorDetail::InvalidArgument));
            }
            Ok(Some(text.trim().to_owned()))
        }
        Some(_) => Err(McpError::invalid(McpErrorDetail::InvalidArgument)),
    }
}

fn take_limit(
    args: &Map<String, Value>,
    default: usize,
    maximum: usize,
) -> Result<usize, McpError> {
    let requested = take_unsigned(args, "limit", 1, maximum as u64)?;
    Ok(requested.map_or(default, |value| value as usize))
}

fn validate_arguments(
    tool: McpTool,
    args: &Map<String, Value>,
) -> Result<McpToolArguments, McpError> {
    match tool {
        McpTool::Snapshot => {
            allow_arguments(args, &[])?;
            Ok(McpToolArguments::Snapshot)
        }
        McpTool::ProcessList => {
            allow_arguments(args, &["limit", "name_filter"])?;
            let limit = take_limit(args, DEFAULT_MCP_LIMIT, MAX_MCP_PROCESS_LIMIT)?;
            let name_filter = take_text(args, "name_filter", MAX_MCP_FILTER_CHARS)?;
            Ok(McpToolArguments::ProcessList { limit, name_filter })
        }
        McpTool::ProcessDetail => {
            allow_arguments(args, &["pid", "start_token"])?;
            let pid = required_unsigned(args, "pid", 1, u64::from(u32::MAX))?;
            let start_token = required_unsigned(args, "start_token", 1, u64::MAX)?;
            let pid = u32::try_from(pid)
                .map_err(|_| McpError::invalid(McpErrorDetail::InvalidArgument))?;
            let target = ProcessLiveKey::new(pid, start_token)
                .ok_or_else(|| McpError::invalid(McpErrorDetail::InvalidArgument))?;
            Ok(McpToolArguments::ProcessDetail { target })
        }
        McpTool::HistoryQuery => {
            allow_arguments(args, &["metric", "limit", "since_ms", "until_ms"])?;
            let metric = match args.get("metric") {
                None | Some(Value::Null) => {
                    return Err(McpError::invalid(McpErrorDetail::MissingArgument));
                }
                Some(Value::String(slug)) => {
                    if slug.chars().count() > MAX_MCP_METRIC_SLUG_CHARS {
                        return Err(McpError::invalid(McpErrorDetail::OversizedArgument));
                    }
                    HistoryMetric::from_slug(slug)
                        .ok_or_else(|| McpError::invalid(McpErrorDetail::InvalidArgument))?
                }
                Some(_) => return Err(McpError::invalid(McpErrorDetail::InvalidArgument)),
            };
            let limit = take_limit(args, DEFAULT_MCP_LIMIT, MAX_MCP_HISTORY_LIMIT)?;
            let since_ms = take_unsigned(args, "since_ms", 0, u64::MAX)?;
            let until_ms = take_unsigned(args, "until_ms", 0, u64::MAX)?;
            if let (Some(since), Some(until)) = (since_ms, until_ms)
                && since > until
            {
                return Err(McpError::invalid(McpErrorDetail::InvalidArgument));
            }
            Ok(McpToolArguments::HistoryQuery {
                metric,
                limit,
                since_ms,
                until_ms,
            })
        }
        McpTool::ServiceList => {
            allow_arguments(args, &["limit"])?;
            let limit = take_limit(args, DEFAULT_MCP_LIMIT, MAX_MCP_RESULT_ROWS)?;
            Ok(McpToolArguments::ServiceList { limit })
        }
        McpTool::StartupList => {
            allow_arguments(args, &["limit"])?;
            let limit = take_limit(args, DEFAULT_MCP_LIMIT, MAX_MCP_RESULT_ROWS)?;
            Ok(McpToolArguments::StartupList { limit })
        }
        McpTool::DiagnosticsHealth => {
            allow_arguments(args, &[])?;
            Ok(McpToolArguments::DiagnosticsHealth)
        }
        McpTool::RuleStatus => {
            allow_arguments(args, &[])?;
            Ok(McpToolArguments::RuleStatus)
        }
    }
}
