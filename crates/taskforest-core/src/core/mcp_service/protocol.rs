//! JSON-RPC 2.0 / MCP protocol envelopes, typed failures and result models for
//! the local read-only MCP service (OPS-0910).
//!
//! Every failure is a structured [`McpError`] whose rendered message is a
//! fixed static string and whose detail is a fixed enum token. No raw request
//! value, argument, path, or session token can enter an error payload.

use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use super::config::{
    MCP_SERVICE_SCHEMA_ID, MCP_SERVICE_SCHEMA_VERSION, MCP_TOOL_SCHEMA_VERSION,
    MCP_TOOLS_SCHEMA_ID, negotiate_mcp_schema,
};
use super::payload::{McpUnavailableReason, ToolPayload};
use super::redaction::McpRedactionPolicy;
use super::tools::{MAX_MCP_PARAMS_BYTES, McpTool, McpToolDescriptor};
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;

/// JSON-RPC protocol version carried on every request and response.
pub const MCP_JSONRPC_VERSION: &str = "2.0";
/// Stable identifier of the TaskForest MCP application protocol revision.
pub const MCP_PROTOCOL_VERSION: &str = "taskforest.mcp.v1";
/// Stable server name published by `initialize`.
pub const MCP_SERVER_NAME: &str = "taskforest";
/// Server version published by `initialize`.
pub const MCP_SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Maximum length of a string JSON-RPC request identifier.
pub const MAX_MCP_ID_CHARS: usize = 128;

/// JSON-RPC 2.0 request identifier: string, integer number, or null.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsonRpcId {
    String(String),
    Number(i64),
    Null,
}

/// MCP methods exposed by the read-only service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum McpMethod {
    #[serde(rename = "initialize")]
    Initialize,
    #[serde(rename = "tools/list")]
    ToolsList,
    #[serde(rename = "tools/call")]
    ToolsCall,
}

impl McpMethod {
    /// Wire method name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Initialize => "initialize",
            Self::ToolsList => "tools/list",
            Self::ToolsCall => "tools/call",
        }
    }

    /// Parse a wire method name; unknown methods are absent by construction.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "initialize" => Some(Self::Initialize),
            "tools/list" => Some(Self::ToolsList),
            "tools/call" => Some(Self::ToolsCall),
            _ => None,
        }
    }
}

/// Validated MCP request envelope.
#[derive(Clone, Debug, PartialEq)]
pub struct McpRequest {
    pub id: JsonRpcId,
    pub method: McpMethod,
    pub params: Value,
    pub schema_version: Option<u32>,
}

impl McpRequest {
    /// Decode one JSON request document with full envelope validation.
    pub fn decode_json(json: &str) -> Result<Self, McpError> {
        let value: Value = serde_json::from_str(json)
            .map_err(|_| McpError::transport(McpErrorDetail::MalformedFrame))?;
        Self::decode_value(value)
    }

    /// Decode a parsed JSON value into a validated request envelope.
    pub fn decode_value(value: Value) -> Result<Self, McpError> {
        let Value::Object(mut map) = value else {
            return Err(McpError::invalid(McpErrorDetail::MalformedEnvelope));
        };
        let jsonrpc = match map.remove("jsonrpc") {
            Some(Value::String(version)) => version,
            _ => return Err(McpError::invalid(McpErrorDetail::MalformedEnvelope)),
        };
        if jsonrpc != MCP_JSONRPC_VERSION {
            return Err(McpError::invalid(
                McpErrorDetail::UnsupportedProtocolVersion,
            ));
        }
        let id_value = map
            .remove("id")
            .ok_or_else(|| McpError::invalid(McpErrorDetail::MalformedEnvelope))?;
        let id: JsonRpcId = serde_json::from_value(id_value)
            .map_err(|_| McpError::invalid(McpErrorDetail::MalformedEnvelope))?;
        if let JsonRpcId::String(text) = &id
            && (text.is_empty()
                || text.chars().count() > MAX_MCP_ID_CHARS
                || text.chars().any(char::is_control))
        {
            return Err(McpError::invalid(McpErrorDetail::MalformedEnvelope));
        }
        let method_value = map
            .remove("method")
            .ok_or_else(|| McpError::invalid(McpErrorDetail::MalformedEnvelope))?;
        let Value::String(method_name) = method_value else {
            return Err(McpError::invalid(McpErrorDetail::MalformedEnvelope));
        };
        let method = McpMethod::parse(&method_name).ok_or_else(McpError::method_not_found)?;
        let params = map.remove("params").unwrap_or(Value::Null);
        let params_bytes = serde_json::to_vec(&params).map_or(usize::MAX, |bytes| bytes.len());
        if params_bytes > MAX_MCP_PARAMS_BYTES {
            return Err(McpError::invalid(McpErrorDetail::OversizedArgument));
        }
        let schema_version = match map.remove("schema_version") {
            None | Some(Value::Null) => None,
            Some(Value::Number(number)) => {
                let Some(version) = number.as_u64().and_then(|v| u32::try_from(v).ok()) else {
                    return Err(McpError::invalid(McpErrorDetail::MalformedEnvelope));
                };
                Some(version)
            }
            Some(_) => return Err(McpError::invalid(McpErrorDetail::MalformedEnvelope)),
        };
        if let Some(found) = schema_version
            && !negotiate_mcp_schema(found, MCP_SERVICE_SCHEMA_VERSION).is_compatible()
        {
            return Err(McpError::invalid(McpErrorDetail::SchemaVersionUnsupported));
        }
        if !map.is_empty() {
            return Err(McpError::invalid(McpErrorDetail::MalformedEnvelope));
        }
        Ok(Self {
            id,
            method,
            params,
            schema_version,
        })
    }

    /// Whitelisted tool named by a `tools/call` request, if any.
    ///
    /// Returns `None` for non-call methods and for names outside the explicit
    /// read-only whitelist; the raw name is never retained.
    #[must_use]
    pub fn tool_hint(&self) -> Option<McpTool> {
        if self.method != McpMethod::ToolsCall {
            return None;
        }
        let Value::Object(map) = &self.params else {
            return None;
        };
        let Some(Value::String(name)) = map.get("name") else {
            return None;
        };
        McpTool::parse(name)
    }
}

impl<'de> Deserialize<'de> for McpRequest {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        Self::decode_value(value).map_err(|error| serde::de::Error::custom(error.stable_code()))
    }
}

impl Serialize for McpRequest {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("jsonrpc", MCP_JSONRPC_VERSION)?;
        map.serialize_entry("id", &self.id)?;
        map.serialize_entry("method", &self.method)?;
        map.serialize_entry("params", &self.params)?;
        if let Some(version) = self.schema_version {
            map.serialize_entry("schema_version", &version)?;
        }
        map.end()
    }
}

/// Structured failure kind; every variant is a distinct machine outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpFailureKind {
    Disabled,
    Unauthorized,
    InvalidSchema,
    ToolNotFound,
    MethodNotFound,
    Timeout,
    OverLimit,
    Denied,
    Transport,
    Canceled,
}

impl McpFailureKind {
    /// Every failure kind, in declaration order.
    pub const ALL: [Self; 10] = [
        Self::Disabled,
        Self::Unauthorized,
        Self::InvalidSchema,
        Self::ToolNotFound,
        Self::MethodNotFound,
        Self::Timeout,
        Self::OverLimit,
        Self::Denied,
        Self::Transport,
        Self::Canceled,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Unauthorized => "unauthorized",
            Self::InvalidSchema => "invalid_schema",
            Self::ToolNotFound => "tool_not_found",
            Self::MethodNotFound => "method_not_found",
            Self::Timeout => "timeout",
            Self::OverLimit => "over_limit",
            Self::Denied => "denied",
            Self::Transport => "transport",
            Self::Canceled => "canceled",
        }
    }

    /// JSON-RPC error code (server range `-32000..=-32099`, or `-32601`).
    #[must_use]
    pub const fn json_rpc_code(self) -> i32 {
        match self {
            Self::Disabled => -32001,
            Self::Unauthorized => -32002,
            Self::InvalidSchema => -32003,
            Self::ToolNotFound => -32004,
            Self::Timeout => -32005,
            Self::OverLimit => -32006,
            Self::Denied => -32007,
            Self::Transport => -32008,
            Self::Canceled => -32009,
            Self::MethodNotFound => -32601,
        }
    }

    /// Fixed non-sensitive error message.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Disabled => "MCP service is disabled",
            Self::Unauthorized => "MCP request is not authorized",
            Self::InvalidSchema => "MCP request schema is invalid",
            Self::ToolNotFound => "MCP tool was not found",
            Self::MethodNotFound => "MCP method was not found",
            Self::Timeout => "MCP request timed out",
            Self::OverLimit => "MCP request exceeded a bound",
            Self::Denied => "MCP request was denied",
            Self::Transport => "MCP transport error",
            Self::Canceled => "MCP request was canceled",
        }
    }
}

/// Fixed machine detail code for a failure; never contains request data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpErrorDetail {
    TokenMissing,
    TokenInvalid,
    TokenRetired,
    HostNotAllowed,
    OriginNotAllowed,
    TransportNotAllowed,
    MalformedEnvelope,
    UnsupportedProtocolVersion,
    SchemaVersionUnsupported,
    UnknownArgument,
    MissingArgument,
    InvalidArgument,
    OversizedArgument,
    ConcurrencyLimit,
    OutputLimit,
    FrameTooLarge,
    MalformedFrame,
    PayloadToolMismatch,
    RequestTimeout,
    CancellationRequested,
    DisabledDuringCall,
}

impl McpErrorDetail {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::TokenMissing => "token_missing",
            Self::TokenInvalid => "token_invalid",
            Self::TokenRetired => "token_retired",
            Self::HostNotAllowed => "host_not_allowed",
            Self::OriginNotAllowed => "origin_not_allowed",
            Self::TransportNotAllowed => "transport_not_allowed",
            Self::MalformedEnvelope => "malformed_envelope",
            Self::UnsupportedProtocolVersion => "unsupported_protocol_version",
            Self::SchemaVersionUnsupported => "schema_version_unsupported",
            Self::UnknownArgument => "unknown_argument",
            Self::MissingArgument => "missing_argument",
            Self::InvalidArgument => "invalid_argument",
            Self::OversizedArgument => "oversized_argument",
            Self::ConcurrencyLimit => "concurrency_limit",
            Self::OutputLimit => "output_limit",
            Self::FrameTooLarge => "frame_too_large",
            Self::MalformedFrame => "malformed_frame",
            Self::PayloadToolMismatch => "payload_tool_mismatch",
            Self::RequestTimeout => "request_timeout",
            Self::CancellationRequested => "cancellation_requested",
            Self::DisabledDuringCall => "disabled_during_call",
        }
    }
}

/// Structured typed failure returned by the MCP service and helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct McpError {
    kind: McpFailureKind,
    detail: Option<McpErrorDetail>,
}

impl McpError {
    #[must_use]
    pub const fn new(kind: McpFailureKind, detail: Option<McpErrorDetail>) -> Self {
        Self { kind, detail }
    }

    #[must_use]
    pub const fn disabled() -> Self {
        Self::new(McpFailureKind::Disabled, None)
    }

    #[must_use]
    pub const fn unauthorized(detail: McpErrorDetail) -> Self {
        Self::new(McpFailureKind::Unauthorized, Some(detail))
    }

    #[must_use]
    pub const fn invalid(detail: McpErrorDetail) -> Self {
        Self::new(McpFailureKind::InvalidSchema, Some(detail))
    }

    #[must_use]
    pub const fn tool_not_found() -> Self {
        Self::new(McpFailureKind::ToolNotFound, None)
    }

    #[must_use]
    pub const fn method_not_found() -> Self {
        Self::new(McpFailureKind::MethodNotFound, None)
    }

    #[must_use]
    pub const fn timeout(detail: McpErrorDetail) -> Self {
        Self::new(McpFailureKind::Timeout, Some(detail))
    }

    #[must_use]
    pub const fn over_limit(detail: McpErrorDetail) -> Self {
        Self::new(McpFailureKind::OverLimit, Some(detail))
    }

    #[must_use]
    pub const fn denied(detail: McpErrorDetail) -> Self {
        Self::new(McpFailureKind::Denied, Some(detail))
    }

    #[must_use]
    pub const fn transport(detail: McpErrorDetail) -> Self {
        Self::new(McpFailureKind::Transport, Some(detail))
    }

    #[must_use]
    pub const fn canceled(detail: McpErrorDetail) -> Self {
        Self::new(McpFailureKind::Canceled, Some(detail))
    }

    #[must_use]
    pub const fn kind(self) -> McpFailureKind {
        self.kind
    }

    #[must_use]
    pub const fn detail(self) -> Option<McpErrorDetail> {
        self.detail
    }

    #[must_use]
    pub fn is_kind(self, kind: McpFailureKind) -> bool {
        self.kind == kind
    }

    /// Stable token: the detail code when present, else the kind code.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self.detail {
            Some(detail) => detail.stable_code(),
            None => self.kind.stable_code(),
        }
    }

    /// Convert into the wire error object with a fixed static message.
    #[must_use]
    pub fn to_error_object(self) -> McpErrorObject {
        McpErrorObject {
            code: self.kind.json_rpc_code(),
            message: self.kind.message().to_owned(),
            kind: self.kind,
            detail: self.detail,
        }
    }
}

impl std::fmt::Display for McpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.kind.message())?;
        if let Some(detail) = self.detail {
            write!(formatter, " ({})", detail.stable_code())?;
        }
        Ok(())
    }
}

impl std::error::Error for McpError {}

/// Wire error object carried in a JSON-RPC error response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpErrorObject {
    pub code: i32,
    pub message: String,
    pub kind: McpFailureKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<McpErrorDetail>,
}

impl McpErrorObject {
    #[must_use]
    pub const fn kind(&self) -> McpFailureKind {
        self.kind
    }

    #[must_use]
    pub const fn detail(&self) -> Option<McpErrorDetail> {
        self.detail
    }

    /// Recover the typed error from a decoded wire error object.
    #[must_use]
    pub const fn to_error(&self) -> McpError {
        McpError::new(self.kind, self.detail)
    }
}

/// Published capability block returned by `initialize`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpCapabilities {
    pub tools: McpToolsCapability,
}

/// Tool capability publication; the list is fixed for the session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpToolsCapability {
    pub list_changed: bool,
}

impl McpToolsCapability {
    #[must_use]
    pub const fn fixed() -> Self {
        Self {
            list_changed: false,
        }
    }
}

/// Result of `initialize`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitializeResult {
    pub protocol_version: String,
    pub server_name: String,
    pub server_version: String,
    pub schema_id: String,
    pub schema_version: u32,
    pub capabilities: McpCapabilities,
}

/// Result of `tools/list`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolsListResult {
    pub schema_id: String,
    pub schema_version: u32,
    pub tools: Vec<McpToolDescriptor>,
}

/// Outcome of one read-only tool call.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum McpToolOutcome {
    Observed {
        payload: ToolPayload,
    },
    Unavailable {
        state: DiagnosticEvidenceState,
        reason: McpUnavailableReason,
    },
}

/// Result of `tools/call`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolsCallResult {
    pub schema_id: String,
    pub schema_version: u32,
    pub tool: McpTool,
    pub outcome: McpToolOutcome,
    pub redaction: McpRedactionPolicy,
}

/// Typed result payload of one JSON-RPC response.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum McpResult {
    Initialize(InitializeResult),
    ToolsList(ToolsListResult),
    ToolsCall(ToolsCallResult),
}

impl McpResult {
    /// Schema revision echoed by this result.
    #[must_use]
    pub const fn schema_version(&self) -> u32 {
        match self {
            Self::Initialize(result) => result.schema_version,
            Self::ToolsList(result) => result.schema_version,
            Self::ToolsCall(result) => result.schema_version,
        }
    }
}

/// JSON-RPC 2.0 response envelope.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpResponse {
    pub jsonrpc: String,
    pub id: JsonRpcId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<McpResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<McpErrorObject>,
}

impl McpResponse {
    /// Success response carrying a typed result.
    #[must_use]
    pub fn success(id: JsonRpcId, result: McpResult) -> Self {
        Self {
            jsonrpc: MCP_JSONRPC_VERSION.to_owned(),
            id,
            result: Some(result),
            error: None,
        }
    }

    /// Failure response carrying a typed, leak-free error.
    #[must_use]
    pub fn failure(id: JsonRpcId, error: McpError) -> Self {
        Self {
            jsonrpc: MCP_JSONRPC_VERSION.to_owned(),
            id,
            result: None,
            error: Some(error.to_error_object()),
        }
    }

    /// Enforce the JSON-RPC envelope invariant: exactly one of result/error.
    pub fn validate(&self) -> Result<(), McpError> {
        if self.jsonrpc != MCP_JSONRPC_VERSION {
            return Err(McpError::invalid(
                McpErrorDetail::UnsupportedProtocolVersion,
            ));
        }
        match (&self.result, &self.error) {
            (Some(_), None) => Ok(()),
            (None, Some(error)) => {
                if error.code == error.kind.json_rpc_code() {
                    Ok(())
                } else {
                    Err(McpError::invalid(McpErrorDetail::MalformedEnvelope))
                }
            }
            _ => Err(McpError::invalid(McpErrorDetail::MalformedEnvelope)),
        }
    }
}

/// Build the response to `initialize`.
#[must_use]
pub fn initialize_result() -> InitializeResult {
    InitializeResult {
        protocol_version: MCP_PROTOCOL_VERSION.to_owned(),
        server_name: MCP_SERVER_NAME.to_owned(),
        server_version: MCP_SERVER_VERSION.to_owned(),
        schema_id: MCP_SERVICE_SCHEMA_ID.to_owned(),
        schema_version: MCP_SERVICE_SCHEMA_VERSION,
        capabilities: McpCapabilities {
            tools: McpToolsCapability::fixed(),
        },
    }
}

/// Build the response to `tools/list` from the explicit read-only whitelist.
#[must_use]
pub fn tools_list_result() -> ToolsListResult {
    ToolsListResult {
        schema_id: MCP_TOOLS_SCHEMA_ID.to_owned(),
        schema_version: MCP_TOOL_SCHEMA_VERSION,
        tools: McpTool::ALL.into_iter().map(McpTool::descriptor).collect(),
    }
}
