//! Resource-leak heuristics for sustained memory, handle/FD and thread growth
//! (DIAG-0905).
//!
//! The module owns the platform-neutral sample vocabulary and a bounded
//! per-process tracker that classifies a resource series as a suspected leak,
//! not leaking, or insufficient data. It never reads the clock or the OS,
//! never turns a missing observation into zero, never claims a leak across a
//! gap or from too few samples, and never produces a fabricated health score.
//! A finding is only an explanatory hint with a GC/cache/pool caveat; it never
//! ends or controls a process. Findings are ordered deterministically and
//! capped with an explicit truncation ledger.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::core::process::ProcessLiveKey;

/// Hard floor for distinct measured samples required to declare a leak.
pub const LEAK_MIN_REQUIRED_SAMPLES: usize = 3;
/// Default minimum distinct measured samples for one resource series.
pub const DEFAULT_LEAK_MIN_SAMPLES: usize = 5;
/// Hard ceiling for the configurable minimum sample count.
pub const MAX_LEAK_MIN_SAMPLES: usize = 64;
/// Default minimum sustained observation span in milliseconds.
pub const DEFAULT_LEAK_MIN_SPAN_MS: u64 = 60_000;
/// Default maximum interval between adjacent measured samples before a time
/// gap breaks the contiguous run.
pub const DEFAULT_LEAK_MAX_SAMPLE_GAP_MS: u64 = 30_000;
/// Default retained points per process/resource series.
pub const DEFAULT_LEAK_MAX_SAMPLES_PER_SERIES: usize = 64;
/// Hard ceiling for retained points per process/resource series.
pub const MAX_LEAK_SAMPLES_PER_SERIES: usize = 512;
/// Default tracked process identities per tracker.
pub const DEFAULT_LEAK_MAX_TRACKED_PROCESSES: usize = 1_024;
/// Hard ceiling for tracked process identities per tracker.
pub const MAX_LEAK_TRACKED_PROCESSES: usize = 4_096;
/// Default maximum findings returned by one report.
pub const DEFAULT_LEAK_MAX_FINDINGS: usize = 64;
/// Hard ceiling for findings returned by one report.
pub const MAX_LEAK_FINDINGS: usize = 256;

/// One per-process resource family observed by the leak heuristic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeakResourceKind {
    /// Resident/working-set bytes (RSS/USS/working set as reported).
    MemoryBytes,
    /// Kernel handles (Windows-style handle counts).
    Handles,
    /// File descriptors (POSIX-style descriptor counts).
    FileDescriptors,
    /// Thread count.
    Threads,
}

impl LeakResourceKind {
    /// Every kind, in canonical deterministic order.
    pub const ALL: [Self; 4] = [
        Self::MemoryBytes,
        Self::Handles,
        Self::FileDescriptors,
        Self::Threads,
    ];

    const fn index(self) -> usize {
        self as usize
    }
}

/// Explainable caveat attached to every suspected growth finding. Sustained
/// growth alone is not proof of a leak: allocators, caches, GC timing, and
/// resource/worker pools can retain capacity intentionally.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeakCaveat {
    /// Memory growth may be allocator retention, cache, or GC timing.
    GcOrCacheRetention,
    /// Handle/FD growth may be pooled or queued by the runtime.
    PooledResourceRetention,
    /// Thread growth may be a retained worker pool.
    RuntimeWorkerRetention,
}

impl LeakCaveat {
    /// The caveat appropriate for the observed resource kind.
    #[must_use]
    pub const fn for_kind(kind: LeakResourceKind) -> Self {
        match kind {
            LeakResourceKind::MemoryBytes => Self::GcOrCacheRetention,
            LeakResourceKind::Handles | LeakResourceKind::FileDescriptors => {
                Self::PooledResourceRetention
            }
            LeakResourceKind::Threads => Self::RuntimeWorkerRetention,
        }
    }
}

/// One timestamped resource measurement: a value or an explicit gap.
/// `value: None` is a missing observation and is never treated as zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceLeakSample {
    /// Observation instant in milliseconds since the Unix epoch.
    pub observed_at_ms: u64,
    /// Measured value, or `None` for an explicit gap.
    pub value: Option<u64>,
}

/// One ingestion record binding a resource sample to an exact live process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessResourceSample {
    /// Exact live process identity (PID plus start token).
    pub identity: ProcessLiveKey,
    /// Resource family being measured.
    pub kind: LeakResourceKind,
    /// Timestamp and measured value or explicit gap.
    pub sample: ResourceLeakSample,
}

impl ProcessResourceSample {
    /// One per-process resource sample; `value: None` records a gap.
    #[must_use]
    pub const fn new(
        identity: ProcessLiveKey,
        kind: LeakResourceKind,
        observed_at_ms: u64,
        value: Option<u64>,
    ) -> Self {
        Self {
            identity,
            kind,
            sample: ResourceLeakSample {
                observed_at_ms,
                value,
            },
        }
    }
}

/// Per-process resource sample series for one resource kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessResourceSeries {
    /// Exact live process identity.
    pub identity: ProcessLiveKey,
    /// Resource family of every sample in this series.
    pub kind: LeakResourceKind,
    /// Samples in observation order.
    pub samples: Vec<ResourceLeakSample>,
}

/// Configurable growth/noise thresholds for one resource kind.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ResourceLeakThreshold {
    /// Minimum net growth (`last - first`) required to call a series leaking.
    pub min_net_growth: u64,
    /// Minimum slope in units per second.
    pub min_slope_per_second: f64,
    /// Minimum fraction of intervals rising by `step_noise_floor`.
    pub min_rising_interval_ratio: f64,
    /// Step-to-step change below this magnitude is treated as noise.
    pub step_noise_floor: u64,
    /// Largest tolerated drop from an earlier peak.
    pub max_drawdown: u64,
}

impl ResourceLeakThreshold {
    /// Sanitize non-finite floats and clamp the ratio into `0..=1`.
    #[must_use]
    pub fn clamped(self) -> Self {
        let slope = if self.min_slope_per_second.is_finite() {
            self.min_slope_per_second.max(0.0)
        } else {
            0.0
        };
        let ratio = if self.min_rising_interval_ratio.is_finite() {
            self.min_rising_interval_ratio.clamp(0.0, 1.0)
        } else {
            0.75
        };
        Self {
            min_slope_per_second: slope,
            min_rising_interval_ratio: ratio,
            ..self
        }
    }
}

/// Per-kind threshold table carried by [`LeakHeuristicConfig`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ResourceLeakThresholds {
    values: [ResourceLeakThreshold; 4],
}

const fn threshold(
    min_net_growth: u64,
    min_slope_per_second: f64,
    min_rising_interval_ratio: f64,
    step_noise_floor: u64,
    max_drawdown: u64,
) -> ResourceLeakThreshold {
    ResourceLeakThreshold {
        min_net_growth,
        min_slope_per_second,
        min_rising_interval_ratio,
        step_noise_floor,
        max_drawdown,
    }
}

impl Default for ResourceLeakThresholds {
    fn default() -> Self {
        Self {
            values: [
                threshold(1_048_576, 1_024.0, 0.75, 4_096, 4_096),
                threshold(16, 0.1, 0.75, 1, 0),
                threshold(16, 0.1, 0.75, 1, 0),
                threshold(8, 0.05, 0.75, 1, 0),
            ],
        }
    }
}

impl ResourceLeakThresholds {
    /// Thresholds for one resource kind.
    #[must_use]
    pub const fn for_kind(&self, kind: LeakResourceKind) -> ResourceLeakThreshold {
        self.values[kind.index()]
    }

    /// Replace the threshold for one resource kind.
    pub fn set(&mut self, kind: LeakResourceKind, threshold: ResourceLeakThreshold) {
        self.values[kind.index()] = threshold;
    }

    /// Clamp every per-kind threshold.
    #[must_use]
    pub fn clamped(self) -> Self {
        let mut values = self.values;
        for value in &mut values {
            *value = value.clamped();
        }
        Self { values }
    }
}

/// Thresholds, minimum window, and state bounds for leak classification.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LeakHeuristicConfig {
    /// Minimum distinct measured samples in the contiguous run.
    pub min_samples: usize,
    /// Minimum sustained span in milliseconds.
    pub min_span_ms: u64,
    /// Maximum adjacent measured interval before a time gap breaks the run.
    pub max_sample_gap_ms: u64,
    /// Maximum retained points per process/resource series.
    pub max_samples_per_series: usize,
    /// Maximum distinct process identities tracked at once.
    pub max_tracked_processes: usize,
    /// Maximum findings returned by one report.
    pub max_findings: usize,
    /// Per-resource growth/noise thresholds.
    pub thresholds: ResourceLeakThresholds,
}

impl Default for LeakHeuristicConfig {
    fn default() -> Self {
        Self {
            min_samples: DEFAULT_LEAK_MIN_SAMPLES,
            min_span_ms: DEFAULT_LEAK_MIN_SPAN_MS,
            max_sample_gap_ms: DEFAULT_LEAK_MAX_SAMPLE_GAP_MS,
            max_samples_per_series: DEFAULT_LEAK_MAX_SAMPLES_PER_SERIES,
            max_tracked_processes: DEFAULT_LEAK_MAX_TRACKED_PROCESSES,
            max_findings: DEFAULT_LEAK_MAX_FINDINGS,
            thresholds: ResourceLeakThresholds::default(),
        }
    }
}

impl LeakHeuristicConfig {
    /// Clamp bounds and thresholds to the hard ceilings owned by core.
    #[must_use]
    pub fn clamped(self) -> Self {
        let min_samples = self
            .min_samples
            .clamp(LEAK_MIN_REQUIRED_SAMPLES, MAX_LEAK_MIN_SAMPLES);
        Self {
            min_samples,
            max_sample_gap_ms: self.max_sample_gap_ms.max(1),
            max_samples_per_series: self
                .max_samples_per_series
                .clamp(min_samples, MAX_LEAK_SAMPLES_PER_SERIES),
            max_tracked_processes: self
                .max_tracked_processes
                .clamp(1, MAX_LEAK_TRACKED_PROCESSES),
            max_findings: self.max_findings.min(MAX_LEAK_FINDINGS),
            thresholds: self.thresholds.clamped(),
            ..self
        }
    }
}

/// Direction of the observed first-to-last expression for one series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeakTrend {
    /// Last measured value is greater than the first.
    Rising,
    /// Last measured value equals the first.
    Flat,
    /// Last measured value is less than the first.
    Falling,
}

/// Observed facts and threshold comparisons behind a classification. Every
/// field is a measured fact or an exact configured threshold; this is also the
/// explainable confidence basis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeakEvidence {
    /// Distinct measured samples in the trailing contiguous run.
    pub sample_count: usize,
    /// First-to-last span of the trailing run in milliseconds.
    pub span_ms: u64,
    /// First measured instant in the trailing run.
    pub first_observed_at_ms: u64,
    /// First measured value in the trailing run.
    pub first_value: u64,
    /// Last measured value in the trailing run.
    pub last_value: u64,
    /// Net growth (`last - first`, saturating at zero).
    pub net_growth: u64,
    /// First-to-last trend direction.
    pub trend: LeakTrend,
    /// Endpoint growth slope in units per second.
    pub slope_per_second: f64,
    /// Intervals that rose by at least `threshold.step_noise_floor`.
    pub rising_intervals: usize,
    /// Total adjacent intervals in the trailing run.
    pub interval_count: usize,
    /// Largest drop from an earlier peak within the trailing run.
    pub max_drawdown: u64,
    /// Explicit gap samples seen in the bounded window.
    pub explicit_gap_count: usize,
    /// Time-gap breaks seen in the bounded window.
    pub time_gap_count: usize,
    /// Configured minimum sample count.
    pub required_samples: usize,
    /// Configured minimum span in milliseconds.
    pub required_span_ms: u64,
    /// Configured thresholds for this resource kind.
    pub threshold: ResourceLeakThreshold,
}

/// Explainable confidence tier for a suspected leak.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeakConfidenceLevel {
    /// Base criteria just met.
    Low,
    /// Clean run with at least one strong margin (samples, span, or growth).
    Medium,
    /// Clean run with strongly exceeded sample, span, and growth margins.
    High,
}

/// One suspected resource-leak finding. This is an explanatory hint, not a
/// control decision and not a health score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceLeakFinding {
    /// Exact live process identity.
    pub identity: ProcessLiveKey,
    /// Resource family that showed sustained growth.
    pub kind: LeakResourceKind,
    /// Explainable confidence tier.
    pub confidence: LeakConfidenceLevel,
    /// Measured trend, thresholds, and gap facts (the confidence basis).
    pub evidence: LeakEvidence,
    /// GC/cache/pool caveat for this resource family.
    pub caveat: LeakCaveat,
}

/// Why a series has insufficient data for a leak assessment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeakInsufficientReason {
    /// No measured value was observed in the bounded window.
    NoMeasuredSamples,
    /// Too few measured samples exist in the bounded window.
    InsufficientSamples,
    /// Enough samples exist but their span is too short.
    InsufficientSpan,
    /// A gap interrupted the data, leaving too few contiguous samples since it.
    GapInterrupted,
}

/// Typed insufficient-data assessment with observed counts and gap facts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeakInsufficientData {
    /// Typed reason the series cannot be classified yet.
    pub reason: LeakInsufficientReason,
    /// Measured samples in the bounded window.
    pub observed_samples: usize,
    /// Measured samples in the trailing contiguous run.
    pub contiguous_samples: usize,
    /// Required samples for the trailing run.
    pub required_samples: usize,
    /// Trailing run span in milliseconds.
    pub observed_span_ms: u64,
    /// Required span in milliseconds.
    pub required_span_ms: u64,
    /// Explicit gap samples in the bounded window.
    pub explicit_gap_count: usize,
    /// Time-gap breaks in the bounded window.
    pub time_gap_count: usize,
}

/// Why an adequately sampled series is not considered leaking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeakNotLeakingReason {
    /// First and last values are equal.
    Plateau,
    /// Last value is below the first.
    Decline,
    /// Net growth is below `threshold.min_net_growth`.
    BelowMinimumGrowth,
    /// Slope is non-positive or below `threshold.min_slope_per_second`.
    BelowMinimumSlope,
    /// Too many intervals did not rise by the step noise floor.
    InsufficientRisingIntervals,
    /// A drop from an earlier peak exceeded `threshold.max_drawdown`.
    DrawdownExceeded,
}

/// One series classification outcome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "classification", content = "detail", rename_all = "snake_case")]
pub enum LeakOutcome {
    /// Sustained growth met every configured criterion.
    SuspectedLeak(ResourceLeakFinding),
    /// Enough data exists and the series did not meet leak criteria.
    NotLeaking {
        /// Typed reason the series is not leaking.
        reason: LeakNotLeakingReason,
        /// Measured evidence and threshold facts.
        evidence: LeakEvidence,
    },
    /// The series lacks enough contiguous data or span.
    InsufficientData(LeakInsufficientData),
}

/// Full classification result for one process/resource series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeakSeriesAssessment {
    /// Exact live process identity.
    pub identity: ProcessLiveKey,
    /// Resource family of the series.
    pub kind: LeakResourceKind,
    /// Classification and its evidence/reason.
    pub outcome: LeakOutcome,
}

/// Deterministically ordered, bounded finding report for one evaluation pass.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LeakHeuristicReport {
    /// Suspected-leak findings, highest confidence first, then identity/kind.
    pub findings: Vec<ResourceLeakFinding>,
    /// Total suspected findings before applying the cap.
    pub total_finding_count: usize,
    /// Suspected findings omitted by the cap.
    pub truncated_finding_count: usize,
}

/// Bounded per-process resource-history tracker and leak classifier.
///
/// State is keyed by exact [`ProcessLiveKey`]; observing a new start token for
/// the same PID clears the old incarnation's history. Retention is bounded by
/// per-series points, and the process table evicts the smallest exact identity
/// deterministically when at capacity.
#[derive(Debug, Clone, Default)]
pub struct ResourceLeakTracker {
    config: LeakHeuristicConfig,
    processes: BTreeMap<ProcessLiveKey, [Vec<ResourceLeakSample>; 4]>,
    latest_by_pid: BTreeMap<u32, ProcessLiveKey>,
}

impl ResourceLeakTracker {
    /// Build a tracker with clamped bounds and thresholds.
    #[must_use]
    pub fn new(config: LeakHeuristicConfig) -> Self {
        Self {
            config: config.clamped(),
            processes: BTreeMap::new(),
            latest_by_pid: BTreeMap::new(),
        }
    }

    /// Observe one per-process resource sample.
    ///
    /// A non-increasing timestamp is ignored as stale/duplicate. A new start
    /// token for an existing PID resets the old identity's history. Points over
    /// the per-series bound are evicted from the front deterministically.
    pub fn observe(&mut self, sample: ProcessResourceSample) {
        let identity = sample.identity;
        let pid = identity.pid();
        if let Some(previous) = self.latest_by_pid.get(&pid).copied()
            && previous != identity
        {
            self.processes.remove(&previous);
        }
        if !self.processes.contains_key(&identity)
            && self.processes.len() >= self.config.max_tracked_processes
        {
            self.evict_oldest_process();
        }
        self.processes
            .entry(identity)
            .or_insert_with(|| std::array::from_fn(|_| Vec::new()));
        self.latest_by_pid.insert(pid, identity);
        let Some(series_array) = self.processes.get_mut(&identity) else {
            return;
        };
        let series = &mut series_array[sample.kind.index()];
        if series
            .last()
            .is_some_and(|last| sample.sample.observed_at_ms <= last.observed_at_ms)
        {
            return;
        }
        series.push(sample.sample);
        let overflow = series
            .len()
            .saturating_sub(self.config.max_samples_per_series);
        if overflow > 0 {
            series.drain(..overflow);
        }
    }

    /// Retained sample count for one tracked process/resource series.
    #[must_use]
    pub fn sample_count(&self, identity: ProcessLiveKey, kind: LeakResourceKind) -> usize {
        self.processes
            .get(&identity)
            .map_or(0, |series_array| series_array[kind.index()].len())
    }

    /// Classify one tracked series, or `None` when it has no samples.
    #[must_use]
    pub fn assess_series(
        &self,
        identity: ProcessLiveKey,
        kind: LeakResourceKind,
    ) -> Option<LeakSeriesAssessment> {
        let series_array = self.processes.get(&identity)?;
        let samples = &series_array[kind.index()];
        if samples.is_empty() {
            return None;
        }
        Some(classify_resource_series(
            identity,
            kind,
            samples,
            &self.config,
        ))
    }

    /// Classify every tracked series in deterministic identity/kind order.
    #[must_use]
    pub fn assessments(&self) -> Vec<LeakSeriesAssessment> {
        let mut assessments = Vec::new();
        for (identity, series_array) in &self.processes {
            for kind in LeakResourceKind::ALL {
                let samples = &series_array[kind.index()];
                if !samples.is_empty() {
                    assessments.push(classify_resource_series(
                        *identity,
                        kind,
                        samples,
                        &self.config,
                    ));
                }
            }
        }
        assessments
    }

    /// Evaluate all tracked series and return a bounded finding report.
    ///
    /// Findings are ordered by confidence descending, then exact identity, then
    /// resource kind; at most `max_findings` are returned and the remainder is
    /// recorded in the truncation ledger. An empty tracker returns an empty
    /// report.
    #[must_use]
    pub fn evaluate(&self) -> LeakHeuristicReport {
        let assessments = self.assessments();
        let mut findings: Vec<ResourceLeakFinding> = assessments
            .into_iter()
            .filter_map(|assessment| match assessment.outcome {
                LeakOutcome::SuspectedLeak(finding) => Some(finding),
                LeakOutcome::NotLeaking { .. } | LeakOutcome::InsufficientData(_) => None,
            })
            .collect();
        findings.sort_by(|left, right| {
            right
                .confidence
                .cmp(&left.confidence)
                .then_with(|| left.identity.cmp(&right.identity))
                .then_with(|| left.kind.cmp(&right.kind))
        });
        let total_finding_count = findings.len();
        let truncated_finding_count = total_finding_count.saturating_sub(self.config.max_findings);
        findings.truncate(self.config.max_findings);
        LeakHeuristicReport {
            findings,
            total_finding_count,
            truncated_finding_count,
        }
    }

    fn evict_oldest_process(&mut self) {
        if let Some(oldest) = self.processes.keys().next().copied() {
            self.processes.remove(&oldest);
            let pid = oldest.pid();
            if self.latest_by_pid.get(&pid) == Some(&oldest) {
                self.latest_by_pid.remove(&pid);
            }
        }
    }
}

/// Classify one resource series using bounded state and no clock/OS reads.
///
/// Only the last `max_samples_per_series` points are scanned. Timestamps must
/// be strictly increasing; non-increasing entries are ignored like stale
/// tracker updates. Explicit gaps and time gaps (adjacent measured interval
/// above `max_sample_gap_ms`) break the contiguous run, and only the trailing
/// contiguous run can support a finding. Gap counts are reported across the
/// bounded window.
#[must_use]
pub fn classify_resource_series(
    identity: ProcessLiveKey,
    kind: LeakResourceKind,
    samples: &[ResourceLeakSample],
    config: &LeakHeuristicConfig,
) -> LeakSeriesAssessment {
    let config = config.clamped();
    let threshold = config.thresholds.for_kind(kind);
    let start = samples.len().saturating_sub(config.max_samples_per_series);
    let mut explicit_gap_count = 0usize;
    let mut time_gap_count = 0usize;
    let mut total_measured = 0usize;
    let mut last_accepted_at_ms: Option<u64> = None;
    let mut last_measured_at_ms: Option<u64> = None;
    let mut run: Option<RunStats> = None;
    for sample in &samples[start..] {
        if last_accepted_at_ms.is_some_and(|last| sample.observed_at_ms <= last) {
            continue;
        }
        last_accepted_at_ms = Some(sample.observed_at_ms);
        let Some(value) = sample.value else {
            explicit_gap_count += 1;
            run = None;
            last_measured_at_ms = None;
            continue;
        };
        total_measured += 1;
        if let Some(previous_t) = last_measured_at_ms
            && sample.observed_at_ms.saturating_sub(previous_t) > config.max_sample_gap_ms
        {
            time_gap_count += 1;
            run = Some(RunStats::new(sample.observed_at_ms, value));
            last_measured_at_ms = Some(sample.observed_at_ms);
            continue;
        }
        match &mut run {
            Some(stats) => stats.push(sample.observed_at_ms, value, threshold.step_noise_floor),
            None => run = Some(RunStats::new(sample.observed_at_ms, value)),
        }
        last_measured_at_ms = Some(sample.observed_at_ms);
    }
    let assessment = |outcome| LeakSeriesAssessment {
        identity,
        kind,
        outcome,
    };
    let insufficient = |reason, contiguous_samples, observed_span_ms| {
        LeakOutcome::InsufficientData(LeakInsufficientData {
            reason,
            observed_samples: total_measured,
            contiguous_samples,
            required_samples: config.min_samples,
            observed_span_ms,
            required_span_ms: config.min_span_ms,
            explicit_gap_count,
            time_gap_count,
        })
    };
    let Some(stats) = run else {
        let reason = if total_measured == 0 {
            LeakInsufficientReason::NoMeasuredSamples
        } else {
            LeakInsufficientReason::GapInterrupted
        };
        return assessment(insufficient(reason, 0usize, 0u64));
    };
    let span_ms = stats.last_t.saturating_sub(stats.first_t);
    if stats.count < config.min_samples {
        let reason = if (explicit_gap_count > 0 || time_gap_count > 0)
            && total_measured >= config.min_samples
        {
            LeakInsufficientReason::GapInterrupted
        } else {
            LeakInsufficientReason::InsufficientSamples
        };
        return assessment(insufficient(reason, stats.count, span_ms));
    }
    if span_ms < config.min_span_ms {
        return assessment(insufficient(
            LeakInsufficientReason::InsufficientSpan,
            stats.count,
            span_ms,
        ));
    }
    let delta = i128::from(stats.last_v) - i128::from(stats.first_v);
    let net_growth = stats.last_v.saturating_sub(stats.first_v);
    let slope_per_second = if span_ms == 0 {
        0.0
    } else {
        let slope = delta as f64 / (span_ms as f64 / 1000.0);
        if slope.is_finite() { slope } else { 0.0 }
    };
    let trend = match stats.last_v.cmp(&stats.first_v) {
        std::cmp::Ordering::Greater => LeakTrend::Rising,
        std::cmp::Ordering::Less => LeakTrend::Falling,
        std::cmp::Ordering::Equal => LeakTrend::Flat,
    };
    let evidence = LeakEvidence {
        sample_count: stats.count,
        span_ms,
        first_observed_at_ms: stats.first_t,
        first_value: stats.first_v,
        last_value: stats.last_v,
        net_growth,
        trend,
        slope_per_second,
        rising_intervals: stats.rising_intervals,
        interval_count: stats.interval_count,
        max_drawdown: stats.max_drawdown,
        explicit_gap_count,
        time_gap_count,
        required_samples: config.min_samples,
        required_span_ms: config.min_span_ms,
        threshold,
    };
    let required_rising = if evidence.interval_count == 0 {
        0
    } else {
        let raw = (threshold.min_rising_interval_ratio.clamp(0.0, 1.0)
            * evidence.interval_count as f64)
            .ceil();
        if raw.is_finite() {
            (raw as usize).min(evidence.interval_count)
        } else {
            evidence.interval_count
        }
    };
    let not_leaking = if trend == LeakTrend::Flat {
        Some(LeakNotLeakingReason::Plateau)
    } else if trend == LeakTrend::Falling {
        Some(LeakNotLeakingReason::Decline)
    } else if net_growth < threshold.min_net_growth {
        Some(LeakNotLeakingReason::BelowMinimumGrowth)
    } else if slope_per_second <= 0.0 || slope_per_second < threshold.min_slope_per_second {
        Some(LeakNotLeakingReason::BelowMinimumSlope)
    } else if stats.max_drawdown > threshold.max_drawdown {
        Some(LeakNotLeakingReason::DrawdownExceeded)
    } else if stats.rising_intervals < required_rising {
        Some(LeakNotLeakingReason::InsufficientRisingIntervals)
    } else {
        None
    };
    let outcome = match not_leaking {
        Some(reason) => LeakOutcome::NotLeaking { reason, evidence },
        None => LeakOutcome::SuspectedLeak(ResourceLeakFinding {
            identity,
            kind,
            confidence: confidence_for(&evidence),
            evidence,
            caveat: LeakCaveat::for_kind(kind),
        }),
    };
    assessment(outcome)
}

#[derive(Debug, Clone, Copy)]
struct RunStats {
    count: usize,
    first_t: u64,
    last_t: u64,
    first_v: u64,
    last_v: u64,
    peak: u64,
    max_drawdown: u64,
    rising_intervals: usize,
    interval_count: usize,
}

impl RunStats {
    fn new(observed_at_ms: u64, value: u64) -> Self {
        Self {
            count: 1,
            first_t: observed_at_ms,
            last_t: observed_at_ms,
            first_v: value,
            last_v: value,
            peak: value,
            max_drawdown: 0,
            rising_intervals: 0,
            interval_count: 0,
        }
    }

    fn push(&mut self, observed_at_ms: u64, value: u64, step_noise_floor: u64) {
        let previous_value = self.last_v;
        self.count += 1;
        self.last_t = observed_at_ms;
        self.last_v = value;
        self.peak = self.peak.max(value);
        self.max_drawdown = self.max_drawdown.max(self.peak.saturating_sub(value));
        let delta = i128::from(value) - i128::from(previous_value);
        let required_step = i128::from(step_noise_floor.max(1));
        if delta >= required_step {
            self.rising_intervals += 1;
        }
        self.interval_count += 1;
    }
}

fn confidence_for(evidence: &LeakEvidence) -> LeakConfidenceLevel {
    let strong_samples = evidence.sample_count >= evidence.required_samples.saturating_mul(2);
    let strong_span = evidence.required_span_ms == 0
        || evidence.span_ms >= evidence.required_span_ms.saturating_mul(2);
    let strong_growth = evidence.threshold.min_net_growth == 0
        || evidence.net_growth >= evidence.threshold.min_net_growth.saturating_mul(2);
    let clean_run = evidence.max_drawdown == 0
        && evidence.explicit_gap_count == 0
        && evidence.time_gap_count == 0
        && evidence.interval_count > 0
        && evidence.rising_intervals == evidence.interval_count;
    if clean_run && strong_samples && strong_span && strong_growth {
        LeakConfidenceLevel::High
    } else if clean_run && (strong_samples || strong_span || strong_growth) {
        LeakConfidenceLevel::Medium
    } else {
        LeakConfidenceLevel::Low
    }
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_leak_heuristic_tests.rs"]
mod tests;
