//! Local read-only MCP server contract (OPS-0910, ADR-067).
//!
//! This module is the pure, platform-neutral owner of the local read-only MCP
//! service: typed configuration with default-off, explicit-consent semantics;
//! a stdio-first transport with an optional loopback-only endpoint and a
//! mandatory per-session bearer token; an explicit versioned whitelist of
//! read-only tools that exposes no write, control, remote, shell, file-write
//! or credential tool at all; JSON-RPC 2.0 protocol envelopes; bounded
//! argument validation, concurrency, request timeout, cancellation and output
//! size; default-deny redaction of every tool payload; and a bounded audit
//! log that records only timestamps, whitelisted tool names, argument digests,
//! result sizes and typed outcomes.
//!
//! Nothing here performs I/O, binds a socket, spawns a process, reads a clock
//! or uses `unsafe`. Framing helpers are pure functions, the observation
//! provider is injected, and every timestamp is caller-supplied.
//!
//! # Module map
//!
//! * [`config`] — default-off configuration, consent, loopback endpoint,
//!   session token and schema-version negotiation.
//! * [`protocol`] — JSON-RPC 2.0 request/response envelopes, typed failures,
//!   capability publication and result models.
//! * [`tools`] — explicit read-only tool whitelist, versioned schemas and
//!   argument validation.
//! * [`payload`] — bounded typed observation payloads and typed unavailable
//!   states.
//! * [`redaction`] — default-deny payload redaction policy.
//! * [`framing`] — pure newline-delimited JSON framing and loopback request
//!   security validation.
//! * [`service`] — service state machine, concurrency budget, request budget,
//!   dispatch and bounded audit log.

mod config;
mod framing;
mod payload;
mod protocol;
mod redaction;
mod service;
mod tools;

pub use config::{
    DEFAULT_MCP_CONCURRENT_REQUESTS, DEFAULT_MCP_OUTPUT_BYTES, DEFAULT_MCP_REQUEST_TIMEOUT_MS,
    LoopbackEndpoint, MAX_MCP_CANCEL_AFTER_MS, MAX_MCP_CONCURRENT_REQUESTS, MAX_MCP_OUTPUT_BYTES,
    MAX_MCP_REQUEST_TIMEOUT_MS, MAX_MCP_TOKEN_BYTES, MCP_CONFIG_SCHEMA_ID,
    MCP_CONFIG_SCHEMA_VERSION, MCP_MIN_COMPATIBLE_SCHEMA_VERSION, MCP_SERVICE_SCHEMA_ID,
    MCP_SERVICE_SCHEMA_VERSION, MCP_TOOL_SCHEMA_VERSION, MCP_TOOLS_SCHEMA_ID,
    MIN_MCP_CONCURRENT_REQUESTS, MIN_MCP_OUTPUT_BYTES, MIN_MCP_REQUEST_TIMEOUT_MS,
    MIN_MCP_TOKEN_BYTES, McpConfigError, McpConfigEvent, McpConsentState, McpSchemaCompatibility,
    McpServiceConfig, McpTransport, PersistedMcpServiceConfig, SessionToken, negotiate_mcp_schema,
};
pub use framing::{
    LoopbackRequestHeaders, MAX_MCP_FRAME_BYTES, decode_frame, encode_frame,
    validate_loopback_headers,
};
pub use payload::{
    HealthFindingRow, HealthPayload, HistoryPayload, HistoryPoint, MAX_MCP_HISTORY_POINTS,
    MAX_MCP_RESULT_ROWS, McpProviderOutcome, McpUnavailableReason, ProcessDetailPayload,
    ProcessListPayload, ProcessRow, RuleRow, RuleStatusPayload, ServiceListPayload, ServiceRow,
    SnapshotPayload, StartupListPayload, StartupRow, ToolPayload,
};
pub use protocol::{
    InitializeResult, JsonRpcId, MAX_MCP_ID_CHARS, MCP_JSONRPC_VERSION, MCP_PROTOCOL_VERSION,
    MCP_SERVER_NAME, MCP_SERVER_VERSION, McpCapabilities, McpError, McpErrorDetail, McpErrorObject,
    McpFailureKind, McpMethod, McpRequest, McpResponse, McpResult, McpToolOutcome,
    McpToolsCapability, ToolsCallResult, ToolsListResult, initialize_result, tools_list_result,
};
pub use redaction::{
    MAX_MCP_FIELD_CHARS, MAX_MCP_REDACTION_INPUT_CHARS, McpRedactionPolicy,
    REDACTED_ARGS_PLACEHOLDER, REDACTED_FAIL_CLOSED_PLACEHOLDER, REDACTED_HOST_PLACEHOLDER,
    REDACTED_IPV4_PLACEHOLDER, REDACTED_IPV6_PLACEHOLDER, REDACTED_MAC_PLACEHOLDER,
    REDACTED_SECRET_PLACEHOLDER, REDACTED_USER_PLACEHOLDER,
};
pub use service::{
    MAX_MCP_AUDIT_ENTRIES, McpAuditEntry, McpAuditLog, McpAuditOutcome, McpCallLease,
    McpConcurrencyBudget, McpObservationProvider, McpRequestBudget, McpRequestContext, McpService,
    McpServiceStatus,
};
pub use tools::{
    DEFAULT_MCP_LIMIT, MAX_MCP_FILTER_CHARS, MAX_MCP_HISTORY_LIMIT, MAX_MCP_PARAMS_BYTES,
    MAX_MCP_PROCESS_LIMIT, MAX_MCP_TOOL_NAME_CHARS, McpArgumentSchema, McpArgumentSpec, McpTool,
    McpToolArguments, McpToolDescriptor, validate_tool_call,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_mcp_service_tests.rs"]
mod tests;
