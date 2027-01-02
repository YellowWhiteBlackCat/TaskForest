//! Container/sandbox inventory domain model: runtime identity, typed
//! availability, resource facts, source outcomes and bounded snapshots.
//!
//! Every resource field is independently typed: missing, denied, daemon
//! unreachable, runtime absent and unsupported stay distinct and never collapse
//! into a zero reading or a fabricated empty list. Identity combines host
//! scope, runtime family and the runtime-issued container/app id; display
//! names and PID namespaces are never used to merge rows.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::core::failure::FailureKind;
use crate::core::process::container::ContainerRuntime;
use crate::core::structured_export::ExportMissing;

/// Hard ceiling on container/sandbox rows retained in one inventory snapshot.
pub const MAX_CONTAINER_INVENTORY_ROWS: usize = 256;
/// Hard ceiling on runtime sources retained in one inventory snapshot.
pub const MAX_CONTAINER_SOURCES: usize = 16;
/// Maximum characters retained for one container identifier.
pub const MAX_CONTAINER_ID_CHARS: usize = 128;
/// Maximum characters retained for one container display name.
pub const MAX_CONTAINER_NAME_CHARS: usize = 256;
/// Maximum characters retained for one owning application label.
pub const MAX_CONTAINER_APP_CHARS: usize = 256;

/// Stable machine-readable token for an existing container runtime kind.
#[must_use]
pub const fn container_runtime_code(runtime: ContainerRuntime) -> &'static str {
    match runtime {
        ContainerRuntime::Docker => "docker",
        ContainerRuntime::Podman => "podman",
        ContainerRuntime::Containerd => "containerd",
        ContainerRuntime::Crio => "crio",
        ContainerRuntime::Flatpak => "flatpak",
        ContainerRuntime::Snap => "snap",
        ContainerRuntime::Other => "other",
    }
}

/// Deterministic sort rank for the runtime vocabulary.
#[must_use]
pub(crate) const fn runtime_sort_rank(runtime: ContainerRuntime) -> u8 {
    match runtime {
        ContainerRuntime::Docker => 0,
        ContainerRuntime::Podman => 1,
        ContainerRuntime::Containerd => 2,
        ContainerRuntime::Crio => 3,
        ContainerRuntime::Flatpak => 4,
        ContainerRuntime::Snap => 5,
        ContainerRuntime::Other => 6,
    }
}

/// Host scope that owns an observed container or sandbox identity.
///
/// The scope is part of identity: two hosts (or two explicit scopes) never
/// merge rows just because a runtime and container id happen to match.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ContainerHostScope(String);

impl ContainerHostScope {
    /// Default scope for facts read from the local host.
    #[must_use]
    pub fn local() -> Self {
        Self("local".to_owned())
    }

    /// Construct a host scope from an explicit label; an empty label falls
    /// back to the local scope rather than creating an anonymous colliding
    /// scope.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        let value = value.into();
        let trimmed = value.trim();
        if trimmed.is_empty() {
            Self::local()
        } else {
            Self(trimmed.to_owned())
        }
    }

    /// Borrow the scope label.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for ContainerHostScope {
    fn default() -> Self {
        Self::local()
    }
}

/// Exact identity of one container or sandbox instance.
///
/// Identity combines host scope, runtime family and the runtime-issued
/// container/app identifier. PID namespaces, display names and process ids are
/// never used to merge rows: two instances that share a name but differ in
/// runtime, id or host scope stay distinct rows.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContainerInventoryIdentity {
    pub host_scope: ContainerHostScope,
    pub runtime: ContainerRuntime,
    pub container_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl ContainerInventoryIdentity {
    #[must_use]
    pub fn new(
        host_scope: ContainerHostScope,
        runtime: ContainerRuntime,
        container_id: impl Into<String>,
    ) -> Self {
        Self {
            host_scope,
            runtime,
            container_id: container_id.into(),
            name: None,
        }
    }

    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        let trimmed = name.trim();
        self.name = (!trimmed.is_empty()).then(|| trimmed.to_owned());
        self
    }

    /// Stable identity key independent of the mutable display name.
    #[must_use]
    pub fn stable_key(&self) -> String {
        format!(
            "{}:{}:{}",
            self.host_scope.as_str(),
            container_runtime_code(self.runtime),
            self.container_id
        )
    }
}

impl Ord for ContainerInventoryIdentity {
    fn cmp(&self, other: &Self) -> Ordering {
        self.host_scope
            .cmp(&other.host_scope)
            .then_with(|| runtime_sort_rank(self.runtime).cmp(&runtime_sort_rank(other.runtime)))
            .then_with(|| self.container_id.cmp(&other.container_id))
            .then_with(|| self.name.cmp(&other.name))
    }
}

impl PartialOrd for ContainerInventoryIdentity {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Observed lifecycle state of a container or sandbox instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerRunState {
    Running,
    Paused,
    Restarting,
    Created,
    Exited,
    Stopped,
    Dead,
    Removing,
    Unknown,
}

impl ContainerRunState {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Restarting => "restarting",
            Self::Created => "created",
            Self::Exited => "exited",
            Self::Stopped => "stopped",
            Self::Dead => "dead",
            Self::Removing => "removing",
            Self::Unknown => "unknown",
        }
    }

    /// Parse a runtime state token; unrecognized non-empty tokens degrade to
    /// [`Self::Unknown`] instead of being guessed as running or stopped.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.trim();
        if code.is_empty() {
            return None;
        }
        let state = match code.to_ascii_lowercase().as_str() {
            "running" => Self::Running,
            "paused" => Self::Paused,
            "restarting" => Self::Restarting,
            "created" => Self::Created,
            "exited" => Self::Exited,
            "stopped" | "installed" | "inactive" => Self::Stopped,
            "dead" => Self::Dead,
            "removing" => Self::Removing,
            _ => Self::Unknown,
        };
        Some(state)
    }

    #[must_use]
    pub const fn is_running(self) -> bool {
        matches!(self, Self::Running)
    }
}

/// Declared restart policy for one container runtime instance.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerRestartPolicy {
    No,
    Always,
    UnlessStopped,
    OnFailure { max_retries: Option<u32> },
    Other(String),
}

impl ContainerRestartPolicy {
    /// Parse a Docker/Podman restart policy token.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.trim();
        if code.is_empty() {
            return None;
        }
        let lower = code.to_ascii_lowercase();
        let policy = match lower.as_str() {
            "no" => Self::No,
            "always" => Self::Always,
            "unless-stopped" => Self::UnlessStopped,
            "on-failure" => Self::OnFailure { max_retries: None },
            _ => {
                if let Some(retries) = lower.strip_prefix("on-failure:") {
                    match retries.parse::<u32>() {
                        Ok(max_retries) => Self::OnFailure {
                            max_retries: Some(max_retries),
                        },
                        Err(_) => Self::Other(code.to_owned()),
                    }
                } else {
                    Self::Other(code.to_owned())
                }
            }
        };
        Some(policy)
    }

    /// Stable machine-readable token for exports.
    #[must_use]
    pub fn stable_code(&self) -> String {
        match self {
            Self::No => "no".to_owned(),
            Self::Always => "always".to_owned(),
            Self::UnlessStopped => "unless-stopped".to_owned(),
            Self::OnFailure { max_retries: None } => "on-failure".to_owned(),
            Self::OnFailure {
                max_retries: Some(retries),
            } => format!("on-failure:{retries}"),
            Self::Other(code) => code.clone(),
        }
    }
}

/// Owning application identity when the runtime exposes one.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ContainerOwningApp {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Typed availability of one container field.
///
/// Missing data, a denied read, an unreachable daemon, an absent runtime and
/// an unsupported source stay distinct; none of them collapses into a zero
/// reading or an empty observed list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerFieldAvailability {
    Observed,
    Missing,
    PermissionDenied,
    DaemonUnavailable,
    RuntimeAbsent,
    Unsupported,
}

impl ContainerFieldAvailability {
    /// Whether a field with this availability carries an observed value.
    #[must_use]
    pub const fn is_observed(self) -> bool {
        matches!(self, Self::Observed)
    }

    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::Missing => "missing",
            Self::PermissionDenied => "permission_denied",
            Self::DaemonUnavailable => "daemon_unavailable",
            Self::RuntimeAbsent => "runtime_absent",
            Self::Unsupported => "unsupported",
        }
    }

    /// Fold this availability into the shared structured-export missing
    /// vocabulary. `Observed` is never a missing cell, so it falls back to
    /// `missing_observation` only when a caller wrongly asks.
    #[must_use]
    pub const fn to_export_missing(self) -> ExportMissing {
        match self {
            Self::PermissionDenied => ExportMissing::PERMISSION_DENIED,
            Self::RuntimeAbsent | Self::Unsupported => ExportMissing::UNSUPPORTED,
            Self::DaemonUnavailable => ExportMissing::EXTERNAL_BLOCKED,
            Self::Observed | Self::Missing => ExportMissing::MISSING_OBSERVATION,
        }
    }

    /// Fold a core failure kind into container field availability.
    #[must_use]
    pub const fn from_failure_kind(failure: FailureKind) -> Self {
        match failure {
            FailureKind::PermissionDenied | FailureKind::RequiresEscalation => {
                Self::PermissionDenied
            }
            FailureKind::MissingDependency => Self::RuntimeAbsent,
            FailureKind::TemporarilyUnavailable | FailureKind::TimedOut => Self::DaemonUnavailable,
            FailureKind::Unsupported => Self::Unsupported,
            FailureKind::IdentityChanged | FailureKind::Rejected | FailureKind::ProviderFault => {
                Self::Missing
            }
        }
    }
}

/// One typed container field: either an observed value or the exact reason it
/// is unavailable. A missing field never becomes a zero.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "availability", content = "value", rename_all = "snake_case")]
pub enum ContainerField<T> {
    Observed(T),
    Missing,
    PermissionDenied,
    DaemonUnavailable,
    RuntimeAbsent,
    Unsupported,
}

impl<T> Default for ContainerField<T> {
    fn default() -> Self {
        // Unconditional over `T`: a field with any observed type still defaults
        // to `Missing`, unlike a derived impl which would require `T: Default`.
        Self::missing()
    }
}

impl<T> ContainerField<T> {
    #[must_use]
    pub const fn observed(value: T) -> Self {
        Self::Observed(value)
    }

    #[must_use]
    pub const fn missing() -> Self {
        Self::Missing
    }

    #[must_use]
    pub const fn permission_denied() -> Self {
        Self::PermissionDenied
    }

    #[must_use]
    pub const fn daemon_unavailable() -> Self {
        Self::DaemonUnavailable
    }

    #[must_use]
    pub const fn runtime_absent() -> Self {
        Self::RuntimeAbsent
    }

    #[must_use]
    pub const fn unsupported() -> Self {
        Self::Unsupported
    }

    #[must_use]
    pub const fn availability(&self) -> ContainerFieldAvailability {
        match self {
            Self::Observed(_) => ContainerFieldAvailability::Observed,
            Self::Missing => ContainerFieldAvailability::Missing,
            Self::PermissionDenied => ContainerFieldAvailability::PermissionDenied,
            Self::DaemonUnavailable => ContainerFieldAvailability::DaemonUnavailable,
            Self::RuntimeAbsent => ContainerFieldAvailability::RuntimeAbsent,
            Self::Unsupported => ContainerFieldAvailability::Unsupported,
        }
    }

    #[must_use]
    pub const fn is_observed(&self) -> bool {
        matches!(self, Self::Observed(_))
    }

    #[must_use]
    pub const fn value(&self) -> Option<&T> {
        match self {
            Self::Observed(value) => Some(value),
            _ => None,
        }
    }

    /// Map an observed value while preserving every unavailable state.
    #[must_use]
    pub fn map<U>(self, map: impl FnOnce(T) -> U) -> ContainerField<U> {
        match self {
            Self::Observed(value) => ContainerField::Observed(map(value)),
            Self::Missing => ContainerField::Missing,
            Self::PermissionDenied => ContainerField::PermissionDenied,
            Self::DaemonUnavailable => ContainerField::DaemonUnavailable,
            Self::RuntimeAbsent => ContainerField::RuntimeAbsent,
            Self::Unsupported => ContainerField::Unsupported,
        }
    }
}

/// Read-only resource facts observed for one container or sandbox instance.
///
/// Every field is independently available; absent data keeps its typed
/// availability and never defaults to zero.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ContainerResourceFacts {
    /// Single-core-equivalent CPU usage percentage (for example `200.0` means
    /// two fully used cores).
    #[serde(default)]
    pub cpu_percent: ContainerField<f32>,
    #[serde(default)]
    pub memory_usage_bytes: ContainerField<u64>,
    #[serde(default)]
    pub memory_limit_bytes: ContainerField<u64>,
    #[serde(default)]
    pub network_rx_bytes: ContainerField<u64>,
    #[serde(default)]
    pub network_tx_bytes: ContainerField<u64>,
    #[serde(default)]
    pub block_read_bytes: ContainerField<u64>,
    #[serde(default)]
    pub block_write_bytes: ContainerField<u64>,
    #[serde(default)]
    pub restart_count: ContainerField<u64>,
}

impl ContainerResourceFacts {
    /// Memory usage as a percentage of the observed memory limit.
    ///
    /// Returns `None` unless both usage and a positive limit were observed.
    #[must_use]
    pub fn memory_usage_percent(&self) -> Option<f32> {
        let usage = *self.memory_usage_bytes.value()?;
        let limit = *self.memory_limit_bytes.value()?;
        if limit == 0 {
            return None;
        }
        let percent = (usage as f32 / limit as f32) * 100.0;
        percent.is_finite().then_some(percent)
    }

    /// Whether at least one resource scalar was observed.
    #[must_use]
    pub fn has_observed_value(&self) -> bool {
        self.cpu_percent.is_observed()
            || self.memory_usage_bytes.is_observed()
            || self.memory_limit_bytes.is_observed()
            || self.network_rx_bytes.is_observed()
            || self.network_tx_bytes.is_observed()
            || self.block_read_bytes.is_observed()
            || self.block_write_bytes.is_observed()
            || self.restart_count.is_observed()
    }
}

/// One container or sandbox inventory row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerInventoryEntry {
    pub identity: ContainerInventoryIdentity,
    #[serde(default)]
    pub state: ContainerField<ContainerRunState>,
    #[serde(default)]
    pub restart_policy: ContainerField<ContainerRestartPolicy>,
    #[serde(default)]
    pub owning_app: ContainerField<ContainerOwningApp>,
    #[serde(default)]
    pub facts: ContainerResourceFacts,
}

impl ContainerInventoryEntry {
    /// Start a row with every non-identity field explicitly missing.
    #[must_use]
    pub fn new(identity: ContainerInventoryIdentity) -> Self {
        Self {
            identity,
            state: ContainerField::missing(),
            restart_policy: ContainerField::missing(),
            owning_app: ContainerField::missing(),
            facts: ContainerResourceFacts::default(),
        }
    }
}
