//! Multi-host identity display rules for the 0.9 operations surfaces
//! (UIFRAME-159, ADR-072).
//!
//! The local host row is structurally separate from remote host rows and
//! always carries an explicit Local badge token. Remote rows carry a typed
//! identity token, a typed connection state and a last-snapshot age token;
//! credentials are never part of the vocabulary. Host identity tokens reject
//! userinfo, endpoint and path separators so a credential or file path cannot
//! be rendered as an identity. Local and remote identities are never merged or
//! allowed to collide, and remote rows never reuse local PID/device display
//! semantics.

use std::fmt;

use super::vocabulary::OpsScope;

/// Maximum character length of one host identity token.
pub const MAX_HOST_IDENTITY_CHARS: usize = 64;
/// Maximum number of remote host rows admitted in one inventory.
pub const MAX_REMOTE_HOST_ROWS: usize = 64;
/// Stable Local badge key for the local host row.
pub const LOCAL_HOST_BADGE_KEY: &str = "ops.host.badge.local";
/// Stable remote-host badge key for remote host rows.
pub const REMOTE_HOST_BADGE_KEY: &str = "ops.host.badge.remote";
/// Stable read-only badge key for remote host rows (ADR-072).
pub const REMOTE_HOST_READ_ONLY_BADGE_KEY: &str = "ops.host.badge.remote-read-only";
/// Stable identity namespace for the local host row.
pub const LOCAL_HOST_IDENTITY_NAMESPACE: &str = "host.local";
/// Stable identity namespace for remote host rows.
pub const REMOTE_HOST_IDENTITY_NAMESPACE: &str = "host.remote";

/// Typed rejection of an invalid host identity token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostIdentityError {
    Empty,
    TooLong,
    InvalidCharacter,
}

impl HostIdentityError {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::TooLong => "too_long",
            Self::InvalidCharacter => "invalid_character",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Empty => "ops.host.identity.error.empty",
            Self::TooLong => "ops.host.identity.error.too_long",
            Self::InvalidCharacter => "ops.host.identity.error.invalid_character",
        }
    }
}

/// Stable host identity token used only for display.
///
/// Only ASCII alphanumerics, `-`, `_` and `.` are admitted: userinfo (`@`),
/// endpoints (`:`), paths (`/`, `\`) and whitespace are rejected so a
/// credential or path can never be stored or rendered as a host identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HostIdentityToken(String);

impl HostIdentityToken {
    /// Validate and construct one stable host identity token.
    pub fn new(raw: impl Into<String>) -> Result<Self, HostIdentityError> {
        let raw = raw.into();
        if raw.is_empty() {
            return Err(HostIdentityError::Empty);
        }
        if raw.chars().count() > MAX_HOST_IDENTITY_CHARS {
            return Err(HostIdentityError::TooLong);
        }
        if !raw.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        }) {
            return Err(HostIdentityError::InvalidCharacter);
        }
        Ok(Self(raw))
    }

    /// Stable token text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for HostIdentityToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Typed connection state of one remote host row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HostConnectionState {
    Offline,
    Stale,
    Connecting,
    Connected,
    AuthFailed,
    HostKeyMismatch,
    HostKeyUnknown,
    VersionIncompatible,
}

impl HostConnectionState {
    /// Every connection state in canonical order.
    pub const ALL: [Self; 8] = [
        Self::Offline,
        Self::Stale,
        Self::Connecting,
        Self::Connected,
        Self::AuthFailed,
        Self::HostKeyMismatch,
        Self::HostKeyUnknown,
        Self::VersionIncompatible,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::Stale => "stale",
            Self::Connecting => "connecting",
            Self::Connected => "connected",
            Self::AuthFailed => "auth_failed",
            Self::HostKeyMismatch => "host_key_mismatch",
            Self::HostKeyUnknown => "host_key_unknown",
            Self::VersionIncompatible => "version_incompatible",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Offline => "ops.host.connection.offline",
            Self::Stale => "ops.host.connection.stale",
            Self::Connecting => "ops.host.connection.connecting",
            Self::Connected => "ops.host.connection.connected",
            Self::AuthFailed => "ops.host.connection.auth_failed",
            Self::HostKeyMismatch => "ops.host.connection.host_key_mismatch",
            Self::HostKeyUnknown => "ops.host.connection.host_key_unknown",
            Self::VersionIncompatible => "ops.host.connection.version_incompatible",
        }
    }

    /// Whether the remote host currently has a live connection.
    #[must_use]
    pub const fn is_connected(self) -> bool {
        matches!(self, Self::Connected)
    }
}

/// Last-snapshot age token shown on a remote host row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SnapshotAgeToken {
    Fresh,
    Recent,
    Minutes,
    Hours,
    Days,
    Unknown,
}

const FRESH_MAX_MS: u64 = 10_000;
const RECENT_MAX_MS: u64 = 60_000;
const MINUTES_MAX_MS: u64 = 3_600_000;
const HOURS_MAX_MS: u64 = 86_400_000;

impl SnapshotAgeToken {
    /// Every age token in canonical order.
    pub const ALL: [Self; 6] = [
        Self::Fresh,
        Self::Recent,
        Self::Minutes,
        Self::Hours,
        Self::Days,
        Self::Unknown,
    ];

    /// Classify a caller-supplied snapshot age in milliseconds.
    ///
    /// A missing age stays `Unknown`; it is never rendered as a fresh or zero
    /// observation.
    #[must_use]
    pub const fn from_age_ms(age_ms: Option<u64>) -> Self {
        match age_ms {
            None => Self::Unknown,
            Some(ms) if ms < FRESH_MAX_MS => Self::Fresh,
            Some(ms) if ms < RECENT_MAX_MS => Self::Recent,
            Some(ms) if ms < MINUTES_MAX_MS => Self::Minutes,
            Some(ms) if ms < HOURS_MAX_MS => Self::Hours,
            Some(_) => Self::Days,
        }
    }

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::Recent => "recent",
            Self::Minutes => "minutes",
            Self::Hours => "hours",
            Self::Days => "days",
            Self::Unknown => "unknown",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Fresh => "ops.host.age.fresh",
            Self::Recent => "ops.host.age.recent",
            Self::Minutes => "ops.host.age.minutes",
            Self::Hours => "ops.host.age.hours",
            Self::Days => "ops.host.age.days",
            Self::Unknown => "ops.host.age.unknown",
        }
    }
}

/// Display row for the local host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalHostRow {
    identity_token: HostIdentityToken,
}

impl LocalHostRow {
    /// Build the local host row for one stable identity token.
    #[must_use]
    pub fn new(identity_token: HostIdentityToken) -> Self {
        Self { identity_token }
    }

    /// Stable local host identity token.
    #[must_use]
    pub fn identity_token(&self) -> &HostIdentityToken {
        &self.identity_token
    }

    /// Explicit Local badge key always present on the local row.
    #[must_use]
    pub const fn badge_key(&self) -> &'static str {
        LOCAL_HOST_BADGE_KEY
    }

    /// Identity namespace reserved for the local host.
    #[must_use]
    pub const fn identity_namespace(&self) -> &'static str {
        LOCAL_HOST_IDENTITY_NAMESPACE
    }

    /// Scope of this row.
    #[must_use]
    pub const fn scope(&self) -> OpsScope {
        OpsScope::Local
    }
}

/// Display row for one remote host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteHostRow {
    identity_token: HostIdentityToken,
    connection: HostConnectionState,
    snapshot_age: SnapshotAgeToken,
}

impl RemoteHostRow {
    /// Build one remote host row from typed identity, connection and age.
    #[must_use]
    pub fn new(
        identity_token: HostIdentityToken,
        connection: HostConnectionState,
        snapshot_age: SnapshotAgeToken,
    ) -> Self {
        Self {
            identity_token,
            connection,
            snapshot_age,
        }
    }

    /// Build one remote host row from a caller-supplied snapshot age.
    #[must_use]
    pub fn from_age_ms(
        identity_token: HostIdentityToken,
        connection: HostConnectionState,
        snapshot_age_ms: Option<u64>,
    ) -> Self {
        Self::new(
            identity_token,
            connection,
            SnapshotAgeToken::from_age_ms(snapshot_age_ms),
        )
    }

    /// Stable remote host identity token.
    #[must_use]
    pub fn identity_token(&self) -> &HostIdentityToken {
        &self.identity_token
    }

    /// Typed connection state of the remote host.
    #[must_use]
    pub const fn connection(&self) -> HostConnectionState {
        self.connection
    }

    /// Last-snapshot age token of the remote host.
    #[must_use]
    pub const fn snapshot_age(&self) -> SnapshotAgeToken {
        self.snapshot_age
    }

    /// Remote-host badge key.
    #[must_use]
    pub const fn badge_key(&self) -> &'static str {
        REMOTE_HOST_BADGE_KEY
    }

    /// Read-only badge key carried by every remote host row.
    #[must_use]
    pub const fn read_only_badge_key(&self) -> &'static str {
        REMOTE_HOST_READ_ONLY_BADGE_KEY
    }

    /// Identity namespace reserved for remote hosts.
    #[must_use]
    pub const fn identity_namespace(&self) -> &'static str {
        REMOTE_HOST_IDENTITY_NAMESPACE
    }

    /// Scope of this row.
    #[must_use]
    pub const fn scope(&self) -> OpsScope {
        OpsScope::Remote
    }
}

/// Typed rejection of an invalid multi-host inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostInventoryError {
    TooManyRemoteHosts { count: usize, maximum: usize },
    DuplicateRemoteIdentity,
    RemoteMatchesLocalIdentity,
}

impl HostInventoryError {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::TooManyRemoteHosts { .. } => "too_many_remote_hosts",
            Self::DuplicateRemoteIdentity => "duplicate_remote_identity",
            Self::RemoteMatchesLocalIdentity => "remote_matches_local_identity",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::TooManyRemoteHosts { .. } => "ops.host.inventory.error.too_many_remote_hosts",
            Self::DuplicateRemoteIdentity => "ops.host.inventory.error.duplicate_remote_identity",
            Self::RemoteMatchesLocalIdentity => {
                "ops.host.inventory.error.remote_matches_local_identity"
            }
        }
    }
}

/// Bounded multi-host inventory that keeps local and remote identities
/// structurally separate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostInventoryProjection {
    local: LocalHostRow,
    remotes: Vec<RemoteHostRow>,
}

impl HostInventoryProjection {
    /// Build an inventory with the local row stored separately from remotes.
    ///
    /// Remote rows are sorted deterministically by identity token. Duplicate
    /// remote identities, a remote identity colliding with the local identity,
    /// and more than [`MAX_REMOTE_HOST_ROWS`] remotes are rejected.
    pub fn new(
        local: LocalHostRow,
        mut remotes: Vec<RemoteHostRow>,
    ) -> Result<Self, HostInventoryError> {
        if remotes.len() > MAX_REMOTE_HOST_ROWS {
            return Err(HostInventoryError::TooManyRemoteHosts {
                count: remotes.len(),
                maximum: MAX_REMOTE_HOST_ROWS,
            });
        }
        remotes.sort_by(|left, right| left.identity_token.cmp(&right.identity_token));
        for pair in remotes.windows(2) {
            if pair[0].identity_token == pair[1].identity_token {
                return Err(HostInventoryError::DuplicateRemoteIdentity);
            }
        }
        if remotes
            .iter()
            .any(|remote| remote.identity_token == local.identity_token)
        {
            return Err(HostInventoryError::RemoteMatchesLocalIdentity);
        }
        Ok(Self { local, remotes })
    }

    /// The distinct local host row.
    #[must_use]
    pub fn local(&self) -> &LocalHostRow {
        &self.local
    }

    /// Remote host rows in deterministic identity order.
    #[must_use]
    pub fn remotes(&self) -> &[RemoteHostRow] {
        &self.remotes
    }

    /// Total host rows including the local host.
    #[must_use]
    pub fn host_count(&self) -> usize {
        1 + self.remotes.len()
    }
}
