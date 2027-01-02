//! Pure bounded request evaluation, schema negotiation, retry policy and
//! remote observation identity for read-only remote hosts (OPS-0906).
//!
//! Everything here is a pure decision over caller-supplied timestamps and
//! transport/probe state. No clock is read and no I/O is performed. Every
//! failure stays a distinct typed [`RemoteOutcome`]; missing observations are
//! typed unavailable states instead of zeros, and remote process references
//! carry the host id so they can never merge with local process identity.

use serde::{Deserialize, Serialize};

use crate::core::process::ProcessLiveKey;

use super::config::RemoteHostConfig;
use super::host_key::{HostKeyFingerprint, HostKeyVerificationOutcome, verify_host_key};
use super::types::{
    REMOTE_HOST_SCHEMA_VERSION, REMOTE_MIN_COMPATIBLE_SCHEMA_VERSION, RemoteHostError,
    RemoteHostId, RemoteRetryPolicy,
};

/// Result of negotiating a remote observation schema revision against the
/// locally supported revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "compatibility", rename_all = "snake_case")]
pub enum RemoteSchemaCompatibility {
    /// Requested revision matches the supported revision exactly.
    Current,
    /// Requested revision is older but still supported.
    OlderCompatible { found: u32, supported: u32 },
    /// Requested revision is newer than this host understands.
    NewerIncompatible { found: u32, supported: u32 },
    /// Requested revision is below the compatibility floor.
    InvalidVersion { found: u32 },
}

impl RemoteSchemaCompatibility {
    /// Whether a remote peer with this revision may be observed.
    #[must_use]
    pub const fn is_compatible(self) -> bool {
        matches!(self, Self::Current | Self::OlderCompatible { .. })
    }
}

/// Negotiate a remote schema revision against an explicit supported
/// revision. Only current or older-supported revisions are compatible.
#[must_use]
#[rustfmt::skip]
pub const fn negotiate_remote_schema(found: u32, supported: u32) -> RemoteSchemaCompatibility {
    if found == supported {
        RemoteSchemaCompatibility::Current
    } else if found > supported {
        RemoteSchemaCompatibility::NewerIncompatible { found, supported }
    } else if found < REMOTE_MIN_COMPATIBLE_SCHEMA_VERSION {
        RemoteSchemaCompatibility::InvalidVersion { found }
    } else {
        RemoteSchemaCompatibility::OlderCompatible { found, supported }
    }
}

/// Distinct typed outcome of one remote host request/state decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteOutcome {
    Offline,
    Stale,
    AuthFailed,
    HostKeyMismatch,
    HostKeyUnknown,
    VersionIncompatible,
    Timeout,
    OverLimit,
    Denied,
    Success,
}

impl RemoteOutcome {
    /// Every outcome, in declaration order.
    pub const ALL: [Self; 10] = [
        Self::Offline,
        Self::Stale,
        Self::AuthFailed,
        Self::HostKeyMismatch,
        Self::HostKeyUnknown,
        Self::VersionIncompatible,
        Self::Timeout,
        Self::OverLimit,
        Self::Denied,
        Self::Success,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::Stale => "stale",
            Self::AuthFailed => "auth_failed",
            Self::HostKeyMismatch => "host_key_mismatch",
            Self::HostKeyUnknown => "host_key_unknown",
            Self::VersionIncompatible => "version_incompatible",
            Self::Timeout => "timeout",
            Self::OverLimit => "over_limit",
            Self::Denied => "denied",
            Self::Success => "success",
        }
    }

    /// Whether a fresh observation was produced.
    #[must_use]
    pub const fn is_success(self) -> bool {
        matches!(self, Self::Success)
    }

    /// Whether the outcome is a transient transport failure worth retrying.
    /// Host-key, auth, version, denial and limit failures are never retried.
    #[must_use]
    pub const fn is_retryable(self) -> bool {
        matches!(self, Self::Offline | Self::Timeout)
    }
}

/// Caller-supplied probe state for one pure evaluation. Timestamps and elapsed
/// time are supplied by the caller; no clock is read here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub struct RemoteHostProbe<'a> {
    pub now_ms: u64,
    pub online: bool,
    pub authenticated: bool,
    pub presented_host_key: Option<&'a HostKeyFingerprint>,
    pub remote_schema_version: Option<u32>,
    pub elapsed_ms: u64,
    pub active_requests: usize,
    pub response_bytes: Option<usize>,
}

/// Pure bounded evaluation of one remote host request/state at a supplied
/// probe instant.
///
/// The checks are ordered: opt-in gate, reachability, authentication, host
/// key verification, schema compatibility, concurrency budget, timeout,
/// response size cap and response presence. A missing response is a typed
/// [`RemoteOutcome::Stale`], never a successful or zero-valued observation.
#[must_use]
pub fn evaluate_remote_request(
    config: &RemoteHostConfig,
    probe: &RemoteHostProbe<'_>,
) -> RemoteOutcome {
    if !config.is_polling_enabled() {
        return RemoteOutcome::Denied;
    }
    if !probe.online {
        return RemoteOutcome::Offline;
    }
    if !probe.authenticated {
        return RemoteOutcome::AuthFailed;
    }
    match verify_host_key(config.host_key.as_ref(), probe.presented_host_key) {
        HostKeyVerificationOutcome::Match => {}
        HostKeyVerificationOutcome::Mismatch | HostKeyVerificationOutcome::Revoked => {
            return RemoteOutcome::HostKeyMismatch;
        }
        HostKeyVerificationOutcome::Unknown => return RemoteOutcome::HostKeyUnknown,
    }
    let Some(version) = probe.remote_schema_version else {
        return RemoteOutcome::VersionIncompatible;
    };
    if !negotiate_remote_schema(version, REMOTE_HOST_SCHEMA_VERSION).is_compatible() {
        return RemoteOutcome::VersionIncompatible;
    }
    if probe.active_requests >= config.max_concurrent_requests {
        return RemoteOutcome::OverLimit;
    }
    if probe.elapsed_ms >= config.request_timeout_ms {
        return RemoteOutcome::Timeout;
    }
    match probe.response_bytes {
        Some(bytes) if bytes > config.max_response_bytes => RemoteOutcome::OverLimit,
        Some(_) => RemoteOutcome::Success,
        None => RemoteOutcome::Stale,
    }
}

/// Identity of a process observed on a remote host. It carries the remote
/// host id in addition to the PID/start token, so the same PID on a different
/// host (or locally) can never collide with it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RemoteProcessRef {
    host_id: RemoteHostId,
    process: ProcessLiveKey,
}

impl RemoteProcessRef {
    /// Construct a remote process reference from a remote host id and a
    /// validated PID/start-token pair.
    pub fn new(host_id: RemoteHostId, pid: u32, start_token: u64) -> Result<Self, RemoteHostError> {
        let process = ProcessLiveKey::new(pid, start_token)
            .ok_or(RemoteHostError::InvalidProcessReference)?;
        Ok(Self { host_id, process })
    }

    /// Remote host this process reference belongs to.
    #[must_use]
    pub const fn host_id(&self) -> &RemoteHostId {
        &self.host_id
    }

    /// Remote PID.
    #[must_use]
    pub const fn pid(&self) -> u32 {
        self.process.pid()
    }

    /// Remote provider-issued start token.
    #[must_use]
    pub const fn start_token(&self) -> u64 {
        self.process.start_token()
    }

    /// Provider-neutral key scoped to the remote host.
    #[must_use]
    pub const fn live_key(&self) -> ProcessLiveKey {
        self.process
    }

    /// Stable, host-scoped key distinct from every local process key.
    #[must_use]
    pub fn stable_key(&self) -> String {
        format!(
            "remote:{}:{}",
            self.host_id.as_str(),
            self.process.stable_key()
        )
    }
}

/// Typed observation envelope: a fresh observed payload or a typed
/// unavailable outcome. Unavailable observations never fabricate zero data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RemoteObservation<T> {
    Observed {
        host_id: RemoteHostId,
        observed_at_ms: u64,
        payload: T,
    },
    Unavailable {
        host_id: RemoteHostId,
        outcome: RemoteOutcome,
        last_success_ms: Option<u64>,
    },
}

impl<T> RemoteObservation<T> {
    /// Construct an observed payload.
    #[must_use]
    pub const fn observed(host_id: RemoteHostId, observed_at_ms: u64, payload: T) -> Self {
        Self::Observed {
            host_id,
            observed_at_ms,
            payload,
        }
    }

    /// Construct a typed unavailable observation.
    #[must_use]
    pub const fn unavailable(
        host_id: RemoteHostId,
        outcome: RemoteOutcome,
        last_success_ms: Option<u64>,
    ) -> Self {
        Self::Unavailable {
            host_id,
            outcome,
            last_success_ms,
        }
    }

    /// Whether a real observation payload is present.
    #[must_use]
    pub const fn is_observed(&self) -> bool {
        matches!(self, Self::Observed { .. })
    }

    /// Typed outcome (`Success` only for an observed payload).
    #[must_use]
    pub const fn outcome(&self) -> RemoteOutcome {
        match self {
            Self::Observed { .. } => RemoteOutcome::Success,
            Self::Unavailable { outcome, .. } => *outcome,
        }
    }

    /// Host this observation belongs to.
    #[must_use]
    pub const fn host_id(&self) -> &RemoteHostId {
        match self {
            Self::Observed { host_id, .. } | Self::Unavailable { host_id, .. } => host_id,
        }
    }

    /// Observed payload, if available.
    #[must_use]
    pub const fn payload(&self) -> Option<&T> {
        match self {
            Self::Observed { payload, .. } => Some(payload),
            Self::Unavailable { .. } => None,
        }
    }

    /// Observation timestamp, if available.
    #[must_use]
    pub const fn observed_at_ms(&self) -> Option<u64> {
        match self {
            Self::Observed { observed_at_ms, .. } => Some(*observed_at_ms),
            Self::Unavailable { .. } => None,
        }
    }

    /// Last historical successful observation time, if any.
    #[must_use]
    pub const fn last_success_ms(&self) -> Option<u64> {
        match self {
            Self::Observed { .. } => None,
            Self::Unavailable {
                last_success_ms, ..
            } => *last_success_ms,
        }
    }
}

/// One bounded retry step produced by a pure retry decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteRetryStep {
    /// Zero-based retry index (`0` is the first retry after the initial try).
    pub retry_index: u8,
    /// Caller-applied delay before the retry; no timer lives here.
    pub delay_ms: u64,
}

impl RemoteRetryPolicy {
    /// Total attempts (initial try plus bounded retries).
    #[must_use]
    pub const fn max_attempts(&self) -> u8 {
        self.max_retries.saturating_add(1)
    }

    /// Exponential backoff for a zero-based retry index, capped by the policy
    /// ceiling. Returns `None` once the bounded retry budget is exhausted or
    /// when the policy is invalid, so retries can never storm.
    #[must_use]
    pub fn retry_delay_ms(&self, retries_used: u8) -> Option<u64> {
        if self.validate().is_err() || retries_used >= self.max_retries {
            return None;
        }
        let factor = 1_u64
            .checked_shl(u32::from(retries_used))
            .unwrap_or(u64::MAX);
        let delay = self.base_backoff_ms.saturating_mul(factor);
        Some(delay.min(self.max_backoff_ms))
    }

    /// Pure retry decision for a supplied outcome and retries already spent.
    #[must_use]
    pub fn plan_retry(&self, outcome: RemoteOutcome, retries_used: u8) -> Option<RemoteRetryStep> {
        if !outcome.is_retryable() {
            return None;
        }
        let delay_ms = self.retry_delay_ms(retries_used)?;
        Some(RemoteRetryStep {
            retry_index: retries_used,
            delay_ms,
        })
    }
}
