//! Pure MCP service state machine: opt-in enable/disable, session-token
//! authorization, bounded concurrency, per-request budget, dispatch, payload
//! redaction/truncation and a bounded audit log (OPS-0910).
//!
//! The service never reads a clock, binds a socket or spawns work. The
//! observation provider is injected, timestamps and elapsed milliseconds are
//! caller-supplied, and every call records one bounded audit entry that holds
//! only the tool, argument SHA-256 digest, result size and typed outcome.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::config::{
    MAX_MCP_CANCEL_AFTER_MS, MAX_MCP_CONCURRENT_REQUESTS, MAX_MCP_OUTPUT_BYTES,
    MAX_MCP_REQUEST_TIMEOUT_MS, MCP_TOOL_SCHEMA_VERSION, MIN_MCP_CONCURRENT_REQUESTS,
    MIN_MCP_OUTPUT_BYTES, MIN_MCP_REQUEST_TIMEOUT_MS, McpConfigError, McpConfigEvent,
    McpConsentState, McpServiceConfig, McpTransport, SessionToken,
};
use super::framing::{LoopbackRequestHeaders, validate_loopback_headers};
use super::payload::{McpProviderOutcome, ToolPayload};
use super::protocol::{
    JsonRpcId, McpError, McpErrorDetail, McpFailureKind, McpMethod, McpRequest, McpResponse,
    McpResult, McpToolOutcome, ToolsCallResult, initialize_result, tools_list_result,
};
use super::redaction::McpRedactionPolicy;
use super::tools::{McpTool, McpToolArguments, validate_tool_call};

/// Hard ceiling on retained audit entries.
pub const MAX_MCP_AUDIT_ENTRIES: usize = 256;

/// Injected read-only observation provider. Implementations are pure: they
/// return one typed payload or one typed unavailable state and never perform
/// control actions.
pub trait McpObservationProvider {
    fn observe(&self, tool: McpTool, arguments: &McpToolArguments) -> McpProviderOutcome;
}

/// Caller-supplied request context for one `handle_request` call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct McpRequestContext<'a> {
    /// Caller-measured elapsed milliseconds since the request started.
    pub elapsed_ms: u64,
    /// Optional scheduled cancellation offset from request start.
    pub cancel_after_ms: Option<u64>,
    /// Loopback request headers; ignored on the stdio transport.
    pub headers: Option<LoopbackRequestHeaders<'a>>,
}

/// Pure per-request timeout/cancellation budget decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct McpRequestBudget {
    pub timeout_ms: u64,
    pub cancel_after_ms: Option<u64>,
}

impl McpRequestBudget {
    /// Construct a clamped budget; timeout is always within the hard bounds.
    #[must_use]
    pub fn new(timeout_ms: u64, cancel_after_ms: Option<u64>) -> Self {
        Self {
            timeout_ms: timeout_ms.clamp(MIN_MCP_REQUEST_TIMEOUT_MS, MAX_MCP_REQUEST_TIMEOUT_MS),
            cancel_after_ms: cancel_after_ms.map(|ms| ms.min(MAX_MCP_CANCEL_AFTER_MS)),
        }
    }

    /// Evaluate the budget at `elapsed_ms`. Cancellation wins when it fires no
    /// later than the effective timeout; otherwise reaching the timeout is a
    /// typed timeout. `Ok(())` means the request may proceed.
    pub fn check_at(&self, elapsed_ms: u64) -> Result<(), McpError> {
        let timeout_ms = self
            .timeout_ms
            .clamp(MIN_MCP_REQUEST_TIMEOUT_MS, MAX_MCP_REQUEST_TIMEOUT_MS);
        if let Some(cancel_at) = self.cancel_after_ms
            && cancel_at <= timeout_ms
            && elapsed_ms >= cancel_at
        {
            return Err(McpError::canceled(McpErrorDetail::CancellationRequested));
        }
        if elapsed_ms >= timeout_ms {
            return Err(McpError::timeout(McpErrorDetail::RequestTimeout));
        }
        Ok(())
    }
}

/// One outstanding concurrency slot lease bound to a session generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct McpCallLease {
    generation: u64,
}

/// Semaphore-like bounded concurrency tracker with session-generation
/// invalidation (disable cancels every in-flight lease).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpConcurrencyBudget {
    limit: usize,
    active: usize,
    generation: u64,
}

impl McpConcurrencyBudget {
    /// Create a tracker with a clamped concurrency limit.
    #[must_use]
    pub fn new(limit: usize) -> Self {
        Self {
            limit: limit.clamp(MIN_MCP_CONCURRENT_REQUESTS, MAX_MCP_CONCURRENT_REQUESTS),
            active: 0,
            generation: 0,
        }
    }

    /// Configured concurrency limit.
    #[must_use]
    pub const fn limit(&self) -> usize {
        self.limit
    }

    /// Currently active leases.
    #[must_use]
    pub const fn active(&self) -> usize {
        self.active
    }

    /// Current session generation.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Replace the concurrency limit (clamped) without touching lease state.
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit.clamp(MIN_MCP_CONCURRENT_REQUESTS, MAX_MCP_CONCURRENT_REQUESTS);
    }

    /// Try to acquire one concurrency slot; over the limit is a typed
    /// `OverLimit(ConcurrencyLimit)`.
    pub fn try_acquire(&mut self) -> Result<McpCallLease, McpError> {
        if self.active >= self.limit {
            return Err(McpError::over_limit(McpErrorDetail::ConcurrencyLimit));
        }
        self.active += 1;
        Ok(McpCallLease {
            generation: self.generation,
        })
    }

    /// Release a lease. A lease from a superseded session generation is a
    /// typed `Canceled(DisabledDuringCall)` instead of silently freeing a slot.
    pub fn release(&mut self, lease: McpCallLease) -> Result<(), McpError> {
        if lease.generation != self.generation {
            return Err(McpError::canceled(McpErrorDetail::DisabledDuringCall));
        }
        self.active = self.active.saturating_sub(1);
        Ok(())
    }

    /// Invalidate every outstanding lease (disable path); returns how many
    /// in-flight calls were canceled and advances the session generation.
    pub fn invalidate_all(&mut self) -> usize {
        let canceled = self.active;
        self.active = 0;
        self.generation = self.generation.wrapping_add(1);
        canceled
    }
}

/// Stable typed outcome recorded for one audited MCP call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpAuditOutcome {
    Success,
    Unavailable,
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

impl McpAuditOutcome {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Unavailable => "unavailable",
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

    /// Fold a typed failure kind into an audit outcome.
    #[must_use]
    pub const fn from_failure(kind: McpFailureKind) -> Self {
        match kind {
            McpFailureKind::Disabled => Self::Disabled,
            McpFailureKind::Unauthorized => Self::Unauthorized,
            McpFailureKind::InvalidSchema => Self::InvalidSchema,
            McpFailureKind::ToolNotFound => Self::ToolNotFound,
            McpFailureKind::MethodNotFound => Self::MethodNotFound,
            McpFailureKind::Timeout => Self::Timeout,
            McpFailureKind::OverLimit => Self::OverLimit,
            McpFailureKind::Denied => Self::Denied,
            McpFailureKind::Transport => Self::Transport,
            McpFailureKind::Canceled => Self::Canceled,
        }
    }
}

/// One audit record: time, method, whitelisted tool, argument digest, result
/// size and typed outcome. No raw argument, tool name outside the whitelist,
/// payload text, session token or credential is ever stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpAuditEntry {
    pub recorded_at_ms: u64,
    pub method: McpMethod,
    pub tool: Option<McpTool>,
    pub argument_digest_sha256: String,
    pub result_size_bytes: usize,
    pub outcome: McpAuditOutcome,
    pub detail: Option<McpErrorDetail>,
}

/// Bounded audit history; the oldest entries are dropped first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpAuditLog {
    entries: Vec<McpAuditEntry>,
    capacity: usize,
}

impl Default for McpAuditLog {
    fn default() -> Self {
        Self::new(MAX_MCP_AUDIT_ENTRIES)
    }
}

impl McpAuditLog {
    /// Create an audit log with a clamped positive capacity.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: Vec::new(),
            capacity: capacity.clamp(1, MAX_MCP_AUDIT_ENTRIES),
        }
    }

    /// Maximum retained entries.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Retained entry count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no entry has been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Retained entries, oldest first.
    #[must_use]
    pub fn entries(&self) -> &[McpAuditEntry] {
        &self.entries
    }

    /// Append one entry, dropping the oldest when at capacity.
    pub fn record(&mut self, entry: McpAuditEntry) {
        if self.entries.len() >= self.capacity {
            let overflow = self.entries.len() + 1 - self.capacity;
            self.entries.drain(..overflow);
        }
        self.entries.push(entry);
    }
}

/// Observable running state of the MCP service (never carries the token).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServiceStatus {
    pub enabled: bool,
    pub transport: McpTransport,
    pub session_active: bool,
    pub started_at_ms: Option<u64>,
    pub active_requests: usize,
    pub max_concurrent_requests: usize,
    pub audit_entries: usize,
}

#[derive(Clone, Debug)]
struct McpSession {
    started_at_ms: u64,
    token: Option<SessionToken>,
}

/// Pure local read-only MCP service state machine.
#[derive(Clone, Debug)]
pub struct McpService {
    config: McpServiceConfig,
    session: Option<McpSession>,
    budget: McpConcurrencyBudget,
    audit: McpAuditLog,
}

impl McpService {
    /// Construct a disabled service from a validated configuration. A
    /// configuration persisted or built as already enabled is refused: the
    /// service only starts through an explicit [`Self::enable`] call.
    pub fn new(config: McpServiceConfig) -> Result<Self, McpConfigError> {
        if config.enabled {
            return Err(McpConfigError::AutoStartForbidden);
        }
        config.validate()?;
        let budget = McpConcurrencyBudget::new(config.max_concurrent_requests);
        Ok(Self {
            config,
            session: None,
            budget,
            audit: McpAuditLog::default(),
        })
    }

    /// Current validated configuration (never carries a session token).
    #[must_use]
    pub fn config(&self) -> &McpServiceConfig {
        &self.config
    }

    /// Observable running state.
    #[must_use]
    pub fn status(&self) -> McpServiceStatus {
        McpServiceStatus {
            enabled: self.config.enabled && self.session.is_some(),
            transport: self.config.transport,
            session_active: self.session.is_some(),
            started_at_ms: self.session.as_ref().map(|session| session.started_at_ms),
            active_requests: self.budget.active(),
            max_concurrent_requests: self.budget.limit(),
            audit_entries: self.audit.len(),
        }
    }

    /// Whether the service is currently running.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.config.enabled && self.session.is_some()
    }

    /// Bounded audit history.
    #[must_use]
    pub fn audit(&self) -> &McpAuditLog {
        &self.audit
    }

    /// Record explicit first-run consent; enabling remains a separate step.
    pub fn grant_consent(&mut self, decided_at_ms: u64) -> McpConfigEvent {
        self.config.consent = McpConsentState::Granted { decided_at_ms };
        McpConfigEvent::ConsentGranted { decided_at_ms }
    }

    /// Decline consent immediately and stop any running session.
    pub fn decline_consent(&mut self, decided_at_ms: u64) -> McpConfigEvent {
        self.config.consent = McpConsentState::Declined { decided_at_ms };
        self.stop_session();
        McpConfigEvent::ConsentDeclined { decided_at_ms }
    }

    /// Enable the service explicitly after consent. Loopback requires a fresh
    /// bounded [`SessionToken`]; stdio refuses one. Re-enabling rotates the
    /// session token and invalidates every previous lease.
    pub fn enable(
        &mut self,
        at_ms: u64,
        token: Option<SessionToken>,
    ) -> Result<McpConfigEvent, McpConfigError> {
        match self.config.consent {
            McpConsentState::Granted { .. } => {}
            McpConsentState::NotRequested => return Err(McpConfigError::ConsentRequired),
            McpConsentState::Declined { .. } => return Err(McpConfigError::ConsentDeclined),
        }
        match self.config.transport {
            McpTransport::Stdio => {
                if token.is_some() {
                    return Err(McpConfigError::UnexpectedSessionToken);
                }
            }
            McpTransport::Loopback => {
                if token.is_none() {
                    return Err(McpConfigError::TokenRequired);
                }
            }
        }
        self.stop_session();
        self.config.enabled = true;
        if let Err(error) = self.config.validate() {
            self.config.enabled = false;
            return Err(error);
        }
        self.budget.set_limit(self.config.max_concurrent_requests);
        self.session = Some(McpSession {
            started_at_ms: at_ms,
            token,
        });
        Ok(McpConfigEvent::Enabled { at_ms })
    }

    /// Disable immediately: stops the session, drops the token and cancels
    /// every in-flight lease.
    pub fn disable(&mut self, at_ms: u64) -> McpConfigEvent {
        self.stop_session();
        McpConfigEvent::Disabled { at_ms }
    }

    fn stop_session(&mut self) {
        self.config.enabled = false;
        self.session = None;
        self.budget.invalidate_all();
    }

    /// Handle one validated JSON-RPC request and return its typed response.
    /// Every call records exactly one bounded audit entry.
    pub fn handle_request(
        &mut self,
        request: &McpRequest,
        context: &McpRequestContext<'_>,
        provider: &dyn McpObservationProvider,
        now_ms: u64,
    ) -> McpResponse {
        let method = request.method;
        let tool_hint = request.tool_hint();
        let digest = argument_digest(&request.params);
        let id = request.id.clone();
        if !self.is_enabled() {
            return self.fail_response(
                now_ms,
                method,
                tool_hint,
                &digest,
                id,
                McpError::disabled(),
            );
        }
        if self.config.transport == McpTransport::Loopback {
            let endpoint = self.config.loopback.as_ref();
            let active_token = self
                .session
                .as_ref()
                .and_then(|session| session.token.as_ref());
            let authorized = match (endpoint, context.headers.as_ref()) {
                (Some(endpoint), Some(headers)) => {
                    validate_loopback_headers(endpoint, active_token, headers)
                }
                (None, _) => Err(McpError::denied(McpErrorDetail::TransportNotAllowed)),
                (Some(_), None) => Err(McpError::unauthorized(McpErrorDetail::TokenMissing)),
            };
            if let Err(error) = authorized {
                return self.fail_response(now_ms, method, tool_hint, &digest, id, error);
            }
        }
        let budget = McpRequestBudget::new(self.config.request_timeout_ms, context.cancel_after_ms);
        if let Err(error) = budget.check_at(context.elapsed_ms) {
            return self.fail_response(now_ms, method, tool_hint, &digest, id, error);
        }
        let lease = match self.budget.try_acquire() {
            Ok(lease) => lease,
            Err(error) => {
                return self.fail_response(now_ms, method, tool_hint, &digest, id, error);
            }
        };
        let dispatched = self.dispatch(request, provider);
        if let Err(error) = self.budget.release(lease) {
            return self.fail_response(now_ms, method, tool_hint, &digest, id, error);
        }
        let result = match dispatched {
            Ok(result) => result,
            Err(error) => {
                return self.fail_response(now_ms, method, tool_hint, &digest, id, error);
            }
        };
        let result_size = match serialize_result_len(&result) {
            Ok(size) => size,
            Err(error) => {
                return self.fail_response(now_ms, method, tool_hint, &digest, id, error);
            }
        };
        let (tool, outcome) = match &result {
            McpResult::ToolsCall(call) => (
                Some(call.tool),
                if matches!(&call.outcome, McpToolOutcome::Unavailable { .. }) {
                    McpAuditOutcome::Unavailable
                } else {
                    McpAuditOutcome::Success
                },
            ),
            McpResult::Initialize(_) | McpResult::ToolsList(_) => (None, McpAuditOutcome::Success),
        };
        self.audit.record(McpAuditEntry {
            recorded_at_ms: now_ms,
            method,
            tool,
            argument_digest_sha256: digest,
            result_size_bytes: result_size,
            outcome,
            detail: None,
        });
        McpResponse::success(id, result)
    }

    fn fail_response(
        &mut self,
        now_ms: u64,
        method: McpMethod,
        tool: Option<McpTool>,
        digest: &str,
        id: JsonRpcId,
        error: McpError,
    ) -> McpResponse {
        self.audit.record(McpAuditEntry {
            recorded_at_ms: now_ms,
            method,
            tool,
            argument_digest_sha256: digest.to_owned(),
            result_size_bytes: 0,
            outcome: McpAuditOutcome::from_failure(error.kind()),
            detail: error.detail(),
        });
        McpResponse::failure(id, error)
    }

    fn dispatch(
        &self,
        request: &McpRequest,
        provider: &dyn McpObservationProvider,
    ) -> Result<McpResult, McpError> {
        match request.method {
            McpMethod::Initialize => {
                ensure_object_or_null(&request.params)?;
                Ok(McpResult::Initialize(initialize_result()))
            }
            McpMethod::ToolsList => {
                ensure_object_or_null(&request.params)?;
                Ok(McpResult::ToolsList(tools_list_result()))
            }
            McpMethod::ToolsCall => self.dispatch_tool_call(&request.params, provider),
        }
    }

    fn dispatch_tool_call(
        &self,
        params: &Value,
        provider: &dyn McpObservationProvider,
    ) -> Result<McpResult, McpError> {
        let (tool, arguments) = validate_tool_call(params)?;
        let outcome = match provider.observe(tool, &arguments) {
            McpProviderOutcome::Observed { payload } => {
                if payload.tool() != tool {
                    return Err(McpError::invalid(McpErrorDetail::PayloadToolMismatch));
                }
                let payload = payload.redacted(McpRedactionPolicy::default());
                McpToolOutcome::Observed { payload }
            }
            McpProviderOutcome::Unavailable { state, reason } => {
                McpToolOutcome::Unavailable { state, reason }
            }
        };
        let result = fit_tool_result(tool, outcome, self.config.max_output_bytes)?;
        Ok(McpResult::ToolsCall(result))
    }
}

fn ensure_object_or_null(params: &Value) -> Result<(), McpError> {
    match params {
        Value::Null | Value::Object(_) => Ok(()),
        _ => Err(McpError::invalid(McpErrorDetail::InvalidArgument)),
    }
}

fn argument_digest(params: &Value) -> String {
    let bytes = serde_json::to_vec(params).unwrap_or_default();
    hex_digest(Sha256::digest(&bytes))
}

fn hex_digest(digest: impl AsRef<[u8]>) -> String {
    digest
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn serialize_result_len(result: &McpResult) -> Result<usize, McpError> {
    serde_json::to_vec(result)
        .map(|bytes| bytes.len())
        .map_err(|_| McpError::transport(McpErrorDetail::MalformedFrame))
}

#[derive(Serialize)]
struct ToolResultProbe<'a> {
    schema_id: &'a str,
    schema_version: u32,
    tool: McpTool,
    outcome: &'a McpToolOutcome,
    redaction: McpRedactionPolicy,
}

fn probe_tool_result_len(tool: McpTool, outcome: &McpToolOutcome) -> Result<usize, McpError> {
    let probe = ToolResultProbe {
        schema_id: tool.schema_id(),
        schema_version: MCP_TOOL_SCHEMA_VERSION,
        tool,
        outcome,
        redaction: McpRedactionPolicy::default(),
    };
    serde_json::to_vec(&probe)
        .map(|bytes| bytes.len())
        .map_err(|_| McpError::transport(McpErrorDetail::MalformedFrame))
}

#[derive(Serialize)]
struct ObservedResultProbe<'a> {
    schema_id: &'a str,
    schema_version: u32,
    tool: McpTool,
    outcome: ObservedOutcomeProbe<'a>,
    redaction: McpRedactionPolicy,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum ObservedOutcomeProbe<'a> {
    Observed { payload: &'a ToolPayload },
}

fn probe_observed_len(tool: McpTool, payload: &ToolPayload) -> Result<usize, McpError> {
    let probe = ObservedResultProbe {
        schema_id: tool.schema_id(),
        schema_version: MCP_TOOL_SCHEMA_VERSION,
        tool,
        outcome: ObservedOutcomeProbe::Observed { payload },
        redaction: McpRedactionPolicy::default(),
    };
    serde_json::to_vec(&probe)
        .map(|bytes| bytes.len())
        .map_err(|_| McpError::transport(McpErrorDetail::MalformedFrame))
}

fn fit_tool_result(
    tool: McpTool,
    mut outcome: McpToolOutcome,
    max_bytes: usize,
) -> Result<ToolsCallResult, McpError> {
    let cap = max_bytes.clamp(MIN_MCP_OUTPUT_BYTES, MAX_MCP_OUTPUT_BYTES);
    let mut size = probe_tool_result_len(tool, &outcome)?;
    if size > cap
        && let McpToolOutcome::Observed { payload } = &mut outcome
    {
        let mut keep = payload.row_count();
        while size > cap && keep > 0 {
            keep /= 2;
            payload.truncate_rows(keep);
            size = probe_observed_len(tool, payload)?;
        }
    }
    if size > cap {
        return Err(McpError::over_limit(McpErrorDetail::OutputLimit));
    }
    Ok(ToolsCallResult {
        schema_id: tool.schema_id().to_owned(),
        schema_version: MCP_TOOL_SCHEMA_VERSION,
        tool,
        outcome,
        redaction: McpRedactionPolicy::default(),
    })
}
