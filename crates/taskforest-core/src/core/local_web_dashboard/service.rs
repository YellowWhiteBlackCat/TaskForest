//! Pure local read-only web dashboard service state machine: opt-in
//! enable/disable, session-token lifecycle, request-boundary validation,
//! bounded concurrency, per-request budget, dispatch, redaction/truncation and
//! a bounded audit log (OPS-0917).
//!
//! The service never reads a clock, binds a socket or spawns work. The
//! observation provider is injected, timestamps and elapsed milliseconds are
//! caller-supplied, and every call records one bounded audit entry that holds
//! only the whitelisted route, a target SHA-256 digest, result size, client
//! class and typed outcome.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::config::{
    MAX_WEB_DASHBOARD_CANCEL_AFTER_MS, MAX_WEB_DASHBOARD_CONCURRENT_REQUESTS,
    MAX_WEB_DASHBOARD_REQUEST_TIMEOUT_MS, MIN_WEB_DASHBOARD_CONCURRENT_REQUESTS,
    MIN_WEB_DASHBOARD_REQUEST_TIMEOUT_MS, WEB_DASHBOARD_SERVICE_SCHEMA_VERSION,
    WebDashboardBindAddress, WebDashboardConfig, WebDashboardConfigError, WebDashboardConfigEvent,
    WebDashboardConsentState, WebDashboardSessionToken, negotiate_web_dashboard_schema,
};
use super::error::{WebDashboardError, WebDashboardErrorDetail, WebDashboardFailureKind};
use super::payload::WebDashboardProviderOutcome;
use super::response::{
    WebDashboardResponse, error_response, fit_asset_response, fit_page_response,
};
use super::routes::{
    WebDashboardMethod, WebDashboardQuery, WebDashboardRoute, parse_query_string,
    validate_route_query,
};
use super::security::{
    WebDashboardClientClass, WebDashboardRequestHeaders, classify_client,
    validate_web_dashboard_headers,
};
use crate::core::mcp_service::McpRedactionPolicy;

/// Hard ceiling on a request target (path plus query) in characters.
pub const MAX_WEB_DASHBOARD_REQUEST_TARGET_CHARS: usize = 2048;
/// Hard ceiling on retained audit entries.
pub const MAX_WEB_DASHBOARD_AUDIT_ENTRIES: usize = 256;

/// One received request as handed to the pure evaluator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebDashboardRequest<'a> {
    pub method: &'a str,
    pub target: &'a str,
    pub headers: WebDashboardRequestHeaders<'a>,
    pub schema_version: Option<u32>,
}

impl<'a> WebDashboardRequest<'a> {
    /// Build a request without an explicit schema version.
    #[must_use]
    pub const fn new(
        method: &'a str,
        target: &'a str,
        headers: WebDashboardRequestHeaders<'a>,
    ) -> Self {
        Self {
            method,
            target,
            headers,
            schema_version: None,
        }
    }
}

/// Caller-supplied request context for one `handle_request` call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WebDashboardRequestContext {
    /// Caller-measured elapsed milliseconds since the request started.
    pub elapsed_ms: u64,
    /// Optional scheduled cancellation offset from request start.
    pub cancel_after_ms: Option<u64>,
}

/// Pure per-request timeout/cancellation budget decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebDashboardRequestBudget {
    pub timeout_ms: u64,
    pub cancel_after_ms: Option<u64>,
}

impl WebDashboardRequestBudget {
    /// Construct a clamped budget; timeout is always within the hard bounds.
    #[must_use]
    pub fn new(timeout_ms: u64, cancel_after_ms: Option<u64>) -> Self {
        Self {
            timeout_ms: timeout_ms.clamp(
                MIN_WEB_DASHBOARD_REQUEST_TIMEOUT_MS,
                MAX_WEB_DASHBOARD_REQUEST_TIMEOUT_MS,
            ),
            cancel_after_ms: cancel_after_ms.map(|ms| ms.min(MAX_WEB_DASHBOARD_CANCEL_AFTER_MS)),
        }
    }

    /// Evaluate the budget at `elapsed_ms`. Cancellation wins when it fires no
    /// later than the effective timeout; otherwise reaching the timeout is a
    /// typed timeout. `Ok(())` means the request may proceed.
    pub fn check_at(&self, elapsed_ms: u64) -> Result<(), WebDashboardError> {
        let timeout_ms = self.timeout_ms.clamp(
            MIN_WEB_DASHBOARD_REQUEST_TIMEOUT_MS,
            MAX_WEB_DASHBOARD_REQUEST_TIMEOUT_MS,
        );
        if let Some(cancel_at) = self.cancel_after_ms
            && cancel_at <= timeout_ms
            && elapsed_ms >= cancel_at
        {
            return Err(WebDashboardError::canceled(
                WebDashboardErrorDetail::CancellationRequested,
            ));
        }
        if elapsed_ms >= timeout_ms {
            return Err(WebDashboardError::timeout(
                WebDashboardErrorDetail::RequestTimeout,
            ));
        }
        Ok(())
    }
}

/// One outstanding concurrency slot lease bound to a session generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebDashboardCallLease {
    generation: u64,
}

/// Semaphore-like bounded concurrency tracker with session-generation
/// invalidation (disable cancels every in-flight lease).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebDashboardConcurrencyBudget {
    limit: usize,
    active: usize,
    generation: u64,
}

impl WebDashboardConcurrencyBudget {
    /// Create a tracker with a clamped concurrency limit.
    #[must_use]
    pub fn new(limit: usize) -> Self {
        Self {
            limit: limit.clamp(
                MIN_WEB_DASHBOARD_CONCURRENT_REQUESTS,
                MAX_WEB_DASHBOARD_CONCURRENT_REQUESTS,
            ),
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
        self.limit = limit.clamp(
            MIN_WEB_DASHBOARD_CONCURRENT_REQUESTS,
            MAX_WEB_DASHBOARD_CONCURRENT_REQUESTS,
        );
    }

    /// Try to acquire one concurrency slot; over the limit is a typed
    /// `OverLimit(ConcurrencyLimit)`.
    pub fn try_acquire(&mut self) -> Result<WebDashboardCallLease, WebDashboardError> {
        if self.active >= self.limit {
            return Err(WebDashboardError::over_limit(
                WebDashboardErrorDetail::ConcurrencyLimit,
            ));
        }
        self.active += 1;
        Ok(WebDashboardCallLease {
            generation: self.generation,
        })
    }

    /// Release a lease. A lease from a superseded session generation is a
    /// typed `Canceled(DisabledDuringCall)` instead of silently freeing a slot.
    pub fn release(&mut self, lease: WebDashboardCallLease) -> Result<(), WebDashboardError> {
        if lease.generation != self.generation {
            return Err(WebDashboardError::canceled(
                WebDashboardErrorDetail::DisabledDuringCall,
            ));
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

/// Stable typed outcome recorded for one audited dashboard request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebDashboardAuditOutcome {
    Success,
    Unavailable,
    Disabled,
    Unauthorized,
    InvalidSchema,
    RouteNotFound,
    Timeout,
    OverLimit,
    Denied,
    Transport,
    Canceled,
}

impl WebDashboardAuditOutcome {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Unavailable => "unavailable",
            Self::Disabled => "disabled",
            Self::Unauthorized => "unauthorized",
            Self::InvalidSchema => "invalid_schema",
            Self::RouteNotFound => "route_not_found",
            Self::Timeout => "timeout",
            Self::OverLimit => "over_limit",
            Self::Denied => "denied",
            Self::Transport => "transport",
            Self::Canceled => "canceled",
        }
    }

    /// Fold a typed failure kind into an audit outcome.
    #[must_use]
    pub const fn from_failure(kind: WebDashboardFailureKind) -> Self {
        match kind {
            WebDashboardFailureKind::Disabled => Self::Disabled,
            WebDashboardFailureKind::Unauthorized => Self::Unauthorized,
            WebDashboardFailureKind::InvalidSchema => Self::InvalidSchema,
            WebDashboardFailureKind::RouteNotFound => Self::RouteNotFound,
            WebDashboardFailureKind::Timeout => Self::Timeout,
            WebDashboardFailureKind::OverLimit => Self::OverLimit,
            WebDashboardFailureKind::Denied => Self::Denied,
            WebDashboardFailureKind::Transport => Self::Transport,
            WebDashboardFailureKind::Canceled => Self::Canceled,
        }
    }
}

/// One audit record: time, whitelisted route, target digest, result size,
/// client class and typed outcome. No raw target, query, payload text, session
/// token or credential is ever stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebDashboardAuditEntry {
    pub recorded_at_ms: u64,
    pub route: Option<WebDashboardRoute>,
    pub query_digest_sha256: String,
    pub result_size_bytes: usize,
    pub outcome: WebDashboardAuditOutcome,
    pub client_class: WebDashboardClientClass,
    pub detail: Option<WebDashboardErrorDetail>,
}

/// Bounded audit history; the oldest entries are dropped first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebDashboardAuditLog {
    entries: Vec<WebDashboardAuditEntry>,
    capacity: usize,
}

impl Default for WebDashboardAuditLog {
    fn default() -> Self {
        Self::new(MAX_WEB_DASHBOARD_AUDIT_ENTRIES)
    }
}

impl WebDashboardAuditLog {
    /// Create an audit log with a clamped positive capacity.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: Vec::new(),
            capacity: capacity.clamp(1, MAX_WEB_DASHBOARD_AUDIT_ENTRIES),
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
    pub fn entries(&self) -> &[WebDashboardAuditEntry] {
        &self.entries
    }

    /// Append one entry, dropping the oldest when at capacity.
    pub fn record(&mut self, entry: WebDashboardAuditEntry) {
        if self.entries.len() >= self.capacity {
            let overflow = self.entries.len() + 1 - self.capacity;
            self.entries.drain(..overflow);
        }
        self.entries.push(entry);
    }
}

/// Observable running state of the dashboard (never carries the token).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebDashboardServiceStatus {
    pub enabled: bool,
    pub session_active: bool,
    pub bind: Option<WebDashboardBindAddress>,
    pub started_at_ms: Option<u64>,
    pub active_requests: usize,
    pub max_concurrent_requests: usize,
    pub audit_entries: usize,
}

#[derive(Clone, Debug)]
struct WebDashboardSession {
    started_at_ms: u64,
    token: WebDashboardSessionToken,
}

/// Injected read-only observation provider. Implementations are pure: they
/// return one typed page payload or one typed unavailable state and never
/// perform control actions.
#[derive(Clone, Debug)]
pub struct WebDashboardService {
    config: WebDashboardConfig,
    session: Option<WebDashboardSession>,
    budget: WebDashboardConcurrencyBudget,
    audit: WebDashboardAuditLog,
}

/// Trait implemented by callers supplying the shared observation projection.
pub trait WebDashboardObservationProvider {
    fn observe(
        &self,
        route: WebDashboardRoute,
        query: &WebDashboardQuery,
    ) -> WebDashboardProviderOutcome;
}

struct ParsedTarget {
    route: WebDashboardRoute,
    query: WebDashboardQuery,
}

impl WebDashboardService {
    /// Construct a disabled dashboard from a validated configuration. A
    /// configuration persisted or built as already enabled is refused: the
    /// dashboard only starts through an explicit [`Self::enable`] call.
    pub fn new(config: WebDashboardConfig) -> Result<Self, WebDashboardConfigError> {
        if config.enabled {
            return Err(WebDashboardConfigError::AutoStartForbidden);
        }
        config.validate()?;
        let budget = WebDashboardConcurrencyBudget::new(config.max_concurrent_requests);
        Ok(Self {
            config,
            session: None,
            budget,
            audit: WebDashboardAuditLog::default(),
        })
    }

    /// Current validated configuration (never carries a session token).
    #[must_use]
    pub fn config(&self) -> &WebDashboardConfig {
        &self.config
    }

    /// Observable running state.
    #[must_use]
    pub fn status(&self) -> WebDashboardServiceStatus {
        WebDashboardServiceStatus {
            enabled: self.is_enabled(),
            session_active: self.session.is_some(),
            bind: self.config.bind.clone(),
            started_at_ms: self.session.as_ref().map(|session| session.started_at_ms),
            active_requests: self.budget.active(),
            max_concurrent_requests: self.budget.limit(),
            audit_entries: self.audit.len(),
        }
    }

    /// Whether the dashboard is currently running.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.config.enabled && self.session.is_some()
    }

    /// Bounded audit history.
    #[must_use]
    pub fn audit(&self) -> &WebDashboardAuditLog {
        &self.audit
    }

    /// Record explicit first-run consent; enabling remains a separate step.
    pub fn grant_consent(&mut self, decided_at_ms: u64) -> WebDashboardConfigEvent {
        self.config.consent = WebDashboardConsentState::Granted { decided_at_ms };
        WebDashboardConfigEvent::ConsentGranted { decided_at_ms }
    }

    /// Decline consent immediately and stop any running session.
    pub fn decline_consent(&mut self, decided_at_ms: u64) -> WebDashboardConfigEvent {
        self.config.consent = WebDashboardConsentState::Declined { decided_at_ms };
        self.stop_session();
        WebDashboardConfigEvent::ConsentDeclined { decided_at_ms }
    }

    /// Enable the dashboard explicitly after consent. The bind address and a
    /// fresh bounded [`WebDashboardSessionToken`] are both mandatory.
    /// Re-enabling rotates the session token and invalidates every previous
    /// lease.
    pub fn enable(
        &mut self,
        at_ms: u64,
        token: Option<WebDashboardSessionToken>,
    ) -> Result<WebDashboardConfigEvent, WebDashboardConfigError> {
        match self.config.consent {
            WebDashboardConsentState::Granted { .. } => {}
            WebDashboardConsentState::NotRequested => {
                return Err(WebDashboardConfigError::ConsentRequired);
            }
            WebDashboardConsentState::Declined { .. } => {
                return Err(WebDashboardConfigError::ConsentDeclined);
            }
        }
        if self.config.bind.is_none() {
            return Err(WebDashboardConfigError::MissingBindAddress);
        }
        let Some(token) = token else {
            return Err(WebDashboardConfigError::TokenRequired);
        };
        self.stop_session();
        self.config.enabled = true;
        if let Err(error) = self.config.validate() {
            self.config.enabled = false;
            return Err(error);
        }
        self.budget.set_limit(self.config.max_concurrent_requests);
        self.session = Some(WebDashboardSession {
            started_at_ms: at_ms,
            token,
        });
        Ok(WebDashboardConfigEvent::Enabled { at_ms })
    }

    /// Disable immediately: stops the session, drops the token and cancels
    /// every in-flight lease.
    pub fn disable(&mut self, at_ms: u64) -> WebDashboardConfigEvent {
        self.stop_session();
        WebDashboardConfigEvent::Disabled { at_ms }
    }

    fn stop_session(&mut self) {
        self.config.enabled = false;
        self.session = None;
        self.budget.invalidate_all();
    }

    /// Evaluate one request and return its typed response. Every call records
    /// exactly one bounded audit entry.
    pub fn handle_request(
        &mut self,
        request: &WebDashboardRequest<'_>,
        context: &WebDashboardRequestContext,
        provider: &dyn WebDashboardObservationProvider,
        now_ms: u64,
    ) -> WebDashboardResponse {
        let client_class = classify_client(&request.headers);
        let digest = target_digest(request.target);
        let hint = route_hint(request.target);
        if !self.is_enabled() {
            return self.fail(
                now_ms,
                hint,
                &digest,
                client_class,
                WebDashboardError::disabled(),
            );
        }
        let Some(bind) = self.config.bind.clone() else {
            return self.fail(
                now_ms,
                hint,
                &digest,
                client_class,
                WebDashboardError::disabled(),
            );
        };
        let active_token = self.session.as_ref().map(|session| &session.token);
        if let Err(error) = validate_web_dashboard_headers(&bind, active_token, &request.headers) {
            return self.fail(now_ms, hint, &digest, client_class, error);
        }
        if WebDashboardMethod::parse(request.method).is_none() {
            return self.fail(
                now_ms,
                hint,
                &digest,
                client_class,
                WebDashboardError::denied(WebDashboardErrorDetail::MethodNotAllowed),
            );
        }
        if let Some(found) = request.schema_version
            && !negotiate_web_dashboard_schema(found, WEB_DASHBOARD_SERVICE_SCHEMA_VERSION)
                .is_compatible()
        {
            return self.fail(
                now_ms,
                hint,
                &digest,
                client_class,
                WebDashboardError::invalid(WebDashboardErrorDetail::SchemaVersionUnsupported),
            );
        }
        let parsed = match parse_target(request.target) {
            Ok(parsed) => parsed,
            Err(error) => return self.fail(now_ms, hint, &digest, client_class, error),
        };
        let route = parsed.route;
        let budget =
            WebDashboardRequestBudget::new(self.config.request_timeout_ms, context.cancel_after_ms);
        if let Err(error) = budget.check_at(context.elapsed_ms) {
            return self.fail(now_ms, Some(route), &digest, client_class, error);
        }
        let lease = match self.budget.try_acquire() {
            Ok(lease) => lease,
            Err(error) => return self.fail(now_ms, Some(route), &digest, client_class, error),
        };
        let dispatched = self.dispatch(route, &parsed.query, provider);
        if let Err(error) = self.budget.release(lease) {
            return self.fail(now_ms, Some(route), &digest, client_class, error);
        }
        let (response, outcome) = match dispatched {
            Ok(result) => result,
            Err(error) => return self.fail(now_ms, Some(route), &digest, client_class, error),
        };
        let result_size = response.body.len();
        self.audit.record(WebDashboardAuditEntry {
            recorded_at_ms: now_ms,
            route: Some(route),
            query_digest_sha256: digest,
            result_size_bytes: result_size,
            outcome,
            client_class,
            detail: None,
        });
        response
    }

    fn fail(
        &mut self,
        now_ms: u64,
        route: Option<WebDashboardRoute>,
        digest: &str,
        client_class: WebDashboardClientClass,
        error: WebDashboardError,
    ) -> WebDashboardResponse {
        self.audit.record(WebDashboardAuditEntry {
            recorded_at_ms: now_ms,
            route,
            query_digest_sha256: digest.to_owned(),
            result_size_bytes: 0,
            outcome: WebDashboardAuditOutcome::from_failure(error.kind()),
            client_class,
            detail: error.detail(),
        });
        error_response(error, route)
    }

    fn dispatch(
        &self,
        route: WebDashboardRoute,
        query: &WebDashboardQuery,
        provider: &dyn WebDashboardObservationProvider,
    ) -> Result<(WebDashboardResponse, WebDashboardAuditOutcome), WebDashboardError> {
        if let Some(asset) = route.asset() {
            let response = fit_asset_response(route, asset, self.config.max_output_bytes)?;
            return Ok((response, WebDashboardAuditOutcome::Success));
        }
        let outcome = provider.observe(route, query);
        if let WebDashboardProviderOutcome::Observed { payload } = &outcome
            && payload.route() != route
        {
            return Err(WebDashboardError::invalid(
                WebDashboardErrorDetail::PayloadRouteMismatch,
            ));
        }
        let outcome = match outcome {
            WebDashboardProviderOutcome::Observed { payload } => {
                WebDashboardProviderOutcome::Observed {
                    payload: payload.redacted(McpRedactionPolicy::default()),
                }
            }
            WebDashboardProviderOutcome::Unavailable { state, reason } => {
                WebDashboardProviderOutcome::Unavailable { state, reason }
            }
        };
        let audit_outcome = match &outcome {
            WebDashboardProviderOutcome::Observed { .. } => WebDashboardAuditOutcome::Success,
            WebDashboardProviderOutcome::Unavailable { .. } => {
                WebDashboardAuditOutcome::Unavailable
            }
        };
        let response = fit_page_response(route, outcome, self.config.max_output_bytes)?;
        Ok((response, audit_outcome))
    }
}

fn parse_target(target: &str) -> Result<ParsedTarget, WebDashboardError> {
    if target.is_empty() || !target.starts_with('/') {
        return Err(WebDashboardError::invalid(
            WebDashboardErrorDetail::MalformedRequest,
        ));
    }
    if target.chars().count() > MAX_WEB_DASHBOARD_REQUEST_TARGET_CHARS {
        return Err(WebDashboardError::over_limit(
            WebDashboardErrorDetail::OversizedRequest,
        ));
    }
    let (path, raw_query) = match target.split_once('?') {
        Some((path, raw)) => (path, Some(raw)),
        None => (target, None),
    };
    let route = WebDashboardRoute::parse_path(path)?;
    let params = match raw_query {
        Some(raw) => parse_query_string(raw)?,
        None => Vec::new(),
    };
    let query = validate_route_query(route, &params)?;
    Ok(ParsedTarget { route, query })
}

fn route_hint(target: &str) -> Option<WebDashboardRoute> {
    if target.chars().count() > MAX_WEB_DASHBOARD_REQUEST_TARGET_CHARS {
        return None;
    }
    let path = target.split_once('?').map_or(target, |(path, _)| path);
    WebDashboardRoute::parse_path(path).ok()
}

fn target_digest(target: &str) -> String {
    let bounded: String = target
        .chars()
        .take(MAX_WEB_DASHBOARD_REQUEST_TARGET_CHARS)
        .collect();
    Sha256::digest(bounded.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
