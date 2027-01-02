//! Per-process accelerator (GPU/NPU) engine and memory attribution facts
//! (PLAT-0901).
//!
//! This module owns the platform-neutral projection for per-process
//! accelerator attribution. It reuses the existing GPU engine facts
//! ([`ProcessGpuEngines`]) instead of defining a second engine model, and adds:
//!
//! * typed accelerator memory categories (`dedicated`, `shared`, `system`,
//!   `unknown`) where every missing category is an explicit unavailable
//!   observation, never a fabricated zero;
//! * per-process NPU engine facts that stay typed-unavailable when the platform
//!   cannot observe an NPU fdinfo layout;
//! * a bounded, deterministically ordered collection result with one typed
//!   overall state plus per-category states.
//!
//! Honesty contract: absent hardware, missing fdinfo keys, and denied procfs
//! reads all stay distinct unavailable states. A dedicated/shared total is only
//! produced when both categories were actually observed.
//!
//! Platform scope: this slice ships the Linux procfs provider seam first.
//! Windows PDH GPU Engine/NPU counters and macOS ANE helper/powermetrics remain
//! documented as typed seams (`DiagnosticEvidenceState::Unsupported` /
//! `ExternalBlocked` plus unavailable `ScalarObservation`s), not implemented
//! here, and neither is inferred from another platform's observation.

use serde::{Deserialize, Serialize};

use crate::core::device_state::{DeviceState, DeviceStatus};
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::failure::FailureKind;
use crate::core::metrics::ScalarObservation;
use crate::core::npu::NpuEngineKind;
use crate::core::process_telemetry::{ProcessGpuEngines, ProcessIdentity};

/// Hard ceiling on processes retained in one accelerator attribution
/// collection. Excess rows are counted in
/// [`AcceleratorAttributionCollection::truncated_processes`].
pub const MAX_ACCELERATOR_ATTRIBUTION_PROCESSES: usize = 1_024;

/// Hard ceiling on engine rows retained per process and accelerator class.
pub const MAX_ACCELERATOR_ENGINES_PER_PROCESS: usize = 64;

/// Default ceiling on descriptor entries inspected per process.
pub const MAX_ACCELERATOR_FDS_PER_PROCESS: usize = 256;

/// Default ceiling on fdinfo lines parsed per descriptor.
pub const MAX_ACCELERATOR_FDINFO_LINES: usize = 512;

/// Default ceiling on bytes read from one fdinfo descriptor.
pub const MAX_ACCELERATOR_FDINFO_BYTES: usize = 64 * 1024;

/// Map a diagnostic evidence state to the scalar failure vocabulary for
/// unavailable observations. `Observed` has no failure.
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

const fn evidence_state_rank(state: DiagnosticEvidenceState) -> u8 {
    match state {
        DiagnosticEvidenceState::Observed => 0,
        DiagnosticEvidenceState::MissingObservation => 1,
        DiagnosticEvidenceState::Unsupported => 2,
        DiagnosticEvidenceState::ExternalBlocked => 3,
        DiagnosticEvidenceState::PermissionDenied => 4,
    }
}

fn merge_evidence_states(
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

/// Hardware ownership category for accelerator memory attribution.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum AcceleratorMemoryCategory {
    /// Device-local dedicated memory (for example VRAM).
    Dedicated,
    /// Shared aperture/system memory committed by the accelerator (for example
    /// GTT).
    Shared,
    /// System memory accounted by the accelerator driver (for example xe
    /// `system` regions).
    System,
    /// Observed memory keys whose region name does not map to the categories
    /// above. Preserved rather than discarded.
    #[default]
    Unknown,
}

impl AcceleratorMemoryCategory {
    /// Deterministic category order used by projections and exports.
    pub const ALL: [Self; 4] = [Self::Dedicated, Self::Shared, Self::System, Self::Unknown];

    /// Stable snake_case token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dedicated => "dedicated",
            Self::Shared => "shared",
            Self::System => "system",
            Self::Unknown => "unknown",
        }
    }
}

/// Provenance of an accelerator memory observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AcceleratorMemorySource {
    /// DRM fdinfo `drm-total-<region>` key family.
    DrmFdinfoTotal,
    /// DRM fdinfo `drm-memory-<region>` key family.
    DrmFdinfoMemory,
    /// DRM fdinfo `drm-resident-<region>` key family.
    DrmFdinfoResident,
    /// Accel/NPU fdinfo `accel-*` key family.
    AccelFdinfo,
    /// Values from more than one provenance family were summed.
    Mixed,
    /// No observation provenance (unavailable fact).
    #[default]
    Unspecified,
}

/// One accelerator memory category fact for one process.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcceleratorMemoryFact {
    /// Memory ownership category.
    pub category: AcceleratorMemoryCategory,
    /// Typed evidence state for this category.
    pub state: DiagnosticEvidenceState,
    /// Observed bytes, typed-unavailable when no key was observed.
    pub bytes: ScalarObservation<u64>,
    /// Provenance of the observation.
    pub source: AcceleratorMemorySource,
}

impl AcceleratorMemoryFact {
    /// A typed-unavailable category fact. `Observed` is normalized to
    /// `MissingObservation` because an unavailable fact cannot be observed.
    #[must_use]
    pub fn unavailable(
        category: AcceleratorMemoryCategory,
        state: DiagnosticEvidenceState,
    ) -> Self {
        let state = if state.is_observed() {
            DiagnosticEvidenceState::MissingObservation
        } else {
            state
        };
        let failure = failure_kind_for_state(state).unwrap_or(FailureKind::TemporarilyUnavailable);
        Self {
            category,
            state,
            bytes: ScalarObservation::unavailable(failure),
            source: AcceleratorMemorySource::Unspecified,
        }
    }

    /// A real memory observation in bytes.
    #[must_use]
    pub fn observed(
        category: AcceleratorMemoryCategory,
        bytes: u64,
        source: AcceleratorMemorySource,
        observed_at_ms: u64,
    ) -> Self {
        Self {
            category,
            state: DiagnosticEvidenceState::Observed,
            bytes: ScalarObservation::available(bytes, observed_at_ms),
            source,
        }
    }

    /// Current observed bytes when this fact is observed and current.
    #[must_use]
    pub fn current_bytes(&self) -> Option<u64> {
        self.bytes.current_value().copied()
    }

    /// True when this category carries a real observation.
    #[must_use]
    pub const fn is_observed(&self) -> bool {
        self.state.is_observed()
    }
}

/// Per-process accelerator memory attribution split by ownership category.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcceleratorMemoryAttribution {
    /// Overall typed state across the four categories: observed when at least
    /// one category is observed, otherwise the strongest unavailable reason.
    pub state: DiagnosticEvidenceState,
    /// Dedicated device-local memory.
    pub dedicated: AcceleratorMemoryFact,
    /// Shared aperture memory.
    pub shared: AcceleratorMemoryFact,
    /// System memory accounted by the accelerator driver.
    pub system: AcceleratorMemoryFact,
    /// Observed memory keys in an unmapped region.
    pub unknown: AcceleratorMemoryFact,
}

impl Default for AcceleratorMemoryAttribution {
    fn default() -> Self {
        Self::unavailable(DiagnosticEvidenceState::MissingObservation)
    }
}

impl AcceleratorMemoryAttribution {
    /// All four categories unavailable with the same typed reason.
    #[must_use]
    pub fn unavailable(state: DiagnosticEvidenceState) -> Self {
        let state = if state.is_observed() {
            DiagnosticEvidenceState::MissingObservation
        } else {
            state
        };
        Self {
            state,
            dedicated: AcceleratorMemoryFact::unavailable(
                AcceleratorMemoryCategory::Dedicated,
                state,
            ),
            shared: AcceleratorMemoryFact::unavailable(AcceleratorMemoryCategory::Shared, state),
            system: AcceleratorMemoryFact::unavailable(AcceleratorMemoryCategory::System, state),
            unknown: AcceleratorMemoryFact::unavailable(AcceleratorMemoryCategory::Unknown, state),
        }
    }

    /// Build an attribution from the four category facts, deriving the overall
    /// typed state.
    #[must_use]
    pub fn new(
        dedicated: AcceleratorMemoryFact,
        shared: AcceleratorMemoryFact,
        system: AcceleratorMemoryFact,
        unknown: AcceleratorMemoryFact,
    ) -> Self {
        let state = merge_evidence_states(
            merge_evidence_states(dedicated.state, shared.state),
            merge_evidence_states(system.state, unknown.state),
        );
        Self {
            state,
            dedicated,
            shared,
            system,
            unknown,
        }
    }

    /// Look up one category fact.
    #[must_use]
    pub fn fact(&self, category: AcceleratorMemoryCategory) -> &AcceleratorMemoryFact {
        match category {
            AcceleratorMemoryCategory::Dedicated => &self.dedicated,
            AcceleratorMemoryCategory::Shared => &self.shared,
            AcceleratorMemoryCategory::System => &self.system,
            AcceleratorMemoryCategory::Unknown => &self.unknown,
        }
    }

    /// All category facts in deterministic [`AcceleratorMemoryCategory::ALL`]
    /// order.
    #[must_use]
    pub fn facts(&self) -> [&AcceleratorMemoryFact; 4] {
        [&self.dedicated, &self.shared, &self.system, &self.unknown]
    }

    /// Dedicated + shared committed bytes, only when both categories are
    /// actually observed. A missing category never contributes an implicit
    /// zero and never produces a fabricated total.
    #[must_use]
    pub fn dedicated_shared_total_bytes(&self) -> ScalarObservation<u64> {
        match (self.dedicated.current_bytes(), self.shared.current_bytes()) {
            (Some(dedicated), Some(shared)) => {
                let observed_at = self
                    .dedicated
                    .bytes
                    .last_success_ms()
                    .unwrap_or(0)
                    .max(self.shared.bytes.last_success_ms().unwrap_or(0));
                ScalarObservation::available(dedicated.saturating_add(shared), observed_at)
            }
            (dedicated, _) => {
                let missing = if dedicated.is_none() {
                    &self.dedicated
                } else {
                    &self.shared
                };
                let failure = failure_kind_for_state(missing.state)
                    .unwrap_or(FailureKind::TemporarilyUnavailable);
                ScalarObservation::unavailable(failure)
            }
        }
    }
}

/// One NPU engine's attribution for a process.
///
/// `name` is the observed engine key suffix; `kind` is mapped from that
/// observed name only, never from a driver name. Cumulative counters follow
/// the same typed-observation contract as GPU engines: a cold-start rate is a
/// typed gap, never a fabricated zero.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessNpuEngineUsage {
    /// Observed engine name from fdinfo.
    pub name: String,
    /// Observed-name engine class.
    pub kind: NpuEngineKind,
    /// Single-core-equivalent 0–100% utilization when a delta is available.
    pub utilization_pct: ScalarObservation<f32>,
    /// Cumulative busy nanoseconds when the source exposes busy time.
    pub engine_time_ns: ScalarObservation<u64>,
    /// Cumulative engine cycles when the source exposes cycles.
    pub engine_cycles: ScalarObservation<u64>,
}

impl ProcessNpuEngineUsage {
    /// Construct a new NPU engine usage observation.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        utilization_pct: ScalarObservation<f32>,
        engine_time_ns: ScalarObservation<u64>,
        engine_cycles: ScalarObservation<u64>,
    ) -> Self {
        let name = name.into();
        let kind = Self::kind_from_observed_name(&name);
        Self {
            name,
            kind,
            utilization_pct,
            engine_time_ns,
            engine_cycles,
        }
    }

    /// Map an observed fdinfo engine name to an NPU engine kind.
    ///
    /// Only exact observed key names are classified; unmapped names stay
    /// [`NpuEngineKind::Unknown`]. Driver names are never consulted.
    #[must_use]
    pub fn kind_from_observed_name(name: &str) -> NpuEngineKind {
        let clean = name.trim().to_ascii_lowercase();
        let suffix = clean
            .strip_prefix("accel-engine-")
            .or_else(|| clean.strip_prefix("accel-total-busy-"))
            .or_else(|| clean.strip_prefix("accel-total-cycles-"))
            .or_else(|| clean.strip_prefix("accel-cycles-"))
            .or_else(|| clean.strip_prefix("drm-engine-"))
            .or_else(|| clean.strip_prefix("drm-total-busy-"))
            .or_else(|| clean.strip_prefix("drm-total-cycles-"))
            .or_else(|| clean.strip_prefix("drm-cycles-"))
            .unwrap_or(&clean);
        match suffix {
            "compute" => NpuEngineKind::Compute,
            "matrix" => NpuEngineKind::Matrix,
            "vector" => NpuEngineKind::Vector,
            "video" => NpuEngineKind::Video,
            "copy" => NpuEngineKind::Copy,
            _ => NpuEngineKind::Unknown,
        }
    }
}

/// Per-process NPU engine attribution with a typed collection state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessNpuAttribution {
    /// Typed evidence state for the NPU facet. No observed accel fdinfo layout
    /// stays `Unsupported` (or the provider's typed reason), never an observed
    /// zero.
    pub state: DiagnosticEvidenceState,
    /// Observed NPU engines, ordered by ascending engine name.
    pub engines: Vec<ProcessNpuEngineUsage>,
}

impl Default for ProcessNpuAttribution {
    fn default() -> Self {
        Self::unavailable(DiagnosticEvidenceState::MissingObservation)
    }
}

impl ProcessNpuAttribution {
    /// A typed-unavailable NPU facet with no fabricated engine rows.
    #[must_use]
    pub fn unavailable(state: DiagnosticEvidenceState) -> Self {
        let state = if state.is_observed() {
            DiagnosticEvidenceState::MissingObservation
        } else {
            state
        };
        Self {
            state,
            engines: Vec::new(),
        }
    }

    /// A bounded, sorted observed NPU breakdown. Empty input is not an observed
    /// zero; it degrades to `MissingObservation`.
    #[must_use]
    pub fn bounded(mut engines: Vec<ProcessNpuEngineUsage>) -> (Self, usize) {
        engines.sort_by(|left, right| left.name.cmp(&right.name));
        let excess = engines
            .len()
            .saturating_sub(MAX_ACCELERATOR_ENGINES_PER_PROCESS);
        engines.truncate(MAX_ACCELERATOR_ENGINES_PER_PROCESS);
        let state = if engines.is_empty() {
            DiagnosticEvidenceState::MissingObservation
        } else {
            DiagnosticEvidenceState::Observed
        };
        (Self { state, engines }, excess)
    }

    /// A sorted, bounded observed NPU breakdown.
    #[must_use]
    pub fn observed(engines: Vec<ProcessNpuEngineUsage>) -> Self {
        Self::bounded(engines).0
    }
}

/// Truncation counters for one process attribution collection pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AcceleratorAttributionTruncation {
    /// GPU engine rows dropped by the per-process engine bound.
    pub gpu_engines_truncated: usize,
    /// NPU engine rows dropped by the per-process engine bound.
    pub npu_engines_truncated: usize,
    /// Descriptor entries skipped after the per-process descriptor bound.
    pub descriptors_truncated: usize,
    /// fdinfo lines skipped after the per-descriptor line bound.
    pub fdinfo_lines_truncated: usize,
    /// True when at least one fdinfo read hit the byte bound.
    pub fdinfo_bytes_truncated: bool,
}

impl AcceleratorAttributionTruncation {
    /// True when any bounded input was clipped.
    #[must_use]
    pub const fn is_truncated(&self) -> bool {
        self.gpu_engines_truncated > 0
            || self.npu_engines_truncated > 0
            || self.descriptors_truncated > 0
            || self.fdinfo_lines_truncated > 0
            || self.fdinfo_bytes_truncated
    }
}

/// Per-process accelerator attribution combining GPU engines, NPU engines, and
/// accelerator memory categories.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessAcceleratorAttribution {
    /// Stable process identity pinned by the provider.
    pub identity: ProcessIdentity,
    /// Overall typed state across GPU, NPU, and memory facets: observed when at
    /// least one facet is observed, otherwise the strongest unavailable reason.
    pub state: DiagnosticEvidenceState,
    /// Per-process GPU engine breakdown (existing core model).
    pub gpu_engines: ProcessGpuEngines,
    /// Per-process NPU engine attribution.
    pub npu: ProcessNpuAttribution,
    /// Per-process accelerator memory categories.
    pub memory: AcceleratorMemoryAttribution,
    /// Bounds applied while collecting this process.
    pub truncation: AcceleratorAttributionTruncation,
}

impl Default for ProcessAcceleratorAttribution {
    fn default() -> Self {
        Self {
            identity: ProcessIdentity::default(),
            state: DiagnosticEvidenceState::MissingObservation,
            gpu_engines: ProcessGpuEngines::default(),
            npu: ProcessNpuAttribution::default(),
            memory: AcceleratorMemoryAttribution::default(),
            truncation: AcceleratorAttributionTruncation::default(),
        }
    }
}

impl ProcessAcceleratorAttribution {
    /// Construct a normalized per-process attribution: engine rows are sorted
    /// by name and bounded, truncation counters are accumulated, and the
    /// overall state is derived from the facet states.
    #[must_use]
    pub fn new(
        identity: ProcessIdentity,
        mut gpu_engines: ProcessGpuEngines,
        mut npu: ProcessNpuAttribution,
        memory: AcceleratorMemoryAttribution,
        mut truncation: AcceleratorAttributionTruncation,
    ) -> Self {
        gpu_engines
            .engines
            .sort_by(|left, right| left.name.cmp(&right.name));
        let gpu_excess = gpu_engines
            .engines
            .len()
            .saturating_sub(MAX_ACCELERATOR_ENGINES_PER_PROCESS);
        gpu_engines
            .engines
            .truncate(MAX_ACCELERATOR_ENGINES_PER_PROCESS);
        truncation.gpu_engines_truncated =
            truncation.gpu_engines_truncated.saturating_add(gpu_excess);

        npu.engines
            .sort_by(|left, right| left.name.cmp(&right.name));
        let npu_excess = npu
            .engines
            .len()
            .saturating_sub(MAX_ACCELERATOR_ENGINES_PER_PROCESS);
        npu.engines.truncate(MAX_ACCELERATOR_ENGINES_PER_PROCESS);
        truncation.npu_engines_truncated =
            truncation.npu_engines_truncated.saturating_add(npu_excess);
        if npu.engines.is_empty() && npu.state.is_observed() {
            npu.state = DiagnosticEvidenceState::MissingObservation;
        } else if !npu.engines.is_empty() && !npu.state.is_observed() {
            npu.state = DiagnosticEvidenceState::Observed;
        }

        let state = merge_evidence_states(
            DiagnosticEvidenceState::from_device_state(gpu_engines.state),
            merge_evidence_states(npu.state, memory.state),
        );
        Self {
            identity,
            state,
            gpu_engines,
            npu,
            memory,
            truncation,
        }
    }

    /// A typed-unavailable process attribution carrying no fabricated rows.
    #[must_use]
    pub fn unavailable(
        identity: ProcessIdentity,
        state: DiagnosticEvidenceState,
        now_ms: u64,
    ) -> Self {
        let state = if state.is_observed() {
            DiagnosticEvidenceState::MissingObservation
        } else {
            state
        };
        let device_status = match state {
            DiagnosticEvidenceState::Observed => DeviceStatus::Healthy,
            DiagnosticEvidenceState::MissingObservation => DeviceStatus::Stale,
            DiagnosticEvidenceState::PermissionDenied => DeviceStatus::PermissionDenied,
            DiagnosticEvidenceState::Unsupported => DeviceStatus::Unsupported,
            DiagnosticEvidenceState::ExternalBlocked => DeviceStatus::MissingTool,
        };
        let gpu_state = DeviceState::default().transition(device_status, now_ms);
        Self::new(
            identity,
            ProcessGpuEngines::unavailable(gpu_state),
            ProcessNpuAttribution::unavailable(state),
            AcceleratorMemoryAttribution::unavailable(state),
            AcceleratorAttributionTruncation::default(),
        )
    }

    /// Memory category fact lookup.
    #[must_use]
    pub fn memory_fact(&self, category: AcceleratorMemoryCategory) -> &AcceleratorMemoryFact {
        self.memory.fact(category)
    }

    /// True when any GPU engine, NPU engine, or memory category was observed.
    #[must_use]
    pub fn has_observed_accelerator(&self) -> bool {
        !self.gpu_engines.engines.is_empty()
            || !self.npu.engines.is_empty()
            || self.memory.facts().iter().any(|fact| fact.is_observed())
    }
}

/// Bounded per-process accelerator attribution collection result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcceleratorAttributionCollection {
    /// Typed state of the collection pass.
    pub state: DiagnosticEvidenceState,
    /// Wall-clock observation time pinned by the provider.
    pub observed_at_ms: u64,
    /// Per-process rows ordered by `(pid, start_token)`.
    pub processes: Vec<ProcessAcceleratorAttribution>,
    /// Processes dropped by the collection bound.
    pub truncated_processes: usize,
}

impl Default for AcceleratorAttributionCollection {
    fn default() -> Self {
        Self {
            state: DiagnosticEvidenceState::MissingObservation,
            observed_at_ms: 0,
            processes: Vec::new(),
            truncated_processes: 0,
        }
    }
}

impl AcceleratorAttributionCollection {
    /// Build a bounded, deterministically ordered collection.
    #[must_use]
    pub fn new(
        state: DiagnosticEvidenceState,
        observed_at_ms: u64,
        mut processes: Vec<ProcessAcceleratorAttribution>,
        mut truncated_processes: usize,
    ) -> Self {
        processes.sort_by_key(|process| (process.identity.pid, process.identity.start_token));
        let excess = processes
            .len()
            .saturating_sub(MAX_ACCELERATOR_ATTRIBUTION_PROCESSES);
        processes.truncate(MAX_ACCELERATOR_ATTRIBUTION_PROCESSES);
        truncated_processes = truncated_processes.saturating_add(excess);
        Self {
            state,
            observed_at_ms,
            processes,
            truncated_processes,
        }
    }

    /// A successful collection pass (possibly an honest empty host).
    #[must_use]
    pub fn observed(
        observed_at_ms: u64,
        processes: Vec<ProcessAcceleratorAttribution>,
        truncated_processes: usize,
    ) -> Self {
        Self::new(
            DiagnosticEvidenceState::Observed,
            observed_at_ms,
            processes,
            truncated_processes,
        )
    }

    /// A typed-unavailable collection pass with no process rows.
    #[must_use]
    pub fn unavailable(state: DiagnosticEvidenceState, observed_at_ms: u64) -> Self {
        let state = if state.is_observed() {
            DiagnosticEvidenceState::MissingObservation
        } else {
            state
        };
        Self::new(state, observed_at_ms, Vec::new(), 0)
    }

    /// Find a process row by exact identity.
    #[must_use]
    pub fn process(&self, identity: ProcessIdentity) -> Option<&ProcessAcceleratorAttribution> {
        self.processes
            .iter()
            .find(|process| process.identity == identity)
    }

    /// True when no process rows are present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.processes.is_empty()
    }
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_accelerator_attribution_tests.rs"]
mod tests;
