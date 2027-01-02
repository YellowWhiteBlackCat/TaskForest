//! Reconnect and staleness projection (OPS-0905).
//!
//! A frontend tracks an upstream revision through explicit connection
//! observations. Once a projection goes stale it stays stale until a strictly
//! newer revision is observed while connected: reconnecting, observing the same
//! revision, an unavailable revision or a regressed revision never fabricates
//! freshness. The last known revision and the typed stale marker/gap are always
//! preserved so the UI can display honest staleness.

use serde::{Deserialize, Serialize};

use super::types::{StaleMarker, StaleReason};

/// Observed transport connection state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionState {
    /// Connected to the upstream source.
    Connected,
    /// Not connected.
    Disconnected,
    /// A reconnect attempt is in progress.
    Reconnecting,
    /// Connection state could not be determined.
    Unknown,
}

/// Freshness of the projected state. A stale projection always carries the
/// last known revision and the typed reason it went stale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Freshness {
    /// The projection is fresh at this revision.
    Fresh { revision: u64 },
    /// The projection is stale; `last_known_revision` is preserved.
    Stale {
        last_known_revision: u64,
        marker: StaleMarker,
    },
}

impl Freshness {
    /// Whether the projection is currently fresh.
    #[must_use]
    pub const fn is_fresh(&self) -> bool {
        matches!(self, Self::Fresh { .. })
    }
}

/// Typed reason a reconnect observation produced a gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReconnectGapReason {
    /// The connection is lost.
    Disconnected,
    /// A reconnect is pending; no newer revision is available yet.
    ReconnectPending,
    /// The connection is up but the revision could not be obtained.
    RevisionUnavailable,
    /// The observed revision regressed behind the last known revision.
    RevisionRegressed,
    /// Connection state could not be determined.
    UnknownConnection,
}

/// Typed gap recorded when a projection cannot be trusted as fresh.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectGap {
    pub reason: ReconnectGapReason,
    pub last_known_revision: u64,
    pub detail: String,
}

/// Explicit connection/revision observation supplied by the caller.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectObservation {
    pub at_ms: u64,
    pub connection: ConnectionState,
    pub observed_revision: Option<u64>,
}

/// Read-only projection of reconnect state for a frontend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectProjection {
    pub connection: ConnectionState,
    pub freshness: Freshness,
    pub last_known_revision: u64,
    pub gap: Option<ReconnectGap>,
    pub last_observation_at_ms: u64,
}

/// Typed result of applying one reconnect observation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReconnectOutcome {
    /// The projection is fresh at this revision.
    Fresh { revision: u64 },
    /// Freshness was restored by a strictly newer revision.
    Recovered {
        revision: u64,
        cleared_stale_reason: Option<StaleReason>,
    },
    /// A reconnect is in progress or completed without a newer revision; the
    /// projection remains stale.
    RecoveryPending { gap: ReconnectGap },
    /// The projection is stale and cannot be trusted as fresh.
    Stale { gap: ReconnectGap },
}

/// Pure reconnect state machine. It performs no network, clock or OS access;
/// every transition consumes an explicit [`ReconnectObservation`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectState {
    connection: ConnectionState,
    last_known_revision: u64,
    freshness: Freshness,
    gap: Option<ReconnectGap>,
    last_observation_at_ms: u64,
    observed_once: bool,
}

impl Default for ReconnectState {
    fn default() -> Self {
        Self::new()
    }
}

impl ReconnectState {
    /// Construct a state with no observation yet. It starts honestly stale,
    /// never fresh.
    #[must_use]
    pub fn new() -> Self {
        let marker = StaleMarker {
            reason: StaleReason::ConnectionLost,
            last_known_revision: 0,
            detail: "no connection observed yet".to_string(),
        };
        let gap = ReconnectGap {
            reason: ReconnectGapReason::UnknownConnection,
            last_known_revision: 0,
            detail: "no connection observed yet".to_string(),
        };
        Self {
            connection: ConnectionState::Unknown,
            last_known_revision: 0,
            freshness: Freshness::Stale {
                last_known_revision: 0,
                marker,
            },
            gap: Some(gap),
            last_observation_at_ms: 0,
            observed_once: false,
        }
    }

    /// Borrow the current last known revision.
    #[must_use]
    pub const fn last_known_revision(&self) -> u64 {
        self.last_known_revision
    }

    /// Build the read-only projection consumed by a frontend.
    #[must_use]
    pub fn projection(&self) -> ReconnectProjection {
        ReconnectProjection {
            connection: self.connection,
            freshness: self.freshness.clone(),
            last_known_revision: self.last_known_revision,
            gap: self.gap.clone(),
            last_observation_at_ms: self.last_observation_at_ms,
        }
    }

    /// Apply one observation and return the typed recovery result. A stale
    /// projection only becomes fresh when connected and a strictly newer
    /// revision is observed.
    pub fn observe(&mut self, observation: &ReconnectObservation) -> ReconnectOutcome {
        self.connection = observation.connection;
        self.last_observation_at_ms = observation.at_ms;
        match observation.connection {
            ConnectionState::Connected => self.observe_connected(observation.observed_revision),
            ConnectionState::Reconnecting => {
                let gap = self.mark_stale(
                    StaleReason::ConnectionLost,
                    ReconnectGapReason::ReconnectPending,
                    "reconnecting; projection stays stale until a newer revision arrives",
                );
                ReconnectOutcome::RecoveryPending { gap }
            }
            ConnectionState::Disconnected => {
                let gap = self.mark_stale(
                    StaleReason::ConnectionLost,
                    ReconnectGapReason::Disconnected,
                    "connection lost; projection is stale",
                );
                ReconnectOutcome::Stale { gap }
            }
            ConnectionState::Unknown => {
                let gap = self.mark_stale(
                    StaleReason::ConnectionLost,
                    ReconnectGapReason::UnknownConnection,
                    "connection state unknown; projection is stale",
                );
                ReconnectOutcome::Stale { gap }
            }
        }
    }

    fn observe_connected(&mut self, observed_revision: Option<u64>) -> ReconnectOutcome {
        let Some(revision) = observed_revision else {
            let gap = self.mark_stale(
                StaleReason::RevisionUnavailable,
                ReconnectGapReason::RevisionUnavailable,
                "connected but revision unavailable; projection stays stale",
            );
            return ReconnectOutcome::Stale { gap };
        };
        if !self.observed_once {
            self.observed_once = true;
            self.last_known_revision = revision;
            self.freshness = Freshness::Fresh { revision };
            self.gap = None;
            return ReconnectOutcome::Fresh { revision };
        }
        if revision > self.last_known_revision {
            let was_stale = !self.freshness.is_fresh();
            let cleared_stale_reason = match &self.freshness {
                Freshness::Stale { marker, .. } => Some(marker.reason),
                Freshness::Fresh { .. } => None,
            };
            self.last_known_revision = revision;
            self.freshness = Freshness::Fresh { revision };
            self.gap = None;
            if was_stale {
                ReconnectOutcome::Recovered {
                    revision,
                    cleared_stale_reason,
                }
            } else {
                ReconnectOutcome::Fresh { revision }
            }
        } else if revision == self.last_known_revision {
            if self.freshness.is_fresh() {
                self.gap = None;
                ReconnectOutcome::Fresh { revision }
            } else {
                let gap = self.mark_stale(
                    StaleReason::RevisionNotAdvanced,
                    ReconnectGapReason::ReconnectPending,
                    "reconnected without a newer revision; projection stays stale",
                );
                ReconnectOutcome::RecoveryPending { gap }
            }
        } else {
            let gap = self.mark_stale(
                StaleReason::RevisionRegressed,
                ReconnectGapReason::RevisionRegressed,
                format!(
                    "observed revision {revision} regressed behind last known revision {}",
                    self.last_known_revision
                ),
            );
            ReconnectOutcome::Stale { gap }
        }
    }

    fn mark_stale(
        &mut self,
        stale_reason: StaleReason,
        gap_reason: ReconnectGapReason,
        detail: impl Into<String>,
    ) -> ReconnectGap {
        let detail = detail.into();
        let last_known_revision = self.last_known_revision;
        let marker = StaleMarker {
            reason: stale_reason,
            last_known_revision,
            detail: detail.clone(),
        };
        let gap = ReconnectGap {
            reason: gap_reason,
            last_known_revision,
            detail,
        };
        self.freshness = Freshness::Stale {
            last_known_revision,
            marker,
        };
        self.gap = Some(gap.clone());
        gap
    }
}
