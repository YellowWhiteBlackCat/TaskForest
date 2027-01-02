//! Typed configuration, consent, transport, session-token and schema
//! negotiation for the local read-only MCP service (OPS-0910).
//!
//! The service is disabled by default and enabling it requires an explicit
//! consent decision. Loopback is the only optional network transport and it
//! validates `127.0.0.1`/`::1` only; a bounded session token is mandatory for
//! loopback and is never serialized. Nothing here reads a clock or performs
//! I/O: timestamps are caller-supplied.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

/// Stable identifier of the MCP service contract.
pub const MCP_SERVICE_SCHEMA_ID: &str = "taskforest.mcp-service.v1";
/// Numeric revision of the MCP service contract.
pub const MCP_SERVICE_SCHEMA_VERSION: u32 = 1;
/// Stable identifier of the persisted MCP configuration document.
pub const MCP_CONFIG_SCHEMA_ID: &str = "taskforest.mcp-config.v1";
/// Numeric revision of the persisted MCP configuration document.
pub const MCP_CONFIG_SCHEMA_VERSION: u32 = 1;
/// Stable identifier of the published tool-list contract.
pub const MCP_TOOLS_SCHEMA_ID: &str = "taskforest.mcp-tools.v1";
/// Numeric revision of every read-only tool schema.
pub const MCP_TOOL_SCHEMA_VERSION: u32 = 1;
/// Oldest schema revision still accepted during request negotiation.
pub const MCP_MIN_COMPATIBLE_SCHEMA_VERSION: u32 = 1;

/// Lower bound of a per-request timeout in milliseconds.
pub const MIN_MCP_REQUEST_TIMEOUT_MS: u64 = 1;
/// Hard ceiling of a per-request timeout in milliseconds.
pub const MAX_MCP_REQUEST_TIMEOUT_MS: u64 = 120_000;
/// Timeout used when the configuration does not choose one.
pub const DEFAULT_MCP_REQUEST_TIMEOUT_MS: u64 = 10_000;
/// Hard ceiling of a caller-supplied cancellation offset.
pub const MAX_MCP_CANCEL_AFTER_MS: u64 = MAX_MCP_REQUEST_TIMEOUT_MS;
/// Lower bound of the bounded concurrency budget.
pub const MIN_MCP_CONCURRENT_REQUESTS: usize = 1;
/// Hard ceiling of the bounded concurrency budget.
pub const MAX_MCP_CONCURRENT_REQUESTS: usize = 64;
/// Concurrency budget used by a fresh configuration.
pub const DEFAULT_MCP_CONCURRENT_REQUESTS: usize = 4;
/// Minimum output byte cap (small descending caps are typed over-limit).
pub const MIN_MCP_OUTPUT_BYTES: usize = 128;
/// Hard ceiling of a single tool result payload.
pub const MAX_MCP_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
/// Output byte cap used by a fresh configuration.
pub const DEFAULT_MCP_OUTPUT_BYTES: usize = 64 * 1024;
/// Minimum length of a loopback session token.
pub const MIN_MCP_TOKEN_BYTES: usize = 16;
/// Maximum length of a loopback session token.
pub const MAX_MCP_TOKEN_BYTES: usize = 128;

/// Transport selected for an enabled MCP service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTransport {
    /// Preferred newline-delimited JSON over inherited stdio.
    #[default]
    Stdio,
    /// Optional loopback-only network listener guarded by a session token.
    Loopback,
}

impl McpTransport {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Stdio => "stdio",
            Self::Loopback => "loopback",
        }
    }
}

/// Explicit first-run consent state for the MCP service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum McpConsentState {
    /// No decision recorded; enabling is refused.
    #[default]
    NotRequested,
    /// Explicit consent granted at a caller-supplied timestamp.
    Granted { decided_at_ms: u64 },
    /// Explicit consent declined at a caller-supplied timestamp.
    Declined { decided_at_ms: u64 },
}

impl McpConsentState {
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
pub enum McpConfigEvent {
    /// Consent was granted; enabling remains a separate step.
    ConsentGranted { decided_at_ms: u64 },
    /// Consent was declined; the service stays disabled.
    ConsentDeclined { decided_at_ms: u64 },
    /// The service entered the running state.
    Enabled { at_ms: u64 },
    /// The service stopped immediately and invalidated its session token.
    Disabled { at_ms: u64 },
}

impl McpConfigEvent {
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

/// Typed validation or persistence failure for MCP configuration and tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum McpConfigError {
    ConsentRequired,
    ConsentDeclined,
    InvalidLoopbackAddress,
    NonLoopbackAddress,
    InvalidLoopbackPort,
    MissingLoopbackEndpoint,
    UnexpectedLoopbackEndpoint,
    TokenRequired,
    UnexpectedSessionToken,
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

impl fmt::Display for McpConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConsentRequired => formatter.write_str("MCP consent is required"),
            Self::ConsentDeclined => formatter.write_str("MCP consent was declined"),
            Self::InvalidLoopbackAddress => {
                formatter.write_str("loopback address must be an IP literal")
            }
            Self::NonLoopbackAddress => formatter.write_str("only 127.0.0.1 or ::1 may be bound"),
            Self::InvalidLoopbackPort => formatter.write_str("loopback port must be non-zero"),
            Self::MissingLoopbackEndpoint => {
                formatter.write_str("loopback transport requires an endpoint")
            }
            Self::UnexpectedLoopbackEndpoint => {
                formatter.write_str("stdio transport must not carry a loopback endpoint")
            }
            Self::TokenRequired => {
                formatter.write_str("loopback transport requires a session token")
            }
            Self::UnexpectedSessionToken => {
                formatter.write_str("stdio transport does not accept a session token")
            }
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
                "MCP configuration cannot start enabled; enable explicitly after consent",
            ),
            Self::MalformedDocument => formatter.write_str("malformed MCP configuration document"),
        }
    }
}

impl std::error::Error for McpConfigError {}

/// Validated loopback endpoint; only `127.0.0.1` and `::1` are accepted.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LoopbackEndpoint {
    host: String,
    port: u16,
}

impl LoopbackEndpoint {
    /// Validate and construct a loopback-only endpoint.
    pub fn new(host: &str, port: u16) -> Result<Self, McpConfigError> {
        let trimmed = host.trim();
        let parsed: IpAddr = trimmed
            .parse()
            .map_err(|_| McpConfigError::InvalidLoopbackAddress)?;
        let allowed = match parsed {
            IpAddr::V4(address) => address == Ipv4Addr::LOCALHOST,
            IpAddr::V6(address) => address == Ipv6Addr::LOCALHOST,
        };
        if !allowed {
            return Err(McpConfigError::NonLoopbackAddress);
        }
        if port == 0 {
            return Err(McpConfigError::InvalidLoopbackPort);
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

    /// Explicit non-zero loopback port.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Whether this endpoint binds the IPv6 loopback literal.
    #[must_use]
    pub fn is_ipv6(&self) -> bool {
        self.host.contains(':')
    }

    fn validate(&self) -> Result<(), McpConfigError> {
        Self::new(&self.host, self.port).map(|_| ())
    }
}

/// Bounded per-session bearer token for loopback MCP requests.
///
/// The raw value is never serialized or formatted; `Debug` always redacts it.
/// It is supplied to [`crate::core::mcp_service::McpService::enable`] at enable
/// time and dropped when the service is disabled.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SessionToken(String);

impl SessionToken {
    /// Validate a caller-supplied session token.
    pub fn new(token: impl Into<String>) -> Result<Self, McpConfigError> {
        let token = token.into();
        if token.is_empty() {
            return Err(McpConfigError::TokenRequired);
        }
        if token.len() > MAX_MCP_TOKEN_BYTES {
            return Err(McpConfigError::TokenTooLong);
        }
        if !token.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(McpConfigError::TokenInvalidCharacters);
        }
        if token.len() < MIN_MCP_TOKEN_BYTES {
            return Err(McpConfigError::WeakToken);
        }
        Ok(Self(token))
    }

    pub(super) fn as_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SessionToken(<redacted>)")
    }
}

/// Serializable MCP preferences with default-off, explicit-consent semantics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpServiceConfig {
    pub enabled: bool,
    pub consent: McpConsentState,
    pub transport: McpTransport,
    pub loopback: Option<LoopbackEndpoint>,
    pub request_timeout_ms: u64,
    pub max_concurrent_requests: usize,
    pub max_output_bytes: usize,
}

impl Default for McpServiceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            consent: McpConsentState::NotRequested,
            transport: McpTransport::Stdio,
            loopback: None,
            request_timeout_ms: DEFAULT_MCP_REQUEST_TIMEOUT_MS,
            max_concurrent_requests: DEFAULT_MCP_CONCURRENT_REQUESTS,
            max_output_bytes: DEFAULT_MCP_OUTPUT_BYTES,
        }
    }
}

impl McpServiceConfig {
    /// Pure validation of every configuration field.
    pub fn validate(&self) -> Result<(), McpConfigError> {
        if !(MIN_MCP_REQUEST_TIMEOUT_MS..=MAX_MCP_REQUEST_TIMEOUT_MS)
            .contains(&self.request_timeout_ms)
        {
            return Err(McpConfigError::RequestTimeoutOutOfRange {
                value_ms: self.request_timeout_ms,
                minimum_ms: MIN_MCP_REQUEST_TIMEOUT_MS,
                maximum_ms: MAX_MCP_REQUEST_TIMEOUT_MS,
            });
        }
        if !(MIN_MCP_CONCURRENT_REQUESTS..=MAX_MCP_CONCURRENT_REQUESTS)
            .contains(&self.max_concurrent_requests)
        {
            return Err(McpConfigError::ConcurrencyOutOfRange {
                value: self.max_concurrent_requests,
                minimum: MIN_MCP_CONCURRENT_REQUESTS,
                maximum: MAX_MCP_CONCURRENT_REQUESTS,
            });
        }
        if !(MIN_MCP_OUTPUT_BYTES..=MAX_MCP_OUTPUT_BYTES).contains(&self.max_output_bytes) {
            return Err(McpConfigError::OutputLimitOutOfRange {
                value_bytes: self.max_output_bytes,
                minimum_bytes: MIN_MCP_OUTPUT_BYTES,
                maximum_bytes: MAX_MCP_OUTPUT_BYTES,
            });
        }
        match self.transport {
            McpTransport::Stdio => {
                if self.loopback.is_some() {
                    return Err(McpConfigError::UnexpectedLoopbackEndpoint);
                }
            }
            McpTransport::Loopback => {
                let Some(endpoint) = &self.loopback else {
                    return Err(McpConfigError::MissingLoopbackEndpoint);
                };
                endpoint.validate()?;
            }
        }
        if self.enabled {
            match self.consent {
                McpConsentState::Granted { .. } => {}
                McpConsentState::NotRequested => return Err(McpConfigError::ConsentRequired),
                McpConsentState::Declined { .. } => return Err(McpConfigError::ConsentDeclined),
            }
        }
        Ok(())
    }

    /// Validate and serialize this configuration into a versioned document.
    ///
    /// A running configuration is never persisted as enabled: stored
    /// preferences must not start the service automatically.
    pub fn to_persisted_json(&self) -> Result<String, McpConfigError> {
        self.validate()?;
        if self.enabled {
            return Err(McpConfigError::AutoStartForbidden);
        }
        let document = PersistedMcpServiceConfig::new(self.clone());
        serde_json::to_string_pretty(&document).map_err(|_| McpConfigError::MalformedDocument)
    }

    /// Parse, version-check, validate and restore a persisted configuration.
    pub fn from_persisted_json(json: &str) -> Result<Self, McpConfigError> {
        let document: PersistedMcpServiceConfig =
            serde_json::from_str(json).map_err(|_| McpConfigError::MalformedDocument)?;
        document.restore()
    }
}

/// Persistence-friendly versioned MCP configuration document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersistedMcpServiceConfig {
    pub schema_version: u32,
    pub config: McpServiceConfig,
}

impl PersistedMcpServiceConfig {
    /// Wrap a configuration with the current schema version.
    #[must_use]
    pub const fn new(config: McpServiceConfig) -> Self {
        Self {
            schema_version: MCP_CONFIG_SCHEMA_VERSION,
            config,
        }
    }

    /// Restore a configuration after checking schema version and validation.
    pub fn restore(self) -> Result<McpServiceConfig, McpConfigError> {
        if self.schema_version != MCP_CONFIG_SCHEMA_VERSION {
            return Err(McpConfigError::UnsupportedSchemaVersion {
                found: self.schema_version,
                supported: MCP_CONFIG_SCHEMA_VERSION,
            });
        }
        if self.config.enabled {
            return Err(McpConfigError::AutoStartForbidden);
        }
        self.config.validate()?;
        Ok(self.config)
    }
}

/// Result of negotiating a request schema revision against the supported one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "compatibility", rename_all = "snake_case")]
pub enum McpSchemaCompatibility {
    /// Requested revision matches the supported revision exactly.
    Current,
    /// Requested revision is older but still supported.
    OlderCompatible { found: u32, supported: u32 },
    /// Requested revision is newer than this service understands.
    NewerIncompatible { found: u32, supported: u32 },
    /// Requested revision is below the compatibility floor.
    InvalidVersion { found: u32 },
}

impl McpSchemaCompatibility {
    /// Whether the requested schema may be processed.
    #[must_use]
    pub const fn is_compatible(self) -> bool {
        matches!(self, Self::Current | Self::OlderCompatible { .. })
    }
}

/// Negotiate a producer schema version against an explicit supported version.
#[must_use]
pub const fn negotiate_mcp_schema(found: u32, supported: u32) -> McpSchemaCompatibility {
    if found == supported {
        McpSchemaCompatibility::Current
    } else if found > supported {
        McpSchemaCompatibility::NewerIncompatible { found, supported }
    } else if found < MCP_MIN_COMPATIBLE_SCHEMA_VERSION {
        McpSchemaCompatibility::InvalidVersion { found }
    } else {
        McpSchemaCompatibility::OlderCompatible { found, supported }
    }
}
