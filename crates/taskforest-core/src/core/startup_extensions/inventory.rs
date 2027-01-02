//! Bounded, deterministically ordered extended startup snapshots.
//!
//! An observed empty source (`ObservedEmpty`) is distinct from malformed input
//! (`Malformed`), partially usable input (`Partial`), and any unavailable
//! source (`Unavailable` with a typed availability reason).

use serde::{Deserialize, Serialize};

use super::model::{
    MAX_STARTUP_EXTENSION_ROWS, StartupExtensionAvailability, StartupExtensionKind,
    StartupExtensionPlatform, StartupExtensionRow, startup_scope_token,
};

/// Outcome of parsing or observing one extended startup source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupExtensionSourceOutcome {
    Observed,
    ObservedEmpty,
    Partial,
    Malformed,
    Unavailable,
}

impl StartupExtensionSourceOutcome {
    /// Stable machine token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::ObservedEmpty => "observed_empty",
            Self::Partial => "partial",
            Self::Malformed => "malformed",
            Self::Unavailable => "unavailable",
        }
    }
}

/// Sort rows deterministically by source kind, scope, stable id, locator, and
/// display name. Callers never rely on insertion order.
pub fn sort_startup_extension_rows(rows: &mut [StartupExtensionRow]) {
    rows.sort_by(|left, right| {
        left.identity
            .kind
            .stable_token()
            .cmp(right.identity.kind.stable_token())
            .then_with(|| {
                startup_scope_token(left.identity.scope)
                    .cmp(startup_scope_token(right.identity.scope))
            })
            .then_with(|| left.identity.id.as_str().cmp(right.identity.id.as_str()))
            .then_with(|| {
                left.identity
                    .locator
                    .as_str()
                    .cmp(right.identity.locator.as_str())
            })
            .then_with(|| left.name.cmp(&right.name))
    });
}

/// One source snapshot: forced sorted, bounded rows plus typed outcome and
/// availability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupExtensionSourceSnapshot {
    pub kind: StartupExtensionKind,
    pub availability: StartupExtensionAvailability,
    pub outcome: StartupExtensionSourceOutcome,
    pub rows: Vec<StartupExtensionRow>,
    #[serde(default)]
    pub malformed_lines: usize,
    #[serde(default)]
    pub truncated: bool,
}

impl StartupExtensionSourceSnapshot {
    /// Build an observed snapshot from parsed rows. Malformed lines or input/
    /// row truncation downgrade the outcome to `Partial`/`Malformed` while
    /// keeping available rows.
    #[must_use]
    pub fn from_parse(
        kind: StartupExtensionKind,
        mut rows: Vec<StartupExtensionRow>,
        malformed_lines: usize,
        mut truncated: bool,
    ) -> Self {
        sort_startup_extension_rows(&mut rows);
        if rows.len() > MAX_STARTUP_EXTENSION_ROWS {
            rows.truncate(MAX_STARTUP_EXTENSION_ROWS);
            truncated = true;
        }
        let degraded = malformed_lines > 0 || truncated;
        let outcome = match (rows.is_empty(), degraded) {
            (true, false) => StartupExtensionSourceOutcome::ObservedEmpty,
            (false, false) => StartupExtensionSourceOutcome::Observed,
            (false, true) => StartupExtensionSourceOutcome::Partial,
            (true, true) => StartupExtensionSourceOutcome::Malformed,
        };
        Self {
            kind,
            availability: StartupExtensionAvailability::Available,
            outcome,
            rows,
            malformed_lines,
            truncated,
        }
    }

    /// A source that answered with a complete list, possibly empty.
    #[must_use]
    pub fn observed(kind: StartupExtensionKind, rows: Vec<StartupExtensionRow>) -> Self {
        Self::from_parse(kind, rows, 0, false)
    }

    /// A source that returned usable rows while rejecting malformed lines or
    /// truncating input/rows.
    #[must_use]
    pub fn partial(
        kind: StartupExtensionKind,
        rows: Vec<StartupExtensionRow>,
        malformed_lines: usize,
        truncated: bool,
    ) -> Self {
        Self::from_parse(kind, rows, malformed_lines, truncated)
    }

    /// A source whose input contained no usable rows and at least one
    /// malformed or truncated line.
    #[must_use]
    pub fn malformed(kind: StartupExtensionKind, malformed_lines: usize) -> Self {
        Self::from_parse(kind, Vec::new(), malformed_lines.max(1), false)
    }

    /// A source that could not be observed. The availability reason is kept
    /// distinct and the row list is empty, never an observed empty list.
    #[must_use]
    pub fn unavailable(
        kind: StartupExtensionKind,
        availability: StartupExtensionAvailability,
    ) -> Self {
        Self {
            kind,
            availability,
            outcome: StartupExtensionSourceOutcome::Unavailable,
            rows: Vec::new(),
            malformed_lines: 0,
            truncated: false,
        }
    }

    /// Whether this source was observed with an available state.
    #[must_use]
    pub const fn is_available(&self) -> bool {
        self.availability.is_available()
    }

    /// Whether this source is an authoritative observed empty list.
    #[must_use]
    pub const fn is_empty_observed(&self) -> bool {
        matches!(self.outcome, StartupExtensionSourceOutcome::ObservedEmpty)
    }

    /// Whether rows were observed.
    #[must_use]
    pub fn has_rows(&self) -> bool {
        !self.rows.is_empty()
    }
}

/// Combined bounded inventory across extended startup sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupExtensionInventory {
    pub platform: StartupExtensionPlatform,
    pub availability: StartupExtensionAvailability,
    #[serde(default)]
    pub rows: Vec<StartupExtensionRow>,
    #[serde(default)]
    pub truncated: bool,
}

impl StartupExtensionInventory {
    /// Combine source snapshots into one deterministic, bounded inventory.
    ///
    /// Availability is `Available` when any source is available; otherwise
    /// the first non-available reason is retained (or `MissingObservation`
    /// when no sources were supplied).
    #[must_use]
    pub fn from_sources(
        platform: StartupExtensionPlatform,
        sources: Vec<StartupExtensionSourceSnapshot>,
    ) -> Self {
        let mut availability = None;
        let mut rows = Vec::new();
        let mut truncated = false;
        for source in sources {
            if source.availability.is_available() {
                availability = Some(StartupExtensionAvailability::Available);
            } else if availability.is_none() {
                availability = Some(source.availability);
            }
            truncated |= source.truncated;
            rows.extend(source.rows);
        }
        sort_startup_extension_rows(&mut rows);
        if rows.len() > MAX_STARTUP_EXTENSION_ROWS {
            rows.truncate(MAX_STARTUP_EXTENSION_ROWS);
            truncated = true;
        }
        Self {
            platform,
            availability: availability.unwrap_or(StartupExtensionAvailability::MissingObservation),
            rows,
            truncated,
        }
    }
}
