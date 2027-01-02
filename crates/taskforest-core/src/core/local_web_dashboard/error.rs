//! Typed failures for the local read-only web dashboard (OPS-0917).
//!
//! Every failure carries a fixed static message and a fixed machine detail
//! token; no raw request value, header, path, query, or session token can
//! enter an error payload.

use serde::{Deserialize, Serialize};

/// Structured failure kind; every variant is a distinct machine outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebDashboardFailureKind {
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

impl WebDashboardFailureKind {
    /// Every failure kind, in declaration order.
    pub const ALL: [Self; 9] = [
        Self::Disabled,
        Self::Unauthorized,
        Self::InvalidSchema,
        Self::RouteNotFound,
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
            Self::RouteNotFound => "route_not_found",
            Self::Timeout => "timeout",
            Self::OverLimit => "over_limit",
            Self::Denied => "denied",
            Self::Transport => "transport",
            Self::Canceled => "canceled",
        }
    }

    /// HTTP status code paired with this failure kind.
    #[must_use]
    pub const fn http_status(self) -> u16 {
        match self {
            Self::Disabled => 503,
            Self::Unauthorized => 401,
            Self::InvalidSchema => 400,
            Self::RouteNotFound => 404,
            Self::Timeout => 408,
            Self::OverLimit => 413,
            Self::Denied => 403,
            Self::Transport => 500,
            Self::Canceled => 409,
        }
    }

    /// Fixed non-sensitive error message.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Disabled => "web dashboard is disabled",
            Self::Unauthorized => "web dashboard request is not authorized",
            Self::InvalidSchema => "web dashboard request schema is invalid",
            Self::RouteNotFound => "web dashboard route was not found",
            Self::Timeout => "web dashboard request timed out",
            Self::OverLimit => "web dashboard request exceeded a bound",
            Self::Denied => "web dashboard request was denied",
            Self::Transport => "web dashboard transport error",
            Self::Canceled => "web dashboard request was canceled",
        }
    }
}

/// Fixed machine detail code for a failure; never contains request data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebDashboardErrorDetail {
    TokenMissing,
    TokenInvalid,
    TokenRetired,
    HostNotAllowed,
    OriginNotAllowed,
    CsrfTokenMissing,
    CsrfTokenInvalid,
    FetchSiteNotAllowed,
    CorsNotAllowed,
    MethodNotAllowed,
    MalformedRequest,
    OversizedRequest,
    InvalidPath,
    InvalidQuery,
    UnknownQueryParameter,
    MissingQueryParameter,
    InvalidQueryValue,
    SchemaVersionUnsupported,
    PayloadRouteMismatch,
    ConcurrencyLimit,
    OutputLimit,
    RequestTimeout,
    CancellationRequested,
    DisabledDuringCall,
    ResponseSerialization,
}

impl WebDashboardErrorDetail {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::TokenMissing => "token_missing",
            Self::TokenInvalid => "token_invalid",
            Self::TokenRetired => "token_retired",
            Self::HostNotAllowed => "host_not_allowed",
            Self::OriginNotAllowed => "origin_not_allowed",
            Self::CsrfTokenMissing => "csrf_token_missing",
            Self::CsrfTokenInvalid => "csrf_token_invalid",
            Self::FetchSiteNotAllowed => "fetch_site_not_allowed",
            Self::CorsNotAllowed => "cors_not_allowed",
            Self::MethodNotAllowed => "method_not_allowed",
            Self::MalformedRequest => "malformed_request",
            Self::OversizedRequest => "oversized_request",
            Self::InvalidPath => "invalid_path",
            Self::InvalidQuery => "invalid_query",
            Self::UnknownQueryParameter => "unknown_query_parameter",
            Self::MissingQueryParameter => "missing_query_parameter",
            Self::InvalidQueryValue => "invalid_query_value",
            Self::SchemaVersionUnsupported => "schema_version_unsupported",
            Self::PayloadRouteMismatch => "payload_route_mismatch",
            Self::ConcurrencyLimit => "concurrency_limit",
            Self::OutputLimit => "output_limit",
            Self::RequestTimeout => "request_timeout",
            Self::CancellationRequested => "cancellation_requested",
            Self::DisabledDuringCall => "disabled_during_call",
            Self::ResponseSerialization => "response_serialization",
        }
    }
}

/// Structured typed failure returned by the web dashboard service and helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WebDashboardError {
    kind: WebDashboardFailureKind,
    detail: Option<WebDashboardErrorDetail>,
}

impl WebDashboardError {
    /// Construct a failure from a kind and an optional fixed detail.
    #[must_use]
    pub const fn new(
        kind: WebDashboardFailureKind,
        detail: Option<WebDashboardErrorDetail>,
    ) -> Self {
        Self { kind, detail }
    }

    /// The service is disabled or has no active session.
    #[must_use]
    pub const fn disabled() -> Self {
        Self::new(WebDashboardFailureKind::Disabled, None)
    }

    /// Request authentication or host/origin allowlisting failed.
    #[must_use]
    pub const fn unauthorized(detail: WebDashboardErrorDetail) -> Self {
        Self::new(WebDashboardFailureKind::Unauthorized, Some(detail))
    }

    /// Request envelope, path, query, or schema is invalid.
    #[must_use]
    pub const fn invalid(detail: WebDashboardErrorDetail) -> Self {
        Self::new(WebDashboardFailureKind::InvalidSchema, Some(detail))
    }

    /// The requested route is absent from the read-only whitelist.
    #[must_use]
    pub const fn route_not_found() -> Self {
        Self::new(WebDashboardFailureKind::RouteNotFound, None)
    }

    /// The request exceeded its timeout budget.
    #[must_use]
    pub const fn timeout(detail: WebDashboardErrorDetail) -> Self {
        Self::new(WebDashboardFailureKind::Timeout, Some(detail))
    }

    /// The request exceeded a size or concurrency bound.
    #[must_use]
    pub const fn over_limit(detail: WebDashboardErrorDetail) -> Self {
        Self::new(WebDashboardFailureKind::OverLimit, Some(detail))
    }

    /// The request was denied by a security or method policy.
    #[must_use]
    pub const fn denied(detail: WebDashboardErrorDetail) -> Self {
        Self::new(WebDashboardFailureKind::Denied, Some(detail))
    }

    /// A transport-level serialization or binding error occurred.
    #[must_use]
    pub const fn transport(detail: WebDashboardErrorDetail) -> Self {
        Self::new(WebDashboardFailureKind::Transport, Some(detail))
    }

    /// The request was canceled by the caller or by disable.
    #[must_use]
    pub const fn canceled(detail: WebDashboardErrorDetail) -> Self {
        Self::new(WebDashboardFailureKind::Canceled, Some(detail))
    }

    /// Failure kind of this error.
    #[must_use]
    pub const fn kind(self) -> WebDashboardFailureKind {
        self.kind
    }

    /// Fixed detail code, if any.
    #[must_use]
    pub const fn detail(self) -> Option<WebDashboardErrorDetail> {
        self.detail
    }

    /// Whether this error has the given kind.
    #[must_use]
    pub fn is_kind(self, kind: WebDashboardFailureKind) -> bool {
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
    pub fn to_error_object(self) -> WebDashboardErrorObject {
        WebDashboardErrorObject {
            status: self.kind.http_status(),
            kind: self.kind,
            detail: self.detail,
            message: self.kind.message().to_owned(),
        }
    }
}

impl std::fmt::Display for WebDashboardError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.kind.message())?;
        if let Some(detail) = self.detail {
            write!(formatter, " ({})", detail.stable_code())?;
        }
        Ok(())
    }
}

impl std::error::Error for WebDashboardError {}

/// Wire error object returned for every failed dashboard request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebDashboardErrorObject {
    pub status: u16,
    pub kind: WebDashboardFailureKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<WebDashboardErrorDetail>,
    pub message: String,
}

impl WebDashboardErrorObject {
    /// Failure kind carried by this object.
    #[must_use]
    pub const fn kind(&self) -> WebDashboardFailureKind {
        self.kind
    }

    /// Fixed detail code carried by this object.
    #[must_use]
    pub const fn detail(&self) -> Option<WebDashboardErrorDetail> {
        self.detail
    }

    /// Recover the typed error from a decoded wire error object.
    #[must_use]
    pub const fn to_error(&self) -> WebDashboardError {
        WebDashboardError::new(self.kind, self.detail)
    }

    /// Check that status and message match the declared kind.
    pub fn validate(&self) -> Result<(), WebDashboardError> {
        if self.status != self.kind.http_status() || self.message != self.kind.message() {
            return Err(WebDashboardError::invalid(
                WebDashboardErrorDetail::MalformedRequest,
            ));
        }
        Ok(())
    }
}
