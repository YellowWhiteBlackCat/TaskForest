//! Multi-host inventory: explicit local and remote host rows, typed connection
//! states, bounded capability summaries and a bounded audit log (OPS-0907).
//!
//! The local host row is explicit and never merged with remote rows; remote
//! identities, endpoints, observed versions and capabilities stay separate per
//! host. Rows are deterministically ordered (local first, then remote hosts by
//! ascending host id) and both host count and audit length are bounded.
//! Credentials and raw payloads are never stored in rows or audit entries.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use super::allowlist::RemoteCommand;
use super::config::RemoteHostConfig;
use super::host_key::HostKeyFingerprint;
use super::plan::{RemoteHostProbe, RemoteOutcome, evaluate_remote_request};
use super::types::{
    LOCAL_HOST_ROW_ID, MAX_REMOTE_AUDIT_ENTRIES, MAX_REMOTE_HOSTS, RemoteConfigEvent,
    RemoteEndpoint, RemoteHostError, RemoteHostId,
};

/// Bounded capability manifest summary advertised by a remote host. Commands
/// are deduplicated, sorted in canonical order and capped at the allowlist
/// size.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct RemoteCapabilitySummary {
    schema_version: Option<u32>,
    commands: Vec<RemoteCommand>,
}

#[derive(Deserialize)]
struct RemoteCapabilitySummaryRepr {
    #[serde(default)]
    schema_version: Option<u32>,
    #[serde(default)]
    commands: Vec<RemoteCommand>,
}

impl RemoteCapabilitySummary {
    /// Construct a normalized capability summary for a schema revision.
    #[must_use]
    pub fn new(schema_version: u32, commands: impl IntoIterator<Item = RemoteCommand>) -> Self {
        Self {
            schema_version: Some(schema_version),
            commands: normalize_commands(commands),
        }
    }

    /// Return a normalized clone of this summary (deduplicated, sorted,
    /// bounded).
    #[must_use]
    pub fn normalized(&self) -> Self {
        Self {
            schema_version: self.schema_version,
            commands: normalize_commands(self.commands.iter().copied()),
        }
    }

    /// Schema revision advertised with the manifest, if any.
    #[must_use]
    pub const fn schema_version(&self) -> Option<u32> {
        self.schema_version
    }

    /// Normalized supported command list.
    #[must_use]
    pub fn commands(&self) -> &[RemoteCommand] {
        &self.commands
    }

    /// Number of advertised commands (bounded by the allowlist size).
    #[must_use]
    pub fn command_count(&self) -> usize {
        self.commands.len()
    }

    /// Whether the remote advertises support for one allowlisted command.
    #[must_use]
    pub fn supports(&self, command: RemoteCommand) -> bool {
        self.commands.contains(&command)
    }
}

fn normalize_commands(commands: impl IntoIterator<Item = RemoteCommand>) -> Vec<RemoteCommand> {
    let mut normalized = Vec::new();
    let scan_limit = RemoteCommand::ALL.len().saturating_mul(4);
    for command in commands.into_iter().take(scan_limit) {
        if !normalized.contains(&command) {
            normalized.push(command);
            if normalized.len() >= RemoteCommand::ALL.len() {
                break;
            }
        }
    }
    normalized.sort();
    normalized
}

impl<'de> Deserialize<'de> for RemoteCapabilitySummary {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let repr = RemoteCapabilitySummaryRepr::deserialize(deserializer)?;
        Ok(Self {
            schema_version: repr.schema_version,
            commands: normalize_commands(repr.commands),
        })
    }
}

/// Identity of one inventory row: the explicit local host or one remote host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostInventoryIdentity {
    Local,
    Remote {
        host_id: RemoteHostId,
        endpoint: RemoteEndpoint,
    },
}

impl HostInventoryIdentity {
    /// Whether this is the explicit local host row.
    #[must_use]
    pub const fn is_local(&self) -> bool {
        matches!(self, Self::Local)
    }

    /// Stable row identifier (`local` for the local row).
    #[must_use]
    pub fn host_id(&self) -> &str {
        match self {
            Self::Local => LOCAL_HOST_ROW_ID,
            Self::Remote { host_id, .. } => host_id.as_str(),
        }
    }

    /// Remote host id, or `None` for the local row.
    #[must_use]
    pub fn remote_host_id(&self) -> Option<&RemoteHostId> {
        match self {
            Self::Local => None,
            Self::Remote { host_id, .. } => Some(host_id),
        }
    }
}

/// Connection/observation state shown on one inventory row. `Fresh` is the
/// only state that carries a current remote observation; `Local` belongs only
/// to the local host row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostRowState {
    Local,
    Disabled,
    Fresh,
    Stale,
    Offline,
    AuthFailed,
    HostKeyMismatch,
    HostKeyUnknown,
    VersionIncompatible,
    Timeout,
    OverLimit,
    Denied,
}

impl HostRowState {
    /// Whether the row carries a fresh remote observation.
    #[must_use]
    pub const fn is_fresh(self) -> bool {
        matches!(self, Self::Fresh)
    }

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Disabled => "disabled",
            Self::Fresh => "fresh",
            Self::Stale => "stale",
            Self::Offline => "offline",
            Self::AuthFailed => "auth_failed",
            Self::HostKeyMismatch => "host_key_mismatch",
            Self::HostKeyUnknown => "host_key_unknown",
            Self::VersionIncompatible => "version_incompatible",
            Self::Timeout => "timeout",
            Self::OverLimit => "over_limit",
            Self::Denied => "denied",
        }
    }

    /// Project a remote outcome onto the row state vocabulary.
    #[must_use]
    pub const fn from_outcome(outcome: RemoteOutcome) -> Self {
        match outcome {
            RemoteOutcome::Success => Self::Fresh,
            RemoteOutcome::Stale => Self::Stale,
            RemoteOutcome::Offline => Self::Offline,
            RemoteOutcome::AuthFailed => Self::AuthFailed,
            RemoteOutcome::HostKeyMismatch => Self::HostKeyMismatch,
            RemoteOutcome::HostKeyUnknown => Self::HostKeyUnknown,
            RemoteOutcome::VersionIncompatible => Self::VersionIncompatible,
            RemoteOutcome::Timeout => Self::Timeout,
            RemoteOutcome::OverLimit => Self::OverLimit,
            RemoteOutcome::Denied => Self::Denied,
        }
    }
}

/// One deterministic host list row. Remote rows never carry credentials or raw
/// payloads; the local row carries no remote endpoint or remote observation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostInventoryRow {
    pub identity: HostInventoryIdentity,
    pub state: HostRowState,
    pub last_success_ms: Option<u64>,
    pub observed_version: Option<u32>,
    pub capabilities: RemoteCapabilitySummary,
}

/// One bounded remote read audit entry: timestamp, host id, allowlisted
/// command token, typed outcome and delivered result size. Credentials, raw
/// arguments and raw payloads are never stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteAuditEntry {
    pub recorded_at_ms: u64,
    pub host_id: RemoteHostId,
    pub command: RemoteCommand,
    pub outcome: RemoteOutcome,
    pub result_size_bytes: Option<usize>,
}

/// Bounded audit log; oldest entries are dropped first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RemoteAuditLog {
    entries: Vec<RemoteAuditEntry>,
    capacity: usize,
}

#[derive(Deserialize)]
struct RemoteAuditLogRepr {
    #[serde(default)]
    entries: Vec<RemoteAuditEntry>,
    #[serde(default = "default_audit_capacity")]
    capacity: usize,
}

fn default_audit_capacity() -> usize {
    MAX_REMOTE_AUDIT_ENTRIES
}

impl Default for RemoteAuditLog {
    fn default() -> Self {
        Self::new(MAX_REMOTE_AUDIT_ENTRIES)
    }
}

impl RemoteAuditLog {
    /// Create an audit log with a clamped positive capacity.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: Vec::new(),
            capacity: capacity.clamp(1, MAX_REMOTE_AUDIT_ENTRIES),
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
    pub fn entries(&self) -> &[RemoteAuditEntry] {
        &self.entries
    }

    /// Append one entry, dropping the oldest when at capacity.
    pub fn record(&mut self, entry: RemoteAuditEntry) {
        if self.entries.len() >= self.capacity {
            self.entries.remove(0);
        }
        self.entries.push(entry);
    }
}

impl<'de> Deserialize<'de> for RemoteAuditLog {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let repr = RemoteAuditLogRepr::deserialize(deserializer)?;
        let mut log = Self::new(repr.capacity);
        for entry in repr.entries {
            log.record(entry);
        }
        Ok(log)
    }
}

#[derive(Clone, Debug)]
struct RegisteredHost {
    config: RemoteHostConfig,
    last_outcome: Option<RemoteOutcome>,
    last_success_ms: Option<u64>,
    observed_version: Option<u32>,
    capabilities: RemoteCapabilitySummary,
}

impl RegisteredHost {
    fn project_state(&self, now_ms: u64) -> HostRowState {
        if !self.config.is_polling_enabled() {
            return HostRowState::Disabled;
        }
        match self.last_outcome {
            None => HostRowState::Stale,
            Some(RemoteOutcome::Success) => match self.last_success_ms {
                Some(at) if now_ms.saturating_sub(at) <= self.config.stale_after_ms => {
                    HostRowState::Fresh
                }
                _ => HostRowState::Stale,
            },
            Some(outcome) => HostRowState::from_outcome(outcome),
        }
    }
}

/// Bounded multi-host inventory with explicit local row, deterministic sorted
/// rows, typed remote states and a bounded audit log.
#[derive(Clone, Debug, Default)]
pub struct MultiHostInventory {
    hosts: BTreeMap<RemoteHostId, RegisteredHost>,
    audit: RemoteAuditLog,
}

impl MultiHostInventory {
    /// Create an inventory containing only the explicit local row (which is
    /// projected by [`Self::rows`]).
    #[must_use]
    pub fn new() -> Self {
        Self {
            hosts: BTreeMap::new(),
            audit: RemoteAuditLog::default(),
        }
    }

    /// Number of registered remote hosts (the local row is implicit).
    #[must_use]
    pub fn host_count(&self) -> usize {
        self.hosts.len()
    }

    /// Whether no remote host is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hosts.is_empty()
    }

    /// Bounded audit log for remote read evaluations.
    #[must_use]
    pub fn audit(&self) -> &RemoteAuditLog {
        &self.audit
    }

    /// Current validated configuration of one registered host.
    #[must_use]
    pub fn host_config(&self, host_id: &RemoteHostId) -> Option<&RemoteHostConfig> {
        self.hosts.get(host_id).map(|host| &host.config)
    }

    /// Register a default-off remote host. An already-enabled configuration is
    /// refused; enabling is always an explicit later step after consent.
    pub fn register_host(&mut self, config: RemoteHostConfig) -> Result<(), RemoteHostError> {
        if config.enabled {
            return Err(RemoteHostError::AutoStartForbidden);
        }
        config.validate()?;
        if self.hosts.contains_key(&config.host_id) {
            return Err(RemoteHostError::DuplicateHostId);
        }
        if self.hosts.len() >= MAX_REMOTE_HOSTS {
            return Err(RemoteHostError::HostCapacityExceeded {
                maximum: MAX_REMOTE_HOSTS,
            });
        }
        self.hosts.insert(
            config.host_id.clone(),
            RegisteredHost {
                config,
                last_outcome: None,
                last_success_ms: None,
                observed_version: None,
                capabilities: RemoteCapabilitySummary::default(),
            },
        );
        Ok(())
    }

    /// Record explicit per-host consent; enabling remains a separate step.
    pub fn grant_consent(
        &mut self,
        host_id: &RemoteHostId,
        decided_at_ms: u64,
    ) -> Result<RemoteConfigEvent, RemoteHostError> {
        Ok(self.host_mut(host_id)?.config.grant_consent(decided_at_ms))
    }

    /// Decline consent and stop polling this host immediately.
    pub fn decline_consent(
        &mut self,
        host_id: &RemoteHostId,
        decided_at_ms: u64,
    ) -> Result<RemoteConfigEvent, RemoteHostError> {
        let host = self.host_mut(host_id)?;
        host.last_outcome = None;
        Ok(host.config.decline_consent(decided_at_ms))
    }

    /// Enable polling for one consented host.
    pub fn enable_host(
        &mut self,
        host_id: &RemoteHostId,
        at_ms: u64,
    ) -> Result<RemoteConfigEvent, RemoteHostError> {
        let host = self.host_mut(host_id)?;
        let event = host.config.enable(at_ms)?;
        host.last_outcome = None;
        Ok(event)
    }

    /// Disable polling for one host immediately.
    pub fn disable_host(
        &mut self,
        host_id: &RemoteHostId,
        at_ms: u64,
    ) -> Result<RemoteConfigEvent, RemoteHostError> {
        let host = self.host_mut(host_id)?;
        host.last_outcome = None;
        Ok(host.config.disable(at_ms))
    }

    /// Remove one host and its credential reference; subsequent evaluations
    /// fail with `HostNotFound` and polling stops.
    pub fn remove_host(
        &mut self,
        host_id: &RemoteHostId,
        at_ms: u64,
    ) -> Result<RemoteConfigEvent, RemoteHostError> {
        let _removed = self
            .hosts
            .remove(host_id)
            .ok_or(RemoteHostError::HostNotFound)?;
        Ok(RemoteConfigEvent::Removed { at_ms })
    }

    /// Explicitly record a host key fingerprint for one host.
    pub fn record_host_key(
        &mut self,
        host_id: &RemoteHostId,
        fingerprint: HostKeyFingerprint,
        at_ms: u64,
    ) -> Result<RemoteConfigEvent, RemoteHostError> {
        Ok(self
            .host_mut(host_id)?
            .config
            .record_host_key(fingerprint, at_ms))
    }

    /// Revoke the recorded host key for one host.
    pub fn revoke_host_key(
        &mut self,
        host_id: &RemoteHostId,
        at_ms: u64,
    ) -> Result<RemoteConfigEvent, RemoteHostError> {
        self.host_mut(host_id)?.config.revoke_host_key(at_ms)
    }

    /// Evaluate one pure read-only request against the registered host,
    /// update its last typed outcome/observation metadata and append one
    /// bounded audit entry. Evaluation never performs I/O and never stores raw
    /// payloads or credentials.
    pub fn evaluate_host(
        &mut self,
        host_id: &RemoteHostId,
        command: RemoteCommand,
        probe: &RemoteHostProbe<'_>,
        capabilities: Option<&RemoteCapabilitySummary>,
    ) -> Result<RemoteOutcome, RemoteHostError> {
        let outcome = {
            let host = self
                .hosts
                .get_mut(host_id)
                .ok_or(RemoteHostError::HostNotFound)?;
            let outcome = evaluate_remote_request(&host.config, probe);
            host.last_outcome = Some(outcome);
            match outcome {
                RemoteOutcome::Success => {
                    host.last_success_ms = Some(probe.now_ms);
                    host.observed_version = probe.remote_schema_version;
                    host.capabilities = capabilities.map_or_else(
                        RemoteCapabilitySummary::default,
                        RemoteCapabilitySummary::normalized,
                    );
                }
                RemoteOutcome::VersionIncompatible => {
                    if let Some(version) = probe.remote_schema_version {
                        host.observed_version = Some(version);
                    }
                }
                _ => {}
            }
            outcome
        };
        let result_size_bytes = if outcome == RemoteOutcome::Success {
            probe.response_bytes
        } else {
            None
        };
        self.audit.record(RemoteAuditEntry {
            recorded_at_ms: probe.now_ms,
            host_id: host_id.clone(),
            command,
            outcome,
            result_size_bytes,
        });
        Ok(outcome)
    }

    /// Deterministic host list projection: the explicit local row first, then
    /// remote hosts in ascending host-id order. The row count is bounded by
    /// `MAX_REMOTE_HOSTS + 1`, and stale observations decay to `Stale` once
    /// the supplied `now_ms` exceeds the host's staleness threshold.
    #[must_use]
    pub fn rows(&self, now_ms: u64) -> Vec<HostInventoryRow> {
        let mut rows = Vec::with_capacity(self.hosts.len().saturating_add(1));
        rows.push(HostInventoryRow {
            identity: HostInventoryIdentity::Local,
            state: HostRowState::Local,
            last_success_ms: None,
            observed_version: None,
            capabilities: RemoteCapabilitySummary::default(),
        });
        for (host_id, host) in &self.hosts {
            rows.push(HostInventoryRow {
                identity: HostInventoryIdentity::Remote {
                    host_id: host_id.clone(),
                    endpoint: host.config.endpoint.clone(),
                },
                state: host.project_state(now_ms),
                last_success_ms: host.last_success_ms,
                observed_version: host.observed_version,
                capabilities: host.capabilities.clone(),
            });
        }
        rows
    }

    fn host_mut(&mut self, host_id: &RemoteHostId) -> Result<&mut RegisteredHost, RemoteHostError> {
        self.hosts
            .get_mut(host_id)
            .ok_or(RemoteHostError::HostNotFound)
    }
}
