//! SSH host key fingerprint model and fail-closed verification (OPS-0906).
//!
//! Verification compares a caller-supplied presented fingerprint against an
//! explicitly recorded fingerprint. An absent recording, an absent presented
//! key, a mismatch or a revoked key never falls back to trust-on-first-use.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};

use super::types::RemoteHostError;

/// Length of the hexadecimal SHA-256 fingerprint digest.
pub const HOST_KEY_DIGEST_HEX_CHARS: usize = 64;

/// Supported SSH host key algorithms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostKeyAlgorithm {
    Ed25519,
    EcdsaSha256,
    RsaSha256,
}

impl HostKeyAlgorithm {
    pub const ALL: [Self; 3] = [Self::Ed25519, Self::EcdsaSha256, Self::RsaSha256];

    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Ed25519 => "ed25519",
            Self::EcdsaSha256 => "ecdsa_sha256",
            Self::RsaSha256 => "rsa_sha256",
        }
    }
}

/// Validated host key fingerprint: algorithm plus lowercase hexadecimal digest.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct HostKeyFingerprint {
    algorithm: HostKeyAlgorithm,
    digest_hex: String,
}

#[derive(Deserialize)]
struct HostKeyFingerprintRepr {
    algorithm: HostKeyAlgorithm,
    digest_hex: String,
}

impl HostKeyFingerprint {
    pub fn new(
        algorithm: HostKeyAlgorithm,
        digest_hex: impl AsRef<str>,
    ) -> Result<Self, RemoteHostError> {
        let digest = digest_hex.as_ref();
        if digest.len() != HOST_KEY_DIGEST_HEX_CHARS
            || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(RemoteHostError::InvalidHostKeyFingerprint);
        }
        Ok(Self {
            algorithm,
            digest_hex: digest.to_ascii_lowercase(),
        })
    }

    #[must_use]
    pub const fn algorithm(&self) -> HostKeyAlgorithm {
        self.algorithm
    }

    #[must_use]
    pub fn digest_hex(&self) -> &str {
        &self.digest_hex
    }
}

impl<'de> Deserialize<'de> for HostKeyFingerprint {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let repr = HostKeyFingerprintRepr::deserialize(deserializer)?;
        Self::new(repr.algorithm, repr.digest_hex).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for HostKeyFingerprint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}:{}",
            self.algorithm.stable_code(),
            self.digest_hex
        )
    }
}

/// Explicitly recorded host key. It is only created through an explicit
/// recording action; verification never creates or updates it silently.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RecordedHostKey {
    pub fingerprint: HostKeyFingerprint,
    pub recorded_at_ms: u64,
    #[serde(default)]
    pub revoked_at_ms: Option<u64>,
}

impl RecordedHostKey {
    #[must_use]
    pub const fn new(fingerprint: HostKeyFingerprint, recorded_at_ms: u64) -> Self {
        Self {
            fingerprint,
            recorded_at_ms,
            revoked_at_ms: None,
        }
    }

    #[must_use]
    pub const fn is_revoked(&self) -> bool {
        self.revoked_at_ms.is_some()
    }

    pub fn revoke(&mut self, at_ms: u64) {
        self.revoked_at_ms = Some(at_ms);
    }
}

/// Outcome of verifying a presented host key against the recorded key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostKeyVerificationOutcome {
    Match,
    Mismatch,
    Unknown,
    Revoked,
}

impl HostKeyVerificationOutcome {
    pub const ALL: [Self; 4] = [Self::Match, Self::Mismatch, Self::Unknown, Self::Revoked];

    /// Only an exact match permits the request to proceed.
    #[must_use]
    pub const fn is_allowed(self) -> bool {
        matches!(self, Self::Match)
    }

    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Match => "match",
            Self::Mismatch => "mismatch",
            Self::Unknown => "unknown",
            Self::Revoked => "revoked",
        }
    }

    /// Convert a non-match into its typed fail-closed error.
    pub fn require_verified(self) -> Result<(), RemoteHostError> {
        match self {
            Self::Match => Ok(()),
            Self::Mismatch => Err(RemoteHostError::HostKeyMismatch),
            Self::Unknown => Err(RemoteHostError::HostKeyUnknown),
            Self::Revoked => Err(RemoteHostError::HostKeyRevoked),
        }
    }
}

/// Verify a presented host key against the recorded key, failing closed when
/// either side is missing, the key changed or the recording is revoked.
#[must_use]
pub fn verify_host_key(
    recorded: Option<&RecordedHostKey>,
    presented: Option<&HostKeyFingerprint>,
) -> HostKeyVerificationOutcome {
    let Some(recorded) = recorded else {
        return HostKeyVerificationOutcome::Unknown;
    };
    if recorded.is_revoked() {
        return HostKeyVerificationOutcome::Revoked;
    }
    let Some(presented) = presented else {
        return HostKeyVerificationOutcome::Unknown;
    };
    if presented == &recorded.fingerprint {
        HostKeyVerificationOutcome::Match
    } else {
        HostKeyVerificationOutcome::Mismatch
    }
}
