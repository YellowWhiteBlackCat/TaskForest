//! Per-host remote observation configuration and opt-in lifecycle (OPS-0906).
//!
//! Every host starts disabled with no consent. Enabling is a separate explicit
//! action after consent; disabling or declining consent stops polling
//! immediately, and removal is owned by the host registry. Credential handles
//! are never serialized as part of the configuration document.

use serde::{Deserialize, Serialize};

use super::host_key::{HostKeyFingerprint, RecordedHostKey};
use super::types::{
    CredentialHandle, DEFAULT_REMOTE_CONCURRENT_REQUESTS, DEFAULT_REMOTE_RESPONSE_BYTES,
    DEFAULT_REMOTE_STALE_AFTER_MS, DEFAULT_REMOTE_TIMEOUT_MS, MAX_REMOTE_CONCURRENT_REQUESTS,
    MAX_REMOTE_RESPONSE_BYTES, MAX_REMOTE_STALE_AFTER_MS, MAX_REMOTE_TIMEOUT_MS,
    MIN_REMOTE_CONCURRENT_REQUESTS, MIN_REMOTE_RESPONSE_BYTES, MIN_REMOTE_STALE_AFTER_MS,
    MIN_REMOTE_TIMEOUT_MS, RemoteConfigEvent, RemoteConsentState, RemoteEndpoint, RemoteHostError,
    RemoteHostId, RemoteRetryPolicy, RemoteTransport,
};

/// Serializable per-host configuration with default-off, explicit-consent
/// semantics. The credential handle is intentionally excluded from serde.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemoteHostConfig {
    pub host_id: RemoteHostId,
    pub endpoint: RemoteEndpoint,
    pub transport: RemoteTransport,
    #[serde(skip)]
    pub credential: Option<CredentialHandle>,
    pub consent: RemoteConsentState,
    pub enabled: bool,
    #[serde(default)]
    pub host_key: Option<RecordedHostKey>,
    pub request_timeout_ms: u64,
    pub max_concurrent_requests: usize,
    pub max_response_bytes: usize,
    pub retry_policy: RemoteRetryPolicy,
    pub stale_after_ms: u64,
}

impl RemoteHostConfig {
    /// Create a default-off host with conservative bounds and no consent.
    #[must_use]
    pub fn new(host_id: RemoteHostId, endpoint: RemoteEndpoint) -> Self {
        Self {
            host_id,
            endpoint,
            transport: RemoteTransport::SshReadOnly,
            credential: None,
            consent: RemoteConsentState::NotRequested,
            enabled: false,
            host_key: None,
            request_timeout_ms: DEFAULT_REMOTE_TIMEOUT_MS,
            max_concurrent_requests: DEFAULT_REMOTE_CONCURRENT_REQUESTS,
            max_response_bytes: DEFAULT_REMOTE_RESPONSE_BYTES,
            retry_policy: RemoteRetryPolicy::default(),
            stale_after_ms: DEFAULT_REMOTE_STALE_AFTER_MS,
        }
    }

    /// Whether polling is permitted: enabled plus explicit granted consent.
    #[must_use]
    pub const fn is_polling_enabled(&self) -> bool {
        self.enabled && self.consent.is_granted()
    }

    /// Pure validation of every bounded field and the consent gate.
    pub fn validate(&self) -> Result<(), RemoteHostError> {
        if !(MIN_REMOTE_TIMEOUT_MS..=MAX_REMOTE_TIMEOUT_MS).contains(&self.request_timeout_ms) {
            return Err(RemoteHostError::RequestTimeoutOutOfRange {
                value_ms: self.request_timeout_ms,
                minimum_ms: MIN_REMOTE_TIMEOUT_MS,
                maximum_ms: MAX_REMOTE_TIMEOUT_MS,
            });
        }
        if !(MIN_REMOTE_CONCURRENT_REQUESTS..=MAX_REMOTE_CONCURRENT_REQUESTS)
            .contains(&self.max_concurrent_requests)
        {
            return Err(RemoteHostError::ConcurrencyOutOfRange {
                value: self.max_concurrent_requests,
                minimum: MIN_REMOTE_CONCURRENT_REQUESTS,
                maximum: MAX_REMOTE_CONCURRENT_REQUESTS,
            });
        }
        if !(MIN_REMOTE_RESPONSE_BYTES..=MAX_REMOTE_RESPONSE_BYTES)
            .contains(&self.max_response_bytes)
        {
            return Err(RemoteHostError::ResponseLimitOutOfRange {
                value_bytes: self.max_response_bytes,
                minimum_bytes: MIN_REMOTE_RESPONSE_BYTES,
                maximum_bytes: MAX_REMOTE_RESPONSE_BYTES,
            });
        }
        if !(MIN_REMOTE_STALE_AFTER_MS..=MAX_REMOTE_STALE_AFTER_MS).contains(&self.stale_after_ms) {
            return Err(RemoteHostError::StaleThresholdOutOfRange {
                value_ms: self.stale_after_ms,
                minimum_ms: MIN_REMOTE_STALE_AFTER_MS,
                maximum_ms: MAX_REMOTE_STALE_AFTER_MS,
            });
        }
        self.retry_policy.validate()?;
        if self.enabled {
            match self.consent {
                RemoteConsentState::Granted { .. } => {}
                RemoteConsentState::NotRequested => {
                    return Err(RemoteHostError::ConsentRequired);
                }
                RemoteConsentState::Declined { .. } => {
                    return Err(RemoteHostError::ConsentDeclined);
                }
            }
        }
        Ok(())
    }

    /// Record explicit consent; enabling remains a separate action.
    pub fn grant_consent(&mut self, decided_at_ms: u64) -> RemoteConfigEvent {
        self.consent = RemoteConsentState::Granted { decided_at_ms };
        RemoteConfigEvent::ConsentGranted { decided_at_ms }
    }

    /// Decline consent and stop polling immediately.
    pub fn decline_consent(&mut self, decided_at_ms: u64) -> RemoteConfigEvent {
        self.consent = RemoteConsentState::Declined { decided_at_ms };
        self.enabled = false;
        RemoteConfigEvent::ConsentDeclined { decided_at_ms }
    }

    /// Enable polling only after explicit consent has been granted.
    pub fn enable(&mut self, at_ms: u64) -> Result<RemoteConfigEvent, RemoteHostError> {
        match self.consent {
            RemoteConsentState::Granted { .. } => {}
            RemoteConsentState::NotRequested => {
                return Err(RemoteHostError::ConsentRequired);
            }
            RemoteConsentState::Declined { .. } => {
                return Err(RemoteHostError::ConsentDeclined);
            }
        }
        self.enabled = true;
        if let Err(error) = self.validate() {
            self.enabled = false;
            return Err(error);
        }
        Ok(RemoteConfigEvent::Enabled { at_ms })
    }

    /// Disable polling immediately.
    pub fn disable(&mut self, at_ms: u64) -> RemoteConfigEvent {
        self.enabled = false;
        RemoteConfigEvent::Disabled { at_ms }
    }

    /// Explicitly record a host key fingerprint. This is the only path that
    /// creates a recording; verification never trusts an unseen key.
    pub fn record_host_key(
        &mut self,
        fingerprint: HostKeyFingerprint,
        at_ms: u64,
    ) -> RemoteConfigEvent {
        self.host_key = Some(RecordedHostKey::new(fingerprint, at_ms));
        RemoteConfigEvent::HostKeyRecorded { at_ms }
    }

    /// Revoke the recorded host key; subsequent verification fails closed.
    pub fn revoke_host_key(&mut self, at_ms: u64) -> Result<RemoteConfigEvent, RemoteHostError> {
        let Some(record) = self.host_key.as_mut() else {
            return Err(RemoteHostError::HostKeyUnknown);
        };
        record.revoke(at_ms);
        Ok(RemoteConfigEvent::HostKeyRevoked { at_ms })
    }
}
