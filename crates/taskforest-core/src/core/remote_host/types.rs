//! Platform-neutral identity, endpoint, credential-handle, consent and bound
//! vocabulary for read-only remote host observation (OPS-0906 / OPS-0907).
//!
//! Remote host identity is a distinct validated type, endpoints accept only
//! hostnames/IP literals, ports and bounded user references, and credentials
//! travel only as an opaque handle that has no `Serialize` implementation and
//! redacts itself in `Debug`. No clock, network, socket or process access is
//! performed here; timestamps are caller-supplied.

use std::borrow::Borrow;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Stable identifier of the read-only remote host contract.
pub const REMOTE_HOST_SCHEMA_ID: &str = "taskforest.remote-host.v1";
/// Numeric revision of the remote host observation contract supported locally.
pub const REMOTE_HOST_SCHEMA_VERSION: u32 = 1;
/// Oldest remote observation schema revision still accepted.
pub const REMOTE_MIN_COMPATIBLE_SCHEMA_VERSION: u32 = 1;

/// Maximum characters in a [`RemoteHostId`].
pub const MAX_REMOTE_HOST_ID_CHARS: usize = 64;
/// Maximum characters in a remote hostname or IP literal.
pub const MAX_REMOTE_HOSTNAME_CHARS: usize = 253;
/// Maximum characters in a remote user reference.
pub const MAX_REMOTE_USER_REF_CHARS: usize = 64;
/// Maximum characters in an opaque credential handle.
pub const MAX_REMOTE_CREDENTIAL_HANDLE_CHARS: usize = 128;
/// Hard ceiling on configured remote hosts in one inventory.
pub const MAX_REMOTE_HOSTS: usize = 32;
/// Hard ceiling on retained remote audit entries.
pub const MAX_REMOTE_AUDIT_ENTRIES: usize = 256;

/// Lower bound of a per-request timeout in milliseconds.
pub const MIN_REMOTE_TIMEOUT_MS: u64 = 1;
/// Hard ceiling of a per-request timeout in milliseconds.
pub const MAX_REMOTE_TIMEOUT_MS: u64 = 120_000;
/// Default per-request timeout in milliseconds.
pub const DEFAULT_REMOTE_TIMEOUT_MS: u64 = 10_000;
/// Lower bound of the per-host concurrency budget.
pub const MIN_REMOTE_CONCURRENT_REQUESTS: usize = 1;
/// Hard ceiling of the per-host concurrency budget.
pub const MAX_REMOTE_CONCURRENT_REQUESTS: usize = 16;
/// Default per-host concurrency budget.
pub const DEFAULT_REMOTE_CONCURRENT_REQUESTS: usize = 4;
/// Minimum accepted response size cap.
pub const MIN_REMOTE_RESPONSE_BYTES: usize = 128;
/// Hard ceiling of a single remote response payload.
pub const MAX_REMOTE_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
/// Default response size cap.
pub const DEFAULT_REMOTE_RESPONSE_BYTES: usize = 256 * 1024;
/// Minimum accepted staleness threshold.
pub const MIN_REMOTE_STALE_AFTER_MS: u64 = 1;
/// Hard ceiling of the staleness threshold.
pub const MAX_REMOTE_STALE_AFTER_MS: u64 = 86_400_000;
/// Default staleness threshold.
pub const DEFAULT_REMOTE_STALE_AFTER_MS: u64 = 30_000;
/// Hard ceiling on retry attempts after the first failure.
pub const MAX_REMOTE_RETRIES: u8 = 3;
/// Minimum accepted retry base backoff.
pub const MIN_REMOTE_BACKOFF_MS: u64 = 1;
/// Hard ceiling on any retry backoff.
pub const MAX_REMOTE_BACKOFF_MS: u64 = 60_000;
/// Default retry count after the first failure.
pub const DEFAULT_REMOTE_RETRIES: u8 = 2;
/// Default retry base backoff.
pub const DEFAULT_REMOTE_BACKOFF_MS: u64 = 500;
/// Default retry backoff ceiling.
pub const DEFAULT_REMOTE_MAX_BACKOFF_MS: u64 = 5_000;

/// Typed validation, allowlist, lifecycle and host-key failures.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum RemoteHostError {
    InvalidHostId,
    ReservedHostId,
    InvalidHostname,
    InvalidPort,
    InvalidUserRef,
    InvalidCredentialHandle,
    InvalidHostKeyFingerprint,
    InvalidProcessReference,
    HostKeyMismatch,
    HostKeyUnknown,
    HostKeyRevoked,
    CommandNotAllowed,
    UnknownParameter,
    MissingParameter,
    InvalidParameter,
    ParameterPayloadTooLarge {
        max_bytes: usize,
    },
    ConsentRequired,
    ConsentDeclined,
    AutoStartForbidden,
    HostNotFound,
    DuplicateHostId,
    HostCapacityExceeded {
        maximum: usize,
    },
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
    ResponseLimitOutOfRange {
        value_bytes: usize,
        minimum_bytes: usize,
        maximum_bytes: usize,
    },
    StaleThresholdOutOfRange {
        value_ms: u64,
        minimum_ms: u64,
        maximum_ms: u64,
    },
    InvalidRetryPolicy,
}

impl fmt::Display for RemoteHostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHostId => formatter.write_str("remote host id is invalid"),
            Self::ReservedHostId => {
                formatter.write_str("remote host id is reserved for the local host")
            }
            Self::InvalidHostname => formatter.write_str("remote hostname is invalid"),
            Self::InvalidPort => formatter.write_str("remote port must be non-zero"),
            Self::InvalidUserRef => formatter.write_str("remote user reference is invalid"),
            Self::InvalidCredentialHandle => formatter.write_str("credential handle is invalid"),
            Self::InvalidHostKeyFingerprint => {
                formatter.write_str("host key fingerprint is invalid")
            }
            Self::InvalidProcessReference => {
                formatter.write_str("remote process reference is invalid")
            }
            Self::HostKeyMismatch => {
                formatter.write_str("host key does not match the recorded key")
            }
            Self::HostKeyUnknown => {
                formatter.write_str("host key is not recorded or was not presented")
            }
            Self::HostKeyRevoked => formatter.write_str("recorded host key is revoked"),
            Self::CommandNotAllowed => {
                formatter.write_str("remote command is not in the read-only allowlist")
            }
            Self::UnknownParameter => {
                formatter.write_str("remote request contains an unknown parameter")
            }
            Self::MissingParameter => {
                formatter.write_str("remote request is missing a required parameter")
            }
            Self::InvalidParameter => formatter.write_str("remote request parameter is invalid"),
            Self::ParameterPayloadTooLarge { max_bytes } => {
                write!(
                    formatter,
                    "remote request parameters exceed {max_bytes} bytes"
                )
            }
            Self::ConsentRequired => formatter.write_str("explicit per-host consent is required"),
            Self::ConsentDeclined => formatter.write_str("per-host consent was declined"),
            Self::AutoStartForbidden => {
                formatter.write_str("remote hosts cannot be registered already enabled")
            }
            Self::HostNotFound => formatter.write_str("remote host was not found"),
            Self::DuplicateHostId => formatter.write_str("remote host id is already registered"),
            Self::HostCapacityExceeded { maximum } => {
                write!(formatter, "remote host capacity of {maximum} was exceeded")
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
            Self::ResponseLimitOutOfRange {
                value_bytes,
                minimum_bytes,
                maximum_bytes,
            } => write!(
                formatter,
                "response cap {value_bytes} bytes is outside {minimum_bytes}..={maximum_bytes} bytes"
            ),
            Self::StaleThresholdOutOfRange {
                value_ms,
                minimum_ms,
                maximum_ms,
            } => write!(
                formatter,
                "staleness threshold {value_ms} ms is outside {minimum_ms}..={maximum_ms} ms"
            ),
            Self::InvalidRetryPolicy => formatter.write_str("retry policy is invalid"),
        }
    }
}

impl std::error::Error for RemoteHostError {}

/// Reserved inventory identifier of the local host row. Remote host ids can
/// never equal it, so the local row cannot collide with a remote host.
pub const LOCAL_HOST_ROW_ID: &str = "local";

/// Stable, validated identity of one remote host.
///
/// This type is deliberately distinct from local host/process identity; no
/// conversion to a local identity exists.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RemoteHostId(String);

impl RemoteHostId {
    /// Validate and construct a remote host id.
    pub fn new(value: impl AsRef<str>) -> Result<Self, RemoteHostError> {
        let value = value.as_ref();
        if value == LOCAL_HOST_ROW_ID {
            return Err(RemoteHostError::ReservedHostId);
        }
        let valid = !value.is_empty()
            && value.len() <= MAX_REMOTE_HOST_ID_CHARS
            && value
                .bytes()
                .next()
                .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            && value.bytes().all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'-' | b'_' | b'.')
            });
        if valid {
            Ok(Self(value.to_owned()))
        } else {
            Err(RemoteHostError::InvalidHostId)
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RemoteHostId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl AsRef<str> for RemoteHostId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for RemoteHostId {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl FromStr for RemoteHostId {
    type Err = RemoteHostError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

impl Serialize for RemoteHostId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for RemoteHostId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

/// Validated remote endpoint: hostname/IP literal, non-zero port and optional
/// bounded user reference. No shell/command/path characters are accepted.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct RemoteEndpoint {
    hostname: String,
    port: u16,
    user_ref: Option<String>,
}

#[derive(Deserialize)]
struct RemoteEndpointRepr {
    hostname: String,
    port: u16,
    #[serde(default)]
    user_ref: Option<String>,
}

impl RemoteEndpoint {
    pub fn new(hostname: &str, port: u16, user_ref: Option<&str>) -> Result<Self, RemoteHostError> {
        let hostname = normalize_hostname(hostname)?;
        if port == 0 {
            return Err(RemoteHostError::InvalidPort);
        }
        let user_ref = user_ref.map(validate_user_ref).transpose()?;
        Ok(Self {
            hostname,
            port,
            user_ref,
        })
    }

    #[must_use]
    pub fn hostname(&self) -> &str {
        &self.hostname
    }

    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    #[must_use]
    pub fn user_ref(&self) -> Option<&str> {
        self.user_ref.as_deref()
    }
}

impl<'de> Deserialize<'de> for RemoteEndpoint {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let repr = RemoteEndpointRepr::deserialize(deserializer)?;
        Self::new(&repr.hostname, repr.port, repr.user_ref.as_deref())
            .map_err(serde::de::Error::custom)
    }
}

fn normalize_hostname(raw: &str) -> Result<String, RemoteHostError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_REMOTE_HOSTNAME_CHARS {
        return Err(RemoteHostError::InvalidHostname);
    }
    if let Ok(address) = trimmed.parse::<Ipv6Addr>() {
        return Ok(address.to_string());
    }
    if let Ok(address) = trimmed.parse::<Ipv4Addr>() {
        return Ok(address.to_string());
    }
    let lowered = trimmed.to_ascii_lowercase();
    if lowered.starts_with('.') || lowered.ends_with('.') {
        return Err(RemoteHostError::InvalidHostname);
    }
    let labels: Vec<&str> = lowered.split('.').collect();
    if labels.is_empty()
        || labels.iter().any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
    {
        return Err(RemoteHostError::InvalidHostname);
    }
    Ok(lowered)
}

fn validate_user_ref(raw: &str) -> Result<String, RemoteHostError> {
    if raw.is_empty() || raw.len() > MAX_REMOTE_USER_REF_CHARS {
        return Err(RemoteHostError::InvalidUserRef);
    }
    let bytes = raw.as_bytes();
    let first = bytes.first().copied().unwrap_or_default();
    if !(first.is_ascii_alphanumeric() || first == b'_') {
        return Err(RemoteHostError::InvalidUserRef);
    }
    if !bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
    {
        return Err(RemoteHostError::InvalidUserRef);
    }
    Ok(raw.to_owned())
}

/// Closed transport choice: remote observation is SSH read-only only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteTransport {
    #[default]
    SshReadOnly,
}

impl RemoteTransport {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::SshReadOnly => "ssh_read_only",
        }
    }

    #[must_use]
    pub const fn is_read_only(self) -> bool {
        true
    }
}

/// Opaque credential reference. It has no `Serialize` implementation, its
/// `Debug` output is redacted, and it is excluded from serialized host
/// configuration, inventory rows and audit records.
#[derive(Clone)]
pub struct CredentialHandle(String);

impl CredentialHandle {
    pub fn new(value: impl Into<String>) -> Result<Self, RemoteHostError> {
        let value = value.into();
        if value.is_empty()
            || value.len() > MAX_REMOTE_CREDENTIAL_HANDLE_CHARS
            || !value.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err(RemoteHostError::InvalidCredentialHandle);
        }
        Ok(Self(value))
    }
}

impl PartialEq for CredentialHandle {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for CredentialHandle {}

impl Hash for CredentialHandle {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl fmt::Debug for CredentialHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("CredentialHandle(<redacted>)")
    }
}

/// Explicit per-host consent state; default is not requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RemoteConsentState {
    #[default]
    NotRequested,
    Granted {
        decided_at_ms: u64,
    },
    Declined {
        decided_at_ms: u64,
    },
}

impl RemoteConsentState {
    #[must_use]
    pub const fn is_granted(self) -> bool {
        matches!(self, Self::Granted { .. })
    }

    #[must_use]
    pub const fn is_declined(self) -> bool {
        matches!(self, Self::Declined { .. })
    }

    #[must_use]
    pub const fn decided_at_ms(self) -> Option<u64> {
        match self {
            Self::NotRequested => None,
            Self::Granted { decided_at_ms } | Self::Declined { decided_at_ms } => {
                Some(decided_at_ms)
            }
        }
    }

    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::NotRequested => "not_requested",
            Self::Granted { .. } => "granted",
            Self::Declined { .. } => "declined",
        }
    }
}

/// Auditable lifecycle event for one remote host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum RemoteConfigEvent {
    ConsentGranted { decided_at_ms: u64 },
    ConsentDeclined { decided_at_ms: u64 },
    Enabled { at_ms: u64 },
    Disabled { at_ms: u64 },
    Removed { at_ms: u64 },
    HostKeyRecorded { at_ms: u64 },
    HostKeyRevoked { at_ms: u64 },
}

impl RemoteConfigEvent {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::ConsentGranted { .. } => "consent_granted",
            Self::ConsentDeclined { .. } => "consent_declined",
            Self::Enabled { .. } => "enabled",
            Self::Disabled { .. } => "disabled",
            Self::Removed { .. } => "removed",
            Self::HostKeyRecorded { .. } => "host_key_recorded",
            Self::HostKeyRevoked { .. } => "host_key_revoked",
        }
    }
}

/// Bounded retry policy. Delays are computed purely from caller-supplied
/// attempt counts; no clock, sleep or timer exists here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteRetryPolicy {
    pub max_retries: u8,
    pub base_backoff_ms: u64,
    pub max_backoff_ms: u64,
}

impl Default for RemoteRetryPolicy {
    fn default() -> Self {
        Self {
            max_retries: DEFAULT_REMOTE_RETRIES,
            base_backoff_ms: DEFAULT_REMOTE_BACKOFF_MS,
            max_backoff_ms: DEFAULT_REMOTE_MAX_BACKOFF_MS,
        }
    }
}

impl RemoteRetryPolicy {
    pub fn validate(&self) -> Result<(), RemoteHostError> {
        if self.max_retries > MAX_REMOTE_RETRIES
            || self.base_backoff_ms < MIN_REMOTE_BACKOFF_MS
            || self.max_backoff_ms < self.base_backoff_ms
            || self.max_backoff_ms > MAX_REMOTE_BACKOFF_MS
        {
            return Err(RemoteHostError::InvalidRetryPolicy);
        }
        Ok(())
    }
}
