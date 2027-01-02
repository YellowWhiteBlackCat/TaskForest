//! Local read-only web dashboard contract (OPS-0917, ADR-067).
//!
//! This module is the pure, platform-neutral owner of the optional local
//! read-only web dashboard: typed configuration that is disabled by default and
//! requires explicit consent to enable; a loopback-only bind address accepting
//! only `127.0.0.1` or `::1` on an explicitly chosen non-privileged port; a
//! mandatory bounded per-session token that is never serialized, logged or
//! audited; Host/Origin/CSRF/same-site validation with deny-by-default CORS;
//! an explicit read-only route whitelist (snapshot, history, health pages plus
//! audited embedded static assets) that exposes no write, control, shell,
//! process-control or service-control route at all; bounded query, request and
//! response models; default-deny payload redaction that keeps missing values
//! typed instead of zero; a pure request evaluator with timeout, concurrency,
//! cancellation and output-size bounds; and a bounded audit log recording only
//! time, route token, target digest, result size, client class and outcome.
//!
//! Nothing here performs I/O, binds a socket, spawns a thread or process, reads
//! a clock or uses `unsafe`. The observation provider is injected and every
//! timestamp is caller-supplied.
//!
//! # Module map
//!
//! * [`config`] — default-off configuration, consent, loopback bind address,
//!   session token and schema-version negotiation.
//! * [`error`] — typed failures and fixed leak-free wire error objects.
//! * [`routes`] — read-only route whitelist, query validation and audited
//!   embedded static asset descriptors.
//! * [`security`] — Host/Origin/CSRF/same-site/CORS request-boundary checks.
//! * [`payload`] — bounded typed observation payloads and redaction.
//! * [`response`] — security headers, page rendering and bounded result fitting.
//! * [`service`] — service state machine, concurrency budget, request budget,
//!   dispatch and bounded audit log.

mod config;
mod error;
mod payload;
mod response;
mod routes;
mod security;
mod service;

pub use config::{
    DEFAULT_WEB_DASHBOARD_CONCURRENT_REQUESTS, DEFAULT_WEB_DASHBOARD_OUTPUT_BYTES,
    DEFAULT_WEB_DASHBOARD_REQUEST_TIMEOUT_MS, MAX_WEB_DASHBOARD_CANCEL_AFTER_MS,
    MAX_WEB_DASHBOARD_CONCURRENT_REQUESTS, MAX_WEB_DASHBOARD_OUTPUT_BYTES, MAX_WEB_DASHBOARD_PORT,
    MAX_WEB_DASHBOARD_REQUEST_TIMEOUT_MS, MAX_WEB_DASHBOARD_TOKEN_BYTES,
    MIN_WEB_DASHBOARD_CONCURRENT_REQUESTS, MIN_WEB_DASHBOARD_OUTPUT_BYTES, MIN_WEB_DASHBOARD_PORT,
    MIN_WEB_DASHBOARD_REQUEST_TIMEOUT_MS, MIN_WEB_DASHBOARD_TOKEN_BYTES,
    PersistedWebDashboardConfig, WEB_DASHBOARD_CONFIG_SCHEMA_ID,
    WEB_DASHBOARD_CONFIG_SCHEMA_VERSION, WEB_DASHBOARD_MIN_COMPATIBLE_SCHEMA_VERSION,
    WEB_DASHBOARD_ROUTE_SCHEMA_VERSION, WEB_DASHBOARD_ROUTES_SCHEMA_ID,
    WEB_DASHBOARD_SERVICE_SCHEMA_ID, WEB_DASHBOARD_SERVICE_SCHEMA_VERSION, WebDashboardBindAddress,
    WebDashboardConfig, WebDashboardConfigError, WebDashboardConfigEvent, WebDashboardConsentState,
    WebDashboardSchemaCompatibility, WebDashboardSessionToken, negotiate_web_dashboard_schema,
};
pub use error::{
    WebDashboardError, WebDashboardErrorDetail, WebDashboardErrorObject, WebDashboardFailureKind,
};
pub use payload::{
    HealthPagePayload, HistoryPagePayload, SnapshotPagePayload, WebDashboardHealthFindingRow,
    WebDashboardHistoryPoint, WebDashboardPagePayload, WebDashboardProcessRow,
    WebDashboardProviderOutcome, WebDashboardUnavailableReason,
};
pub use response::{
    WEB_DASHBOARD_CACHE_CONTROL, WEB_DASHBOARD_CONTENT_SECURITY_POLICY,
    WEB_DASHBOARD_CONTENT_TYPE_OPTIONS, WEB_DASHBOARD_CROSS_ORIGIN_RESOURCE_POLICY,
    WEB_DASHBOARD_FRAME_OPTIONS, WEB_DASHBOARD_REFERRER_POLICY, WebDashboardPageDocument,
    WebDashboardResponse, WebDashboardResponseHeaders,
};
pub use routes::{
    DEFAULT_WEB_DASHBOARD_HISTORY_LIMIT, MAX_WEB_DASHBOARD_ASSET_BYTES,
    MAX_WEB_DASHBOARD_HISTORY_POINTS, MAX_WEB_DASHBOARD_PATH_CHARS, MAX_WEB_DASHBOARD_QUERY_BYTES,
    MAX_WEB_DASHBOARD_QUERY_NAME_CHARS, MAX_WEB_DASHBOARD_QUERY_PARAMS,
    MAX_WEB_DASHBOARD_QUERY_VALUE_CHARS, MAX_WEB_DASHBOARD_ROWS, WEB_DASHBOARD_ASSET_CONTENT_TYPES,
    WEB_DASHBOARD_ERROR_CONTENT_TYPE, WEB_DASHBOARD_PAGE_CONTENT_TYPE, WEB_DASHBOARD_SCRIPT_BODY,
    WEB_DASHBOARD_STYLESHEET_BODY, WebDashboardAsset, WebDashboardAssetDescriptor,
    WebDashboardHistoryQuery, WebDashboardMethod, WebDashboardQuery, WebDashboardQueryParam,
    WebDashboardRoute, WebDashboardRouteDescriptor, parse_query_string, route_registry,
    validate_route_query,
};
pub use security::{
    WEB_DASHBOARD_CSRF_HEADER, WEB_DASHBOARD_SESSION_COOKIE, WebDashboardClientClass,
    WebDashboardRequestHeaders, authenticate_session_token, classify_client, is_loopback_authority,
    is_same_origin, validate_csrf_token, validate_host, validate_origin_and_cors,
    validate_web_dashboard_headers,
};
pub use service::{
    MAX_WEB_DASHBOARD_AUDIT_ENTRIES, MAX_WEB_DASHBOARD_REQUEST_TARGET_CHARS,
    WebDashboardAuditEntry, WebDashboardAuditLog, WebDashboardAuditOutcome, WebDashboardCallLease,
    WebDashboardConcurrencyBudget, WebDashboardObservationProvider, WebDashboardRequest,
    WebDashboardRequestBudget, WebDashboardRequestContext, WebDashboardService,
    WebDashboardServiceStatus,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_local_web_dashboard_tests.rs"]
mod tests;
