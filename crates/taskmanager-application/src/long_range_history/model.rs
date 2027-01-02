//! Core typed vocabulary for long-range resource history playback (OPS-0909).
//!
//! Identities reuse the core application and process identity contracts;
//! observations distinguish live snapshots from explicitly archived history;
//! sensitive process fields carry a typed redaction policy.

use std::cmp::Ordering;

use taskforest_core::core::history::ApplicationHistoryIdentity;
use taskforest_core::core::process::ProcessLiveKey;

/// One day in milliseconds (retention windows and fixtures use this unit).
pub const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// Shortest supported long-range retention window.
pub const MIN_RETENTION_DAYS: u16 = 7;
/// Longest supported long-range retention window.
pub const MAX_RETENTION_DAYS: u16 = 30;
/// Hard ceiling for one at-instant top-N result.
pub const MAX_TOP_N_ROWS: usize = 100;
/// Hard ceiling for subjects returned by one range query.
pub const MAX_RANGE_SUBJECTS: usize = 256;
/// Hard ceiling for samples returned per subject by one range query.
pub const MAX_RANGE_POINTS_PER_SUBJECT: usize = 600;
/// Hard ceiling for subjects returned by one aggregate query.
pub const MAX_AGGREGATE_SUBJECTS: usize = 256;
/// Hard ceiling for time buckets in one aggregate query.
pub const MAX_AGGREGATE_BUCKETS: usize = 240;

/// Resource scalar ranked or plotted by long-range history queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LongRangeMetric {
    CpuUsagePct,
    MemoryBytes,
}

impl LongRangeMetric {
    /// Every supported metric, in canonical order.
    pub const ALL: [Self; 2] = [Self::CpuUsagePct, Self::MemoryBytes];

    /// Stable machine-readable token for CLI/export/MCP binding.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::CpuUsagePct => "cpu_usage_pct",
            Self::MemoryBytes => "memory_bytes",
        }
    }

    /// Unit token paired with [`Self::stable_code`].
    #[must_use]
    pub const fn unit(self) -> &'static str {
        match self {
            Self::CpuUsagePct => "percent",
            Self::MemoryBytes => "bytes",
        }
    }
}

/// Half-open wall-clock interval `[from_ms, to_ms)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TimeRange {
    pub from_ms: u64,
    pub to_ms: u64,
}

impl TimeRange {
    /// Build a half-open interval; callers validate through query methods.
    #[must_use]
    pub const fn new(from_ms: u64, to_ms: u64) -> Self {
        Self { from_ms, to_ms }
    }

    /// One instant represented as `[at_ms, at_ms + 1)` for coverage checks.
    #[must_use]
    pub const fn point(at_ms: u64) -> Self {
        Self {
            from_ms: at_ms,
            to_ms: at_ms.saturating_add(1),
        }
    }

    /// Whether the interval contains at least one instant.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.from_ms < self.to_ms
    }

    /// Width in milliseconds (saturating for malformed input).
    #[must_use]
    pub const fn duration_ms(self) -> u64 {
        self.to_ms.saturating_sub(self.from_ms)
    }

    /// Whether `at_ms` lies inside the half-open interval.
    #[must_use]
    pub const fn contains(self, at_ms: u64) -> bool {
        at_ms >= self.from_ms && at_ms < self.to_ms
    }

    /// Whether two half-open intervals share at least one instant.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        self.from_ms < other.to_ms && other.from_ms < self.to_ms
    }
}

/// One retained history segment identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SegmentId(pub u64);

impl SegmentId {
    /// Raw segment number for exports/audit.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Integrity state of one retained segment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SegmentIntegrity {
    Healthy,
    Missing,
    Corrupt { reason: String },
}

/// Metadata for one bounded retained segment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedSegment {
    pub id: SegmentId,
    pub range: TimeRange,
    pub integrity: SegmentIntegrity,
}

/// Validated long-range retention window (7..=30 days).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetentionConfig {
    days: u16,
}

/// Typed rejection of an unsupported retention day count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetentionError {
    BelowMinimum { days: u16 },
    AboveMaximum { days: u16 },
}

impl RetentionError {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::BelowMinimum { .. } => "below_minimum",
            Self::AboveMaximum { .. } => "above_maximum",
        }
    }
}

impl RetentionConfig {
    /// Validate a retention window in days; only 7 through 30 are supported.
    pub fn new(days: u16) -> Result<Self, RetentionError> {
        if days < MIN_RETENTION_DAYS {
            Err(RetentionError::BelowMinimum { days })
        } else if days > MAX_RETENTION_DAYS {
            Err(RetentionError::AboveMaximum { days })
        } else {
            Ok(Self { days })
        }
    }

    /// The minimum supported retention configuration.
    #[must_use]
    pub const fn seven_days() -> Self {
        Self {
            days: MIN_RETENTION_DAYS,
        }
    }

    /// The maximum supported retention configuration.
    #[must_use]
    pub const fn thirty_days() -> Self {
        Self {
            days: MAX_RETENTION_DAYS,
        }
    }

    /// Configured retention in days.
    #[must_use]
    pub const fn days(self) -> u16 {
        self.days
    }

    /// Configured retention width in milliseconds.
    #[must_use]
    pub const fn window_ms(self) -> u64 {
        (self.days as u64) * DAY_MS
    }

    /// Resolve the retained `[floor, now]` interval for a query anchor.
    #[must_use]
    pub const fn resolve_window(self, now_ms: u64) -> RetentionWindow {
        RetentionWindow {
            floor_ms: now_ms.saturating_sub(self.window_ms()),
            ceiling_ms: now_ms,
            window_ms: self.window_ms(),
        }
    }
}

/// Resolved retention window around an explicit query anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetentionWindow {
    pub floor_ms: u64,
    pub ceiling_ms: u64,
    pub window_ms: u64,
}

/// Typed unavailability caused by the retention window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RetentionUnavailable {
    RangeExceedsRetention {
        requested_ms: u64,
        retention_ms: u64,
    },
    RangeOutsideRetention {
        requested_from_ms: u64,
        retention_floor_ms: u64,
    },
    InstantOutsideRetention {
        at_ms: u64,
        retention_floor_ms: u64,
    },
}

impl RetentionUnavailable {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(&self) -> &'static str {
        match self {
            Self::RangeExceedsRetention { .. } => "range_exceeds_retention",
            Self::RangeOutsideRetention { .. } => "range_outside_retention",
            Self::InstantOutsideRetention { .. } => "instant_outside_retention",
        }
    }
}

/// Typed query failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryError {
    InvalidRange,
    InvalidLimit,
    InvalidBucket,
    TooManyBuckets { requested: usize, limit: usize },
    RetentionUnavailable(RetentionUnavailable),
}

impl QueryError {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(&self) -> &'static str {
        match self {
            Self::InvalidRange => "invalid_range",
            Self::InvalidLimit => "invalid_limit",
            Self::InvalidBucket => "invalid_bucket",
            Self::TooManyBuckets { .. } => "too_many_buckets",
            Self::RetentionUnavailable(reason) => reason.stable_code(),
        }
    }
}

/// Stable sample subject: an application, an application group or an exact
/// live process identity (PID plus provider start token).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ResourceSubject {
    Application(ApplicationHistoryIdentity),
    ApplicationGroup(String),
    Process(ProcessLiveKey),
}

/// Kind tag for filtering subjects without matching their identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SubjectKind {
    Application,
    ApplicationGroup,
    Process,
}

impl SubjectKind {
    const fn rank(self) -> u8 {
        match self {
            Self::Application => 0,
            Self::ApplicationGroup => 1,
            Self::Process => 2,
        }
    }
}

impl ResourceSubject {
    /// Build a process subject from a PID and its provider start token.
    #[must_use]
    pub fn process(pid: u32, start_token: u64) -> Option<Self> {
        ProcessLiveKey::new(pid, start_token).map(Self::Process)
    }

    /// Build an application-group subject with a non-empty name.
    #[must_use]
    pub fn application_group(name: impl Into<String>) -> Option<Self> {
        let name = name.into();
        (!name.trim().is_empty()).then_some(Self::ApplicationGroup(name))
    }

    /// Subject kind tag.
    #[must_use]
    pub const fn kind(&self) -> SubjectKind {
        match self {
            Self::Application(_) => SubjectKind::Application,
            Self::ApplicationGroup(_) => SubjectKind::ApplicationGroup,
            Self::Process(_) => SubjectKind::Process,
        }
    }

    /// Whether the subject identity is non-empty and usable in queries.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Application(identity) => !identity.value().trim().is_empty(),
            Self::ApplicationGroup(name) => !name.trim().is_empty(),
            Self::Process(_) => true,
        }
    }

    /// Stable, deterministic identity key used for tie-breaking and exports.
    #[must_use]
    pub fn stable_key(&self) -> String {
        match self {
            Self::Application(identity) => {
                let kind = if identity.is_verified() {
                    "launcher"
                } else {
                    "process"
                };
                format!("app:{kind}:{}", identity.value())
            }
            Self::ApplicationGroup(name) => format!("group:{name}"),
            Self::Process(key) => format!("process:{}", key.stable_key()),
        }
    }
}

impl Ord for ResourceSubject {
    fn cmp(&self, other: &Self) -> Ordering {
        self.kind()
            .rank()
            .cmp(&other.kind().rank())
            .then_with(|| match (self, other) {
                (Self::Application(left), Self::Application(right)) => {
                    let left_rank = u8::from(!left.is_verified());
                    let right_rank = u8::from(!right.is_verified());
                    (left_rank, left.value()).cmp(&(right_rank, right.value()))
                }
                (Self::ApplicationGroup(left), Self::ApplicationGroup(right)) => left.cmp(right),
                (Self::Process(left), Self::Process(right)) => left.cmp(right),
                _ => Ordering::Equal,
            })
    }
}

impl PartialOrd for ResourceSubject {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Optional subject filter shared by every query shape.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubjectFilter {
    pub kind: Option<SubjectKind>,
    pub subject: Option<ResourceSubject>,
}

impl SubjectFilter {
    /// Whether a subject passes this filter.
    #[must_use]
    pub fn matches(&self, subject: &ResourceSubject) -> bool {
        self.kind.is_none_or(|kind| kind == subject.kind())
            && self.subject.as_ref().is_none_or(|wanted| wanted == subject)
    }
}

/// Sensitivity fields captured for a process observation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessDetails {
    pub name: String,
    pub cmdline: Option<String>,
    pub user: Option<String>,
    pub executable_path: Option<String>,
}

impl ProcessDetails {
    /// Build details with only the non-sensitive display name.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            cmdline: None,
            user: None,
            executable_path: None,
        }
    }

    /// Attach all sensitive fields.
    #[must_use]
    pub fn with_sensitive(
        mut self,
        cmdline: impl Into<String>,
        user: impl Into<String>,
        executable_path: impl Into<String>,
    ) -> Self {
        self.cmdline = Some(cmdline.into());
        self.user = Some(user.into());
        self.executable_path = Some(executable_path.into());
        self
    }
}

/// Privacy policy applied to process fields in query results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RedactionPolicy {
    /// Remove sensitive process fields (`cmdline`, `user`, `executable_path`).
    #[default]
    RedactSensitive,
    /// Include sensitive process fields when present.
    IncludeSensitive,
}

impl RedactionPolicy {
    /// Whether this policy strips sensitive fields.
    #[must_use]
    pub const fn redacts(self) -> bool {
        matches!(self, Self::RedactSensitive)
    }
}

/// Process fields after applying a [`RedactionPolicy`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectedProcessDetails {
    pub name: String,
    pub cmdline: Option<String>,
    pub user: Option<String>,
    pub executable_path: Option<String>,
    pub redacted: bool,
}

impl ProjectedProcessDetails {
    /// Project raw details through the selected policy.
    #[must_use]
    pub fn project(details: &ProcessDetails, policy: RedactionPolicy) -> Self {
        let (cmdline, user, executable_path) = if policy.redacts() {
            (None, None, None)
        } else {
            (
                details.cmdline.clone(),
                details.user.clone(),
                details.executable_path.clone(),
            )
        };
        Self {
            name: details.name.clone(),
            cmdline,
            user,
            executable_path,
            redacted: policy.redacts(),
        }
    }
}

/// Origin marker: live observations and retained history are distinct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryProvenance {
    Live,
    RetainedHistory,
}

impl QueryProvenance {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::RetainedHistory => "retained_history",
        }
    }
}

/// A current live observation. It is never a retained historical sample; only
/// an explicit [`LiveObservation::archive`] call moves it into a segment.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveObservation {
    pub subject: ResourceSubject,
    pub observed_at_ms: u64,
    pub cpu_usage_pct: Option<f64>,
    pub memory_bytes: Option<f64>,
    pub process: Option<ProcessDetails>,
}

impl LiveObservation {
    /// This value is live data, not a historical query result.
    #[must_use]
    pub const fn provenance(&self) -> QueryProvenance {
        QueryProvenance::Live
    }

    /// Explicitly archive the live observation into a retained segment.
    #[must_use]
    pub fn archive(self, segment: SegmentId) -> HistoricalObservation {
        HistoricalObservation {
            subject: self.subject,
            segment,
            observed_at_ms: self.observed_at_ms,
            cpu_usage_pct: self.cpu_usage_pct,
            memory_bytes: self.memory_bytes,
            process: self.process,
        }
    }
}

/// An archived observation eligible for retention and historical queries.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoricalObservation {
    pub subject: ResourceSubject,
    pub segment: SegmentId,
    pub observed_at_ms: u64,
    pub cpu_usage_pct: Option<f64>,
    pub memory_bytes: Option<f64>,
    pub process: Option<ProcessDetails>,
}

impl HistoricalObservation {
    /// This value is retained-history provenance.
    #[must_use]
    pub const fn provenance(&self) -> QueryProvenance {
        QueryProvenance::RetainedHistory
    }

    pub(super) fn metric_value(&self, metric: LongRangeMetric) -> Option<f64> {
        match metric {
            LongRangeMetric::CpuUsagePct => self.cpu_usage_pct,
            LongRangeMetric::MemoryBytes => self.memory_bytes,
        }
    }
}

/// Typed ingestion/segment failure of the in-memory history index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    InvalidTimestamp,
    InvalidValue,
    InvalidSubject,
    DuplicateSegment(SegmentId),
    OverlappingSegment(SegmentId),
    UnknownSegment(SegmentId),
    SegmentUnavailable(SegmentId),
    DuplicateObservation {
        subject: ResourceSubject,
        observed_at_ms: u64,
    },
}

impl StoreError {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(&self) -> &'static str {
        match self {
            Self::InvalidTimestamp => "invalid_timestamp",
            Self::InvalidValue => "invalid_value",
            Self::InvalidSubject => "invalid_subject",
            Self::DuplicateSegment(_) => "duplicate_segment",
            Self::OverlappingSegment(_) => "overlapping_segment",
            Self::UnknownSegment(_) => "unknown_segment",
            Self::SegmentUnavailable(_) => "segment_unavailable",
            Self::DuplicateObservation { .. } => "duplicate_observation",
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct StoredObservation {
    pub(super) revision: u64,
    pub(super) observation: HistoricalObservation,
}
