//! Typed configuration, consent, loopback bind address, session-token and
//! schema negotiation for the local read-only web dashboard (OPS-0917).
//!
//! The dashboard is disabled by default and enabling it requires an explicit
//! consent decision. The bind address accepts only `127.0.0.1` or `::1`; a
//! bounded per-session token is mandatory and is never serialized or logged.
//! Nothing here reads a clock or performs I/O: timestamps are caller-supplied.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

/// Stable identifier of the web dashboard service contract.
pub const WEB_DASHBOARD_SERVICE_SCHEMA_ID: &str = "taskforest.local-web-dashboard.v1";
/// Numeric revision of the web dashboard service contract.
pub const WEB_DASHBOARD_SERVICE_SCHEMA_VERSION: u32 = 1;
/// Stable identifier of the persisted web dashboard configuration document.
pub const WEB_DASHBOARD_CONFIG_SCHEMA_ID: &str = "taskforest.local-web-dashboard-config.v1";
/// Numeric revision of the persisted web dashboard configuration document.
pub const WEB_DASHBOARD_CONFIG_SCHEMA_VERSION: u32 = 1;
/// Stable identifier of the published read-only route registry.
pub const WEB_DASHBOARD_ROUTES_SCHEMA_ID: &str = "taskforest.local-web-dashboard-routes.v1";
/// Numeric revision of every route and static asset schema.
pub const WEB_DASHBOARD_ROUTE_SCHEMA_VERSION: u32 = 1;
/// Oldest schema revision still accepted during request negotiation.
pub const WEB_DASHBOARD_MIN_COMPATIBLE_SCHEMA_VERSION: u32 = 1;

/// Lower bound of a per-request timeout in milliseconds.
pub const MIN_WEB_DASHBOARD_REQUEST_TIMEOUT_MS: u64 = 1;
/// Hard ceiling of a per-request timeout in milliseconds.
pub const MAX_WEB_DASHBOARD_REQUEST_TIMEOUT_MS: u64 = 120_000;
/// Timeout used when the configuration does not choose one.
pub const DEFAULT_WEB_DASHBOARD_REQUEST_TIMEOUT_MS: u64 = 10_000;
/// Hard ceiling of a caller-supplied cancellation offset.
pub const MAX_WEB_DASHBOARD_CANCEL_AFTER_MS: u64 = MAX_WEB_DASHBOARD_REQUEST_TIMEOUT_MS;
/// Lower bound of the bounded concurrency budget.
pub const MIN_WEB_DASHBOARD_CONCURRENT_REQUESTS: usize = 1;
/// Hard ceiling of the bounded concurrency budget.
pub const MAX_WEB_DASHBOARD_CONCURRENT_REQUESTS: usize = 32;
/// Concurrency budget used by a fresh configuration.
pub const DEFAULT_WEB_DASHBOARD_CONCURRENT_REQUESTS: usize = 4;
/// Minimum output byte cap (smaller descending caps are typed over-limit).
pub const MIN_WEB_DASHBOARD_OUTPUT_BYTES: usize = 128;
/// Hard ceiling of a single response payload.
pub const MAX_WEB_DASHBOARD_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
/// Output byte cap used by a fresh configuration.
pub const DEFAULT_WEB_DASHBOARD_OUTPUT_BYTES: usize = 64 * 1024;
/// Minimum length of a session token.
pub const MIN_WEB_DASHBOARD_TOKEN_BYTES: usize = 16;
/// Maximum length of a session token.
pub const MAX_WEB_DASHBOARD_TOKEN_BYTES: usize = 128;
/// Lowest port that may be bound (privileged ports are refused).
pub const MIN_WEB_DASHBOARD_PORT: u16 = 1024;
/// Highest port that may be bound.
pub const MAX_WEB_DASHBOARD_PORT: u16 = u16::MAX;

/// Explicit first-run consent state for the web dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum WebDashboardConsentState {
    /// No decision recorded; enabling is refused.
    #[default]
    NotRequested,
    /// Explicit consent granted at a caller-supplied timestamp.
    Granted { decided_at_ms: u64 },
    /// Explicit consent declined at a caller-supplied timestamp.
    Declined { decided_at_ms: u64 },
}

impl WebDashboardConsentState {
    /// Whether the user explicitly granted consent.
    #[must_use]
    pub const fn is_granted(self) -> bool {
        matches!(self, Self::Granted { .. })
    }

    /// Whether the user explicitly declined consent.
    #[must_use]
    pub const fn is_declined(self) -> bool {
        matches!(self, Self::Declined { .. })
    }

    /// Caller-supplied decision timestamp, if any.
    #[must_use]
    pub const fn decided_at_ms(self) -> Option<u64> {
        match self {
            Self::NotRequested => None,
            Self::Granted { decided_at_ms } | Self::Declined { decided_at_ms } => {
                Some(decided_at_ms)
            }
        }
    }

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::NotRequested => "not_requested",
            Self::Granted { .. } => "granted",
            Self::Declined { .. } => "declined",
        }
    }
}

/// Auditable configuration transition emitted by consent/enable/disable calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum WebDashboardConfigEvent {
    /// Consent was granted; enabling remains a separate step.
    ConsentGranted { decided_at_ms: u64 },
    /// Consent was declined; the dashboard stays disabled.
    ConsentDeclined { decided_at_ms: u64 },
    /// The dashboard entered the running state.
    Enabled { at_ms: u64 },
    /// The dashboard stopped immediately and invalidated its session token.
    Disabled { at_ms: u64 },
}

impl WebDashboardConfigEvent {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::ConsentGranted { .. } => "consent_granted",
            Self::ConsentDeclined { .. } => "consent_declined",
            Self::Enabled { .. } => "enabled",
            Self::Disabled { .. } => "disabled",
        }
    }
}

/// Typed validation or persistence failure for dashboard configuration/tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum WebDashboardConfigError {
    ConsentRequired,
    ConsentDeclined,
    InvalidBindAddress,
    NonLoopbackAddress,
    BindPortOutOfRange,
    MissingBindAddress,
    TokenRequired,
    TokenRetired,
    WeakToken,
    TokenTooLong,
    TokenInvalidCharacters,
    RequestTimeoutOutOfRange {
        value_ms: u64,
        minimum_ms: u64,
        maximum_ms: u64,
    },
    ConcurrencyOutOfRange {
        value: usize,
        minimum: usize,
        maximum: usize,
    },
    OutputLimitOutOfRange {
        value_bytes: usize,
        minimum_bytes: usize,
        maximum_bytes: usize,
    },
    UnsupportedSchemaVersion {
        found: u32,
        supported: u32,
    },
    AutoStartForbidden,
    MalformedDocument,
}

impl fmt::Display for WebDashboardConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConsentRequired => formatter.write_str("web dashboard consent is required"),
            Self::ConsentDeclined => formatter.write_str("web dashboard consent was declined"),
            Self::InvalidBindAddress => formatter.write_str("bind address must be an IP literal"),
            Self::NonLoopbackAddress => formatter.write_str("only 127.0.0.1 or ::1 may be bound"),
            Self::BindPortOutOfRange => {
                formatter.write_str("bind port is outside the allowed range")
            }
            Self::MissingBindAddress => {
                formatter.write_str("enabled web dashboard requires a loopback bind address")
            }
            Self::TokenRequired => formatter.write_str("web dashboard requires a session token"),
            Self::TokenRetired => {
                formatter.write_str("session token was retired; create a fresh token per session")
            }
            Self::WeakToken => formatter.write_str("session token is below the minimum length"),
            Self::TokenTooLong => formatter.write_str("session token exceeds the maximum length"),
            Self::TokenInvalidCharacters => {
                formatter.write_str("session token must be printable ASCII without spaces")
            }
            Self::RequestTimeoutOutOfRange {
                value_ms,
                minimum_ms,
                maximum_ms,
            } => write!(
                formatter,
                "request timeout {value_ms} ms is outside {minimum_ms}..={maximum_ms} ms"
            ),
            Self::ConcurrencyOutOfRange {
                value,
                minimum,
                maximum,
            } => write!(
                formatter,
                "concurrency {value} is outside {minimum}..={maximum}"
            ),
            Self::OutputLimitOutOfRange {
                value_bytes,
                minimum_bytes,
                maximum_bytes,
            } => write!(
                formatter,
                "output cap {value_bytes} bytes is outside {minimum_bytes}..={maximum_bytes}"
            ),
            Self::UnsupportedSchemaVersion { found, supported } => {
                write!(
                    formatter,
                    "unsupported schema version {found}; expected {supported}"
                )
            }
            Self::AutoStartForbidden => formatter.write_str(
                "web dashboard configuration cannot start enabled; enable explicitly after consent",
            ),
            Self::MalformedDocument => {
                formatter.write_str("malformed web dashboard configuration document")
            }
        }
    }
}

impl std::error::Error for WebDashboardConfigError {}

/// Validated loopback bind address; only `127.0.0.1` and `::1` are accepted.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WebDashboardBindAddress {
    host: String,
    port: u16,
}

impl WebDashboardBindAddress {
    /// Validate and construct a loopback-only bind address.
    pub fn new(host: &str, port: u16) -> Result<Self, WebDashboardConfigError> {
        let trimmed = host.trim();
        let parsed: IpAddr = trimmed
            .parse()
            .map_err(|_| WebDashboardConfigError::InvalidBindAddress)?;
        let allowed = match parsed {
            IpAddr::V4(address) => address == Ipv4Addr::LOCALHOST,
            IpAddr::V6(address) => address == Ipv6Addr::LOCALHOST,
        };
        if !allowed {
            return Err(WebDashboardConfigError::NonLoopbackAddress);
        }
        if !(MIN_WEB_DASHBOARD_PORT..=MAX_WEB_DASHBOARD_PORT).contains(&port) {
            return Err(WebDashboardConfigError::BindPortOutOfRange);
        }
        Ok(Self {
            host: parsed.to_string(),
            port,
        })
    }

    /// Normalized loopback host literal (`127.0.0.1` or `::1`).
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Explicit non-privileged loopback port.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Whether this address binds the IPv6 loopback literal.
    #[must_use]
    pub fn is_ipv6(&self) -> bool {
        self.host.contains(':')
    }

    fn validate(&self) -> Result<(), WebDashboardConfigError> {
        Self::new(&self.host, self.port).map(|_| ())
    }
}

/// Bounded per-session token for dashboard authentication and CSRF checks.
///
/// The raw value is never serialized or formatted; `Debug` always redacts it.
/// It is supplied to [`crate::core::local_web_dashboard::WebDashboardService::enable`]
/// and dropped when the dashboard is disabled.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct WebDashboardSessionToken(String);

impl WebDashboardSessionToken {
    /// Validate a caller-supplied session token.
    pub fn new(token: impl Into<String>) -> Result<Self, WebDashboardConfigError> {
        let token = token.into();
        if token.is_empty() {
            return Err(WebDashboardConfigError::TokenRequired);
        }
        if token.len() > MAX_WEB_DASHBOARD_TOKEN_BYTES {
            return Err(WebDashboardConfigError::TokenTooLong);
        }
        if !token.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(WebDashboardConfigError::TokenInvalidCharacters);
        }
        if token.len() < MIN_WEB_DASHBOARD_TOKEN_BYTES {
            return Err(WebDashboardConfigError::WeakToken);
        }
        Ok(Self(token))
    }

    pub(super) fn as_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for WebDashboardSessionToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("WebDashboardSessionToken(<redacted>)")
    }
}

/// Serializable dashboard preferences with default-off, explicit-consent semantics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebDashboardConfig {
    pub enabled: bool,
    pub consent: WebDashboardConsentState,
    pub bind: Option<WebDashboardBindAddress>,
    pub request_timeout_ms: u64,
    pub max_concurrent_requests: usize,
    pub max_output_bytes: usize,
}

impl Default for WebDashboardConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            consent: WebDashboardConsentState::NotRequested,
            bind: None,
            request_timeout_ms: DEFAULT_WEB_DASHBOARD_REQUEST_TIMEOUT_MS,
            max_concurrent_requests: DEFAULT_WEB_DASHBOARD_CONCURRENT_REQUESTS,
            max_output_bytes: DEFAULT_WEB_DASHBOARD_OUTPUT_BYTES,
        }
    }
}

impl WebDashboardConfig {
    /// Pure validation of every configuration field.
    pub fn validate(&self) -> Result<(), WebDashboardConfigError> {
        if !(MIN_WEB_DASHBOARD_REQUEST_TIMEOUT_MS..=MAX_WEB_DASHBOARD_REQUEST_TIMEOUT_MS)
            .contains(&self.request_timeout_ms)
        {
            return Err(WebDashboardConfigError::RequestTimeoutOutOfRange {
                value_ms: self.request_timeout_ms,
                minimum_ms: MIN_WEB_DASHBOARD_REQUEST_TIMEOUT_MS,
                maximum_ms: MAX_WEB_DASHBOARD_REQUEST_TIMEOUT_MS,
            });
        }
        if !(MIN_WEB_DASHBOARD_CONCURRENT_REQUESTS..=MAX_WEB_DASHBOARD_CONCURRENT_REQUESTS)
            .contains(&self.max_concurrent_requests)
        {
            return Err(WebDashboardConfigError::ConcurrencyOutOfRange {
                value: self.max_concurrent_requests,
                minimum: MIN_WEB_DASHBOARD_CONCURRENT_REQUESTS,
                maximum: MAX_WEB_DASHBOARD_CONCURRENT_REQUESTS,
            });
        }
        if !(MIN_WEB_DASHBOARD_OUTPUT_BYTES..=MAX_WEB_DASHBOARD_OUTPUT_BYTES)
            .contains(&self.max_output_bytes)
        {
            return Err(WebDashboardConfigError::OutputLimitOutOfRange {
                value_bytes: self.max_output_bytes,
                minimum_bytes: MIN_WEB_DASHBOARD_OUTPUT_BYTES,
                maximum_bytes: MAX_WEB_DASHBOARD_OUTPUT_BYTES,
            });
        }
        if let Some(bind) = &self.bind {
            bind.validate()?;
        }
        if self.enabled {
            match self.consent {
                WebDashboardConsentState::Granted { .. } => {}
                WebDashboardConsentState::NotRequested => {
                    return Err(WebDashboardConfigError::ConsentRequired);
                }
                WebDashboardConsentState::Declined { .. } => {
                    return Err(WebDashboardConfigError::ConsentDeclined);
                }
            }
            if self.bind.is_none() {
                return Err(WebDashboardConfigError::MissingBindAddress);
            }
        }
        Ok(())
    }

    /// Validate and serialize this configuration into a versioned document.
    ///
    /// A running configuration is never persisted as enabled: stored
    /// preferences must not start the dashboard automatically.
    pub fn to_persisted_json(&self) -> Result<String, WebDashboardConfigError> {
        self.validate()?;
        if self.enabled {
            return Err(WebDashboardConfigError::AutoStartForbidden);
        }
        let document = PersistedWebDashboardConfig::new(self.clone());
        serde_json::to_string_pretty(&document)
            .map_err(|_| WebDashboardConfigError::MalformedDocument)
    }

    /// Parse, version-check, validate and restore a persisted configuration.
    pub fn from_persisted_json(json: &str) -> Result<Self, WebDashboardConfigError> {
        let document: PersistedWebDashboardConfig =
            serde_json::from_str(json).map_err(|_| WebDashboardConfigError::MalformedDocument)?;
        document.restore()
    }
}

/// Persistence-friendly versioned dashboard configuration document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersistedWebDashboardConfig {
    pub schema_version: u32,
    pub config: WebDashboardConfig,
}

impl PersistedWebDashboardConfig {
    /// Wrap a configuration with the current schema version.
    #[must_use]
    pub const fn new(config: WebDashboardConfig) -> Self {
        Self {
            schema_version: WEB_DASHBOARD_CONFIG_SCHEMA_VERSION,
            config,
        }
    }

    /// Restore a configuration after checking schema version and validation.
    pub fn restore(self) -> Result<WebDashboardConfig, WebDashboardConfigError> {
        if self.schema_version != WEB_DASHBOARD_CONFIG_SCHEMA_VERSION {
            return Err(WebDashboardConfigError::UnsupportedSchemaVersion {
                found: self.schema_version,
                supported: WEB_DASHBOARD_CONFIG_SCHEMA_VERSION,
            });
        }
        if self.config.enabled {
            return Err(WebDashboardConfigError::AutoStartForbidden);
        }
        self.config.validate()?;
        Ok(self.config)
    }
}

/// Result of negotiating a request schema revision against the supported one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "compatibility", rename_all = "snake_case")]
pub enum WebDashboardSchemaCompatibility {
    /// Requested revision matches the supported revision exactly.
    Current,
    /// Requested revision is older but still supported.
    OlderCompatible { found: u32, supported: u32 },
    /// Requested revision is newer than this service understands.
    NewerIncompatible { found: u32, supported: u32 },
    /// Requested revision is below the compatibility floor.
    InvalidVersion { found: u32 },
}

impl WebDashboardSchemaCompatibility {
    /// Whether the requested schema may be processed.
    #[must_use]
    pub const fn is_compatible(self) -> bool {
        matches!(self, Self::Current | Self::OlderCompatible { .. })
    }
}

/// Negotiate a request schema version against an explicit supported version.
#[must_use]
pub const fn negotiate_web_dashboard_schema(
    found: u32,
    supported: u32,
) -> WebDashboardSchemaCompatibility {
    if found == supported {
        WebDashboardSchemaCompatibility::Current
    } else if found > supported {
        WebDashboardSchemaCompatibility::NewerIncompatible { found, supported }
    } else if found < WEB_DASHBOARD_MIN_COMPATIBLE_SCHEMA_VERSION {
        WebDashboardSchemaCompatibility::InvalidVersion { found }
    } else {
        WebDashboardSchemaCompatibility::OlderCompatible { found, supported }
    }
}
