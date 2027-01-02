//! Read-only remote host observation and multi-host inventory contract
//! (OPS-0906, OPS-0907, ADR-072).
//!
//! Remote hosts are an explicit trust boundary: observation is read-only over
//! SSH through a closed command allowlist, every host is default off with
//! explicit per-host consent, SSH host keys must match an explicitly recorded
//! fingerprint (unknown, mismatched or revoked keys fail closed), and every
//! request is bounded by schema version, timeout, concurrency and response
//! size caps. Missing or failed observations stay distinct typed outcomes
//! (never zero, an empty list or a fresh snapshot), remote process identity
//! carries the remote host id so it can never merge with local identity, and
//! multi-host inventory rows list the local host explicitly and separately
//! from remote hosts in deterministic sorted order.
//!
//! Nothing here reads a clock, opens a socket, spawns a process or performs
//! network I/O: the transport adapter is injected by an outer layer and every
//! timestamp and probe state is caller-supplied. Credential handles are opaque
//! and never serialized, formatted in the clear, or stored in inventory rows
//! or audit entries.
//!
//! # Module map
//!
//! * [`types`] — validated host id, endpoint, read-only transport, opaque
//!   credential handle, consent/lifecycle events and bounded retry policy.
//! * [`host_key`] — recorded SSH host key fingerprints and fail-closed
//!   verification outcomes.
//! * [`config`] — per-host default-off configuration and explicit lifecycle.
//! * [`allowlist`] — closed read-only command allowlist with bounded typed
//!   parameters and typed rejection of unknown/invalid input.
//! * [`plan`] — pure request evaluator, schema negotiation, bounded retry
//!   planning, host-scoped remote process identity and typed observations.
//! * [`inventory`] — multi-host rows, local row separation, capability summary
//!   and bounded read audit log.

mod allowlist;
mod config;
mod host_key;
mod inventory;
mod plan;
mod types;

pub use allowlist::{
    DEFAULT_REMOTE_LIMIT, MAX_REMOTE_HISTORY_POINTS, MAX_REMOTE_PARAMS_BYTES,
    MAX_REMOTE_RESULT_ROWS, RemoteCommand, RemoteCommandParameters, RemoteCommandRequest,
};
pub use config::RemoteHostConfig;
pub use host_key::{
    HOST_KEY_DIGEST_HEX_CHARS, HostKeyAlgorithm, HostKeyFingerprint, HostKeyVerificationOutcome,
    RecordedHostKey, verify_host_key,
};
pub use inventory::{
    HostInventoryIdentity, HostInventoryRow, HostRowState, MultiHostInventory, RemoteAuditEntry,
    RemoteAuditLog, RemoteCapabilitySummary,
};
pub use plan::{
    RemoteHostProbe, RemoteObservation, RemoteOutcome, RemoteProcessRef, RemoteRetryStep,
    RemoteSchemaCompatibility, evaluate_remote_request, negotiate_remote_schema,
};
pub use types::{
    CredentialHandle, DEFAULT_REMOTE_BACKOFF_MS, DEFAULT_REMOTE_CONCURRENT_REQUESTS,
    DEFAULT_REMOTE_MAX_BACKOFF_MS, DEFAULT_REMOTE_RESPONSE_BYTES, DEFAULT_REMOTE_RETRIES,
    DEFAULT_REMOTE_STALE_AFTER_MS, DEFAULT_REMOTE_TIMEOUT_MS, LOCAL_HOST_ROW_ID,
    MAX_REMOTE_AUDIT_ENTRIES, MAX_REMOTE_BACKOFF_MS, MAX_REMOTE_CONCURRENT_REQUESTS,
    MAX_REMOTE_CREDENTIAL_HANDLE_CHARS, MAX_REMOTE_HOST_ID_CHARS, MAX_REMOTE_HOSTNAME_CHARS,
    MAX_REMOTE_HOSTS, MAX_REMOTE_RESPONSE_BYTES, MAX_REMOTE_RETRIES, MAX_REMOTE_STALE_AFTER_MS,
    MAX_REMOTE_TIMEOUT_MS, MAX_REMOTE_USER_REF_CHARS, MIN_REMOTE_BACKOFF_MS,
    MIN_REMOTE_CONCURRENT_REQUESTS, MIN_REMOTE_RESPONSE_BYTES, MIN_REMOTE_STALE_AFTER_MS,
    MIN_REMOTE_TIMEOUT_MS, REMOTE_HOST_SCHEMA_ID, REMOTE_HOST_SCHEMA_VERSION,
    REMOTE_MIN_COMPATIBLE_SCHEMA_VERSION, RemoteConfigEvent, RemoteConsentState, RemoteEndpoint,
    RemoteHostError, RemoteHostId, RemoteRetryPolicy, RemoteTransport,
};

#[cfg(test)]
#[path = "../../tests/headless/core_core_remote_host_tests.rs"]
mod tests;
