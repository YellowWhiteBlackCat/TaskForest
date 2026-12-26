//! Sleep and suspend inhibitor locks reported by a platform power service.
//!
//! The provider supplies the native inhibitor records; this module owns the
//! typed mode vocabulary, deterministic ordering, deduplication, and the
//! bounded audit carried by host telemetry.

use serde::{Deserialize, Serialize};

/// Maximum inhibitor records carried by one audit. Larger responses keep the
/// blocking records first and report the omitted remainder as
/// [`SleepInhibitAudit::truncated_count`].
pub const MAX_SLEEP_INHIBITORS: usize = 64;

/// Whether an inhibitor delays or outright blocks a power transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SleepInhibitorMode {
    Block,
    Delay,
}

impl SleepInhibitorMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Delay => "delay",
        }
    }

    #[must_use]
    pub const fn is_blocking(self) -> bool {
        matches!(self, Self::Block)
    }

    /// Parse the public logind mode token. Matching is case-insensitive after
    /// trimming surrounding whitespace; anything else is not a valid mode.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let token = raw.trim();
        if token.eq_ignore_ascii_case("block") {
            Some(Self::Block)
        } else if token.eq_ignore_ascii_case("delay") {
            Some(Self::Delay)
        } else {
            None
        }
    }
}

/// One observed sleep/suspend inhibitor attributed to a subject process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SleepInhibitor {
    /// Power transition mask reported by the service, such as `sleep`,
    /// `shutdown`, or a colon-separated combination.
    pub what: String,
    /// Subject/application identity reported by the service.
    pub who: String,
    /// Human-readable reason reported by the service.
    pub why: String,
    pub mode: SleepInhibitorMode,
    /// Owning user id reported by the service.
    pub uid: u32,
    /// Owning process id reported by the service.
    pub pid: u32,
}

impl SleepInhibitor {
    /// Trim the provider-supplied text fields while preserving their contents.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        self.what = self.what.trim().to_owned();
        self.who = self.who.trim().to_owned();
        self.why = self.why.trim().to_owned();
        self
    }

    /// Whether the reported transition mask includes the `sleep` target.
    #[must_use]
    pub fn blocks_sleep(&self) -> bool {
        self.what
            .split(':')
            .map(str::trim)
            .any(|target| target.eq_ignore_ascii_case("sleep"))
    }
}

/// Bounded snapshot of active sleep/suspend inhibitor locks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SleepInhibitAudit {
    pub inhibitors: Vec<SleepInhibitor>,
    /// Observed distinct inhibitor records omitted by the deterministic bound.
    #[serde(default)]
    pub truncated_count: u64,
}

impl SleepInhibitAudit {
    /// Whether the service reported no inhibitor locks at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inhibitors.is_empty() && self.truncated_count == 0
    }

    /// Number of carried inhibitors that block a transition.
    #[must_use]
    pub fn blocking_count(&self) -> usize {
        self.inhibitors
            .iter()
            .filter(|inhibitor| inhibitor.mode.is_blocking())
            .count()
    }

    /// Number of carried inhibitors that delay a transition.
    #[must_use]
    pub fn delaying_count(&self) -> usize {
        self.inhibitors
            .iter()
            .filter(|inhibitor| !inhibitor.mode.is_blocking())
            .count()
    }

    /// Number of carried inhibitors whose transition mask includes `sleep`.
    #[must_use]
    pub fn sleep_target_count(&self) -> usize {
        self.inhibitors
            .iter()
            .filter(|inhibitor| inhibitor.blocks_sleep())
            .count()
    }
}

/// Fold observed inhibitor records into one deterministic bounded audit.
///
/// Records are normalized (surrounding whitespace trimmed), exact duplicates
/// are removed, and the result is ordered blocking-first by mode, transition
/// mask, subject, reason, uid, and pid. At most [`MAX_SLEEP_INHIBITORS`]
/// records are carried; the omitted remainder is reported through
/// [`SleepInhibitAudit::truncated_count`].
#[must_use]
pub fn sleep_inhibit_audit(observations: Vec<SleepInhibitor>) -> SleepInhibitAudit {
    let mut inhibitors: Vec<SleepInhibitor> = observations
        .into_iter()
        .map(SleepInhibitor::normalized)
        .collect();
    inhibitors.sort_by(|left, right| {
        left.mode
            .cmp(&right.mode)
            .then_with(|| left.what.cmp(&right.what))
            .then_with(|| left.who.cmp(&right.who))
            .then_with(|| left.why.cmp(&right.why))
            .then_with(|| left.uid.cmp(&right.uid))
            .then_with(|| left.pid.cmp(&right.pid))
    });
    inhibitors.dedup();
    let total = inhibitors.len();
    inhibitors.truncate(MAX_SLEEP_INHIBITORS);
    let truncated_count = u64::try_from(total.saturating_sub(inhibitors.len())).unwrap_or(u64::MAX);
    SleepInhibitAudit {
        inhibitors,
        truncated_count,
    }
}
