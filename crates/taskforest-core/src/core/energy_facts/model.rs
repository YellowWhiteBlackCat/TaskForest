//! Shared typed model for macOS energy and sensor facts (PLAT-0903).
//!
//! Every fact carries an explicit [`DiagnosticEvidenceState`] and scalar
//! observations that never fold a missing value into zero. Per-process rows
//! bind to an exact [`ProcessLiveKey`] (PID plus provider start token), and
//! every collection is bounded and deterministically ordered. Core performs no
//! OS I/O, clock read, or command spawn; providers supply observed timestamps
//! and fixture facts.

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::failure::FailureKind;
use crate::core::metrics::ScalarObservation;
use crate::core::process::identity::ProcessLiveKey;

use super::aggregate::TwelveHourPowerAggregate;
use super::platform::EnergyPlatform;

/// Hard ceiling on per-process energy rows retained in one snapshot.
pub const MAX_ENERGY_PROCESS_ROWS: usize = 1_024;

/// Hard ceiling on GPU history samples retained in one series.
pub const MAX_GPU_HISTORY_SAMPLES: usize = 240;

/// Maximum characters retained for one process display name.
pub const MAX_PROCESS_NAME_CHARS: usize = 128;

/// Map a typed evidence state to the scalar failure vocabulary.
///
/// `Observed` has no failure; the four unavailable reasons stay distinct.
#[must_use]
pub const fn failure_kind_for_state(state: DiagnosticEvidenceState) -> Option<FailureKind> {
    match state {
        DiagnosticEvidenceState::Observed => None,
        DiagnosticEvidenceState::MissingObservation => Some(FailureKind::TemporarilyUnavailable),
        DiagnosticEvidenceState::PermissionDenied => Some(FailureKind::PermissionDenied),
        DiagnosticEvidenceState::Unsupported => Some(FailureKind::Unsupported),
        DiagnosticEvidenceState::ExternalBlocked => Some(FailureKind::ProviderFault),
    }
}

/// Normalize an unavailable state: an unavailable fact cannot be `Observed`.
#[must_use]
pub(crate) const fn normalize_unavailable_state(
    state: DiagnosticEvidenceState,
) -> DiagnosticEvidenceState {
    if state.is_observed() {
        DiagnosticEvidenceState::MissingObservation
    } else {
        state
    }
}

/// Construct an unavailable scalar with the failure matching `state`.
#[must_use]
pub(crate) fn unavailable_scalar<T>(state: DiagnosticEvidenceState) -> ScalarObservation<T> {
    let state = normalize_unavailable_state(state);
    let failure = match failure_kind_for_state(state) {
        Some(failure) => failure,
        None => FailureKind::TemporarilyUnavailable,
    };
    ScalarObservation::unavailable(failure)
}

const fn evidence_state_rank(state: DiagnosticEvidenceState) -> u8 {
    match state {
        DiagnosticEvidenceState::Observed => 0,
        DiagnosticEvidenceState::MissingObservation => 1,
        DiagnosticEvidenceState::Unsupported => 2,
        DiagnosticEvidenceState::ExternalBlocked => 3,
        DiagnosticEvidenceState::PermissionDenied => 4,
    }
}

/// Merge two evidence states: any observed facet keeps the collection observed,
/// otherwise the strongest unavailable reason wins.
#[must_use]
pub(crate) fn merge_evidence_states(
    left: DiagnosticEvidenceState,
    right: DiagnosticEvidenceState,
) -> DiagnosticEvidenceState {
    if left.is_observed() || right.is_observed() {
        return DiagnosticEvidenceState::Observed;
    }
    if evidence_state_rank(right) > evidence_state_rank(left) {
        right
    } else {
        left
    }
}

/// Bound and sanitize a process display name (no control characters).
#[must_use]
pub fn sanitize_process_name(raw: &str) -> String {
    raw.chars()
        .filter(|character| !character.is_control())
        .take(MAX_PROCESS_NAME_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Unit reported with a per-process Energy Impact score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EnergyImpactUnit {
    /// Unitless composite Activity Monitor-style score.
    CompositeScore,
    /// Estimated power draw in watts.
    Watt,
    /// No unit was observed; the score is never presented as measured.
    #[default]
    Unspecified,
}

/// How an Energy Impact score was derived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EnergyImpactBasis {
    /// Parsed from an Activity Monitor/top-style energy table.
    ActivityMonitorTable,
    /// Parsed from a powermetrics-style sample.
    PowermetricsSample,
    /// Folded from observed CPU, GPU, and wakeup components.
    CompositeCpuGpuWakeups,
    /// No basis was observed.
    #[default]
    Unspecified,
}

/// Per-process Energy Impact score with explicit basis, unit and availability.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnergyImpactFact {
    /// Typed availability for this fact.
    pub state: DiagnosticEvidenceState,
    /// Score observation; unavailable unless a finite non-negative value was
    /// observed with a known unit and basis.
    pub score: ScalarObservation<f32>,
    /// Unit of the score.
    pub unit: EnergyImpactUnit,
    /// Derivation basis of the score.
    pub basis: EnergyImpactBasis,
}

impl Default for EnergyImpactFact {
    fn default() -> Self {
        Self::unavailable(
            DiagnosticEvidenceState::MissingObservation,
            EnergyImpactUnit::Unspecified,
        )
    }
}

impl EnergyImpactFact {
    /// A real Energy Impact observation. Non-finite or negative scores and an
    /// unspecified unit/basis degrade to a typed missing observation rather
    /// than a fabricated value.
    #[must_use]
    pub fn observed(
        score: f32,
        unit: EnergyImpactUnit,
        basis: EnergyImpactBasis,
        observed_at_ms: u64,
    ) -> Self {
        let valid = score.is_finite()
            && score >= 0.0
            && unit != EnergyImpactUnit::Unspecified
            && basis != EnergyImpactBasis::Unspecified;
        if !valid {
            return Self::unavailable(DiagnosticEvidenceState::MissingObservation, unit);
        }
        Self {
            state: DiagnosticEvidenceState::Observed,
            score: ScalarObservation::available(score, observed_at_ms),
            unit,
            basis,
        }
    }

    /// A typed-unavailable Energy Impact fact with no fabricated score.
    #[must_use]
    pub fn unavailable(state: DiagnosticEvidenceState, unit: EnergyImpactUnit) -> Self {
        let state = normalize_unavailable_state(state);
        Self {
            state,
            score: unavailable_scalar(state),
            unit,
            basis: EnergyImpactBasis::Unspecified,
        }
    }

    /// Current score only when the fact is observed.
    #[must_use]
    pub fn current_score(&self) -> Option<f32> {
        self.score.current_value().copied()
    }
}

/// Per-process wakeup count and rate facts.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WakeupFact {
    /// Typed availability for this fact.
    pub state: DiagnosticEvidenceState,
    /// Observed wakeup rate in wakeups per second.
    pub wakeups_per_second: ScalarObservation<f32>,
    /// Observed cumulative wakeup count.
    pub wakeup_count: ScalarObservation<u64>,
}

impl Default for WakeupFact {
    fn default() -> Self {
        Self::unavailable(DiagnosticEvidenceState::MissingObservation)
    }
}

impl WakeupFact {
    /// Construct a wakeup fact from optional observed values. Invalid
    /// (non-finite or negative) rates are ignored, and no observed value yields
    /// a typed missing observation rather than a zero.
    #[must_use]
    pub fn observed(
        wakeups_per_second: Option<f32>,
        wakeup_count: Option<u64>,
        observed_at_ms: u64,
    ) -> Self {
        let rate = wakeups_per_second.filter(|value| value.is_finite() && *value >= 0.0);
        if rate.is_none() && wakeup_count.is_none() {
            return Self::unavailable(DiagnosticEvidenceState::MissingObservation);
        }
        Self {
            state: DiagnosticEvidenceState::Observed,
            wakeups_per_second: rate.map_or_else(
                || unavailable_scalar(DiagnosticEvidenceState::MissingObservation),
                |value| ScalarObservation::available(value, observed_at_ms),
            ),
            wakeup_count: wakeup_count.map_or_else(
                || unavailable_scalar(DiagnosticEvidenceState::MissingObservation),
                |value| ScalarObservation::available(value, observed_at_ms),
            ),
        }
    }

    /// A typed-unavailable wakeup fact.
    #[must_use]
    pub fn unavailable(state: DiagnosticEvidenceState) -> Self {
        let state = normalize_unavailable_state(state);
        Self {
            state,
            wakeups_per_second: unavailable_scalar(state),
            wakeup_count: unavailable_scalar(state),
        }
    }

    /// Current wakeup rate when observed.
    #[must_use]
    pub fn current_rate(&self) -> Option<f32> {
        self.wakeups_per_second.current_value().copied()
    }

    /// Current wakeup count when observed.
    #[must_use]
    pub fn current_count(&self) -> Option<u64> {
        self.wakeup_count.current_value().copied()
    }
}

/// App Nap state for one process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppNapState {
    /// The process is active and not in App Nap.
    Active,
    /// The process is in App Nap.
    AppNap,
    /// The source could not determine the state.
    #[default]
    Unknown,
    /// The platform or source does not expose App Nap state.
    Unsupported,
}

/// Typed App Nap observation for one process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppNapFact {
    /// Typed availability for the App Nap fact.
    pub availability: DiagnosticEvidenceState,
    /// Observed App Nap state.
    pub state: AppNapState,
}

impl Default for AppNapFact {
    fn default() -> Self {
        Self::unknown()
    }
}

impl AppNapFact {
    /// Process is active (not in App Nap).
    #[must_use]
    pub const fn active() -> Self {
        Self {
            availability: DiagnosticEvidenceState::Observed,
            state: AppNapState::Active,
        }
    }

    /// Process is in App Nap.
    #[must_use]
    pub const fn app_nap() -> Self {
        Self {
            availability: DiagnosticEvidenceState::Observed,
            state: AppNapState::AppNap,
        }
    }

    /// Process App Nap state was not observed.
    #[must_use]
    pub const fn unknown() -> Self {
        Self {
            availability: DiagnosticEvidenceState::MissingObservation,
            state: AppNapState::Unknown,
        }
    }

    /// Platform or source cannot expose App Nap state.
    #[must_use]
    pub const fn unsupported() -> Self {
        Self {
            availability: DiagnosticEvidenceState::Unsupported,
            state: AppNapState::Unsupported,
        }
    }

    /// Build a fact from an observed enum token; unknown maps to a typed
    /// missing observation and unsupported maps to typed unsupported.
    #[must_use]
    pub const fn from_state(state: AppNapState) -> Self {
        match state {
            AppNapState::Active => Self::active(),
            AppNapState::AppNap => Self::app_nap(),
            AppNapState::Unknown => Self::unknown(),
            AppNapState::Unsupported => Self::unsupported(),
        }
    }

    /// Typed-unavailable App Nap fact for the supplied evidence state.
    #[must_use]
    pub const fn unavailable(availability: DiagnosticEvidenceState) -> Self {
        match availability {
            DiagnosticEvidenceState::Observed => Self::unknown(),
            DiagnosticEvidenceState::Unsupported => Self::unsupported(),
            other => Self {
                availability: other,
                state: AppNapState::Unknown,
            },
        }
    }
}

/// Per-process Preventing Sleep boolean fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreventingSleepFact {
    /// Typed availability for the Preventing Sleep fact.
    pub state: DiagnosticEvidenceState,
    /// `Some(true)` / `Some(false)` only when observed; `None` when unavailable.
    pub preventing_sleep: Option<bool>,
}

impl Default for PreventingSleepFact {
    fn default() -> Self {
        Self::unavailable(DiagnosticEvidenceState::MissingObservation)
    }
}

impl PreventingSleepFact {
    /// Observed Preventing Sleep boolean.
    #[must_use]
    pub const fn observed(preventing_sleep: bool) -> Self {
        Self {
            state: DiagnosticEvidenceState::Observed,
            preventing_sleep: Some(preventing_sleep),
        }
    }

    /// Typed-unavailable Preventing Sleep fact; never fabricates `false`.
    #[must_use]
    pub fn unavailable(state: DiagnosticEvidenceState) -> Self {
        Self {
            state: normalize_unavailable_state(state),
            preventing_sleep: None,
        }
    }

    /// Observed boolean only when the fact is actually observed.
    #[must_use]
    pub const fn current(&self) -> Option<bool> {
        if self.state.is_observed() {
            self.preventing_sleep
        } else {
            None
        }
    }
}

/// One GPU History sample; `None` is an explicit measurement gap.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GpuHistorySample {
    /// Measurement timestamp in milliseconds.
    pub measured_at_ms: u64,
    /// Observed GPU utilization percentage, or `None` for an explicit gap.
    pub utilization_pct: Option<f32>,
}

impl GpuHistorySample {
    /// Construct a sample, sanitizing invalid values to an explicit gap.
    #[must_use]
    pub fn new(measured_at_ms: u64, utilization_pct: Option<f32>) -> Self {
        Self {
            measured_at_ms,
            utilization_pct: valid_percent(utilization_pct),
        }
    }

    /// Construct an explicit gap sample.
    #[must_use]
    pub const fn gap(measured_at_ms: u64) -> Self {
        Self {
            measured_at_ms,
            utilization_pct: None,
        }
    }
}

fn valid_percent(value: Option<f32>) -> Option<f32> {
    value.filter(|value| value.is_finite() && *value >= 0.0)
}

/// Bounded, gap-aware GPU History series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuHistorySeries {
    /// Typed availability for the series.
    pub state: DiagnosticEvidenceState,
    /// Samples ordered by ascending measurement time, including explicit gaps.
    pub samples: Vec<GpuHistorySample>,
    /// Number of explicit gaps retained in the series.
    pub gap_samples: usize,
    /// Number of samples dropped by the hard series bound.
    pub truncated_samples: usize,
}

impl Default for GpuHistorySeries {
    fn default() -> Self {
        Self::unavailable(DiagnosticEvidenceState::MissingObservation)
    }
}

impl GpuHistorySeries {
    /// Build a normalized series from raw samples.
    #[must_use]
    pub fn from_samples(samples: Vec<GpuHistorySample>) -> Self {
        Self {
            state: DiagnosticEvidenceState::MissingObservation,
            samples,
            gap_samples: 0,
            truncated_samples: 0,
        }
        .normalized()
    }

    /// A typed-unavailable series with no fabricated samples.
    #[must_use]
    pub fn unavailable(state: DiagnosticEvidenceState) -> Self {
        Self {
            state: normalize_unavailable_state(state),
            samples: Vec::new(),
            gap_samples: 0,
            truncated_samples: 0,
        }
    }

    /// Sort by measurement time, sanitize values, bound to
    /// [`MAX_GPU_HISTORY_SAMPLES`] keeping the most recent samples, and derive
    /// the typed state.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        for sample in &mut self.samples {
            sample.utilization_pct = valid_percent(sample.utilization_pct);
        }
        self.samples.sort_by_key(|sample| sample.measured_at_ms);
        let excess = self.samples.len().saturating_sub(MAX_GPU_HISTORY_SAMPLES);
        if excess > 0 {
            self.samples.drain(..excess);
            self.truncated_samples = self.truncated_samples.saturating_add(excess);
        }
        self.gap_samples = self
            .samples
            .iter()
            .filter(|sample| sample.utilization_pct.is_none())
            .count();
        if self.samples.is_empty() {
            // An empty series carries no observation; preserve a typed
            // unavailable reason (permission denied, unsupported, external
            // block) instead of flattening it to a missing observation.
            if self.state.is_observed() || self.state == DiagnosticEvidenceState::MissingObservation
            {
                self.state = DiagnosticEvidenceState::MissingObservation;
            }
            return self;
        }
        let has_observation = self.gap_samples < self.samples.len();
        self.state = if has_observation {
            DiagnosticEvidenceState::Observed
        } else {
            DiagnosticEvidenceState::MissingObservation
        };
        self
    }

    /// Number of observed (non-gap) samples.
    #[must_use]
    pub fn observed_sample_count(&self) -> usize {
        self.samples.len().saturating_sub(self.gap_samples)
    }

    /// Latest observed sample, skipping explicit gaps.
    #[must_use]
    pub fn latest_observed(&self) -> Option<GpuHistorySample> {
        self.samples
            .iter()
            .rev()
            .find(|sample| sample.utilization_pct.is_some())
            .copied()
    }
}

/// Content Caching availability for the system Cache page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContentCachingState {
    /// Content Caching is enabled; cache activity metrics are meaningful.
    Active,
    /// Content Caching is disabled; cache activity is not meaningful.
    Inactive,
    /// Caching state could not be observed.
    #[default]
    Unknown,
    /// The platform or source does not expose Content Caching.
    Unsupported,
}

/// System Cache / Content Caching activity facts.
///
/// Metrics are only populated when Content Caching is active; an inactive or
/// unavailable caching state leaves every metric typed-unavailable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CacheActivityFacts {
    /// Typed availability for the cache activity facts.
    pub state: DiagnosticEvidenceState,
    /// Content Caching state.
    pub content_caching: ContentCachingState,
    /// Bytes currently held in the cache.
    pub cache_bytes: ScalarObservation<u64>,
    /// Cache hits.
    pub cache_hits: ScalarObservation<u64>,
    /// Cache misses.
    pub cache_misses: ScalarObservation<u64>,
    /// Bytes served from the cache.
    pub bytes_served: ScalarObservation<u64>,
    /// Bytes uploaded into the cache.
    pub bytes_uploaded: ScalarObservation<u64>,
}

impl Default for CacheActivityFacts {
    fn default() -> Self {
        Self::unavailable(DiagnosticEvidenceState::MissingObservation)
    }
}

impl CacheActivityFacts {
    /// Active Content Caching with optional observed metrics. Missing metrics
    /// stay typed-unavailable and are never fabricated as zero.
    #[must_use]
    pub fn active(
        observed_at_ms: u64,
        cache_bytes: Option<u64>,
        cache_hits: Option<u64>,
        cache_misses: Option<u64>,
        bytes_served: Option<u64>,
        bytes_uploaded: Option<u64>,
    ) -> Self {
        let scalar = |value: Option<u64>| {
            value.map_or_else(
                || unavailable_scalar(DiagnosticEvidenceState::MissingObservation),
                |value| ScalarObservation::available(value, observed_at_ms),
            )
        };
        Self {
            state: DiagnosticEvidenceState::Observed,
            content_caching: ContentCachingState::Active,
            cache_bytes: scalar(cache_bytes),
            cache_hits: scalar(cache_hits),
            cache_misses: scalar(cache_misses),
            bytes_served: scalar(bytes_served),
            bytes_uploaded: scalar(bytes_uploaded),
        }
    }

    /// Content Caching is disabled: cache activity is typed unsupported and no
    /// metric is fabricated.
    #[must_use]
    pub fn inactive() -> Self {
        Self::with_caching_state(
            DiagnosticEvidenceState::Unsupported,
            ContentCachingState::Inactive,
        )
    }

    /// Platform/source does not expose Content Caching.
    #[must_use]
    pub fn unsupported() -> Self {
        Self::with_caching_state(
            DiagnosticEvidenceState::Unsupported,
            ContentCachingState::Unsupported,
        )
    }

    /// Typed-unavailable cache facts for the supplied evidence state.
    #[must_use]
    pub fn unavailable(state: DiagnosticEvidenceState) -> Self {
        let state = normalize_unavailable_state(state);
        let content_caching = match state {
            DiagnosticEvidenceState::Unsupported => ContentCachingState::Unsupported,
            _ => ContentCachingState::Unknown,
        };
        Self::with_caching_state(state, content_caching)
    }

    fn with_caching_state(
        state: DiagnosticEvidenceState,
        content_caching: ContentCachingState,
    ) -> Self {
        Self {
            state,
            content_caching,
            cache_bytes: unavailable_scalar(state),
            cache_hits: unavailable_scalar(state),
            cache_misses: unavailable_scalar(state),
            bytes_served: unavailable_scalar(state),
            bytes_uploaded: unavailable_scalar(state),
        }
    }
}

/// One per-process energy row bound to an exact live process identity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessEnergyFacts {
    /// Exact PID plus provider-issued start token.
    pub identity: ProcessLiveKey,
    /// Bounded process display name.
    pub name: String,
    /// Observation timestamp in milliseconds.
    pub observed_at_ms: u64,
    /// Energy Impact score with basis and unit.
    pub energy_impact: EnergyImpactFact,
    /// Wakeup count/rate.
    pub wakeups: WakeupFact,
    /// Gap-aware 12-hour power aggregate.
    pub twelve_hour_power: TwelveHourPowerAggregate,
    /// App Nap state.
    pub app_nap: AppNapFact,
    /// Preventing Sleep state.
    pub preventing_sleep: PreventingSleepFact,
}

impl ProcessEnergyFacts {
    /// A fully unavailable process row pinned to its exact identity.
    #[must_use]
    pub fn unavailable(
        identity: ProcessLiveKey,
        name: &str,
        observed_at_ms: u64,
        state: DiagnosticEvidenceState,
    ) -> Self {
        let state = normalize_unavailable_state(state);
        Self {
            identity,
            name: sanitize_process_name(name),
            observed_at_ms,
            energy_impact: EnergyImpactFact::unavailable(state, EnergyImpactUnit::Unspecified),
            wakeups: WakeupFact::unavailable(state),
            twelve_hour_power: TwelveHourPowerAggregate::unavailable(state),
            app_nap: AppNapFact::unavailable(state),
            preventing_sleep: PreventingSleepFact::unavailable(state),
        }
    }

    /// Overall typed state: observed when any facet is observed, otherwise the
    /// strongest unavailable reason.
    #[must_use]
    pub fn state(&self) -> DiagnosticEvidenceState {
        let merged = merge_evidence_states(self.energy_impact.state, self.wakeups.state);
        let merged = merge_evidence_states(merged, self.twelve_hour_power.state);
        let merged = merge_evidence_states(merged, self.app_nap.availability);
        merge_evidence_states(merged, self.preventing_sleep.state)
    }
}

/// Bounded, deterministically ordered energy facts snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnergyFactsSnapshot {
    /// Platform that produced these facts.
    pub platform: EnergyPlatform,
    /// Observation timestamp in milliseconds.
    pub observed_at_ms: u64,
    /// Overall typed state across process, GPU history, and cache facets.
    pub state: DiagnosticEvidenceState,
    /// Typed state of the per-process energy table.
    pub process_state: DiagnosticEvidenceState,
    /// Per-process energy rows ordered by exact process identity.
    pub processes: Vec<ProcessEnergyFacts>,
    /// Bounded system GPU History series.
    pub gpu_history: GpuHistorySeries,
    /// System Cache / Content Caching activity facts.
    pub cache: CacheActivityFacts,
    /// Number of process rows dropped by the hard row bound.
    pub truncated_processes: usize,
}

impl EnergyFactsSnapshot {
    /// Normalize and bound a snapshot: rows sort by `(pid, start_token)`, the
    /// row list clamps to [`MAX_ENERGY_PROCESS_ROWS`], and the GPU series is
    /// normalized and bounded.
    #[must_use]
    pub fn bounded(
        platform: EnergyPlatform,
        observed_at_ms: u64,
        process_state: DiagnosticEvidenceState,
        mut processes: Vec<ProcessEnergyFacts>,
        gpu_history: GpuHistorySeries,
        cache: CacheActivityFacts,
    ) -> Self {
        processes.sort_by_key(|process| process.identity);
        let excess = processes.len().saturating_sub(MAX_ENERGY_PROCESS_ROWS);
        if excess > 0 {
            processes.truncate(MAX_ENERGY_PROCESS_ROWS);
        }
        let gpu_history = gpu_history.normalized();
        let mut process_state = process_state;
        if process_state.is_observed() && processes.is_empty() {
            process_state = DiagnosticEvidenceState::MissingObservation;
        }
        let state = merge_evidence_states(
            merge_evidence_states(process_state, gpu_history.state),
            cache.state,
        );
        Self {
            platform,
            observed_at_ms,
            state,
            process_state,
            processes,
            gpu_history,
            cache,
            truncated_processes: excess,
        }
    }
}
