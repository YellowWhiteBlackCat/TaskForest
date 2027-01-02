//! Linux per-process GPU/NPU accelerator attribution provider seam
//! (PLAT-0901).
//!
//! The seam reads the procfs tree only: `/proc/<pid>/fd/<n>` symlinks classify
//! DRM (`/dev/dri/`) versus accel/NPU (`/dev/accel/`) descriptors, and the
//! matching `fdinfo/<n>` blob provides the DRM usage-stats ABI:
//!
//! * GPU engines: `drm-engine-<name>` (i915/amdgpu busy ns),
//!   `drm-total-busy-<name>` (xe busy ns), and xe cycle counters
//!   `drm-total-cycles-<name>` / `drm-cycles-<name>`;
//! * accelerator memory categories: `drm-total-<region>`,
//!   `drm-memory-<region>`, `drm-resident-<region>` (plus the `accel-*`
//!   equivalents when an accel descriptor exposes them);
//! * NPU engines: the recognized `accel-engine-*` / `accel-total-busy-*`
//!   key family, or the standard DRM engine keys under `/dev/accel/`. With no
//!   accel descriptor the NPU facet stays typed `Unsupported`, never a
//!   fabricated zero.
//!
//! Engine classes are mapped from observed fdinfo key names through the
//! existing core conventions (`ProcessGpuEngineClass::from_name` and
//! `ProcessNpuEngineUsage::kind_from_observed_name`); driver names are never
//! used to guess a class. All reads are bounded (processes, descriptors,
//! fdinfo lines, fdinfo bytes) and every IO failure maps to a typed state.
//! No command is spawned and no hardware register is queried.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

#[cfg(target_os = "linux")]
use taskforest_contract::ProviderFailure;
#[cfg(target_os = "linux")]
use taskforest_core::ProcessInsightSnapshot;
use taskforest_core::core::accelerator_attribution::{
    AcceleratorAttributionCollection, AcceleratorAttributionTruncation,
    AcceleratorMemoryAttribution, AcceleratorMemoryCategory, AcceleratorMemoryFact,
    AcceleratorMemorySource, MAX_ACCELERATOR_ATTRIBUTION_PROCESSES, MAX_ACCELERATOR_FDINFO_BYTES,
    MAX_ACCELERATOR_FDINFO_LINES, MAX_ACCELERATOR_FDS_PER_PROCESS, ProcessAcceleratorAttribution,
    ProcessNpuAttribution, ProcessNpuEngineUsage,
};
use taskforest_core::core::device_state::{DeviceState, DeviceStatus};
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::process_telemetry::ProcessIdentity;

#[cfg(target_os = "linux")]
use super::facets::{read_process_identity, validate_post_collection_identity};
use super::gpu_engines::{ProcessGpuEngineRateTracker, RawEngineCounters, RawGpuEngineSnapshot};
use super::{state_for_status, status_from_io_error};

/// Bounds applied to one attribution collection pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceleratorAttributionLimits {
    /// Maximum process directories inspected in a bulk pass.
    pub max_processes: usize,
    /// Maximum numeric descriptors inspected per process.
    pub max_descriptors_per_process: usize,
    /// Maximum bytes read from one fdinfo file.
    pub max_fdinfo_bytes: usize,
    /// Maximum fdinfo lines parsed from one descriptor.
    pub max_fdinfo_lines: usize,
}

impl Default for AcceleratorAttributionLimits {
    fn default() -> Self {
        Self {
            max_processes: MAX_ACCELERATOR_ATTRIBUTION_PROCESSES,
            max_descriptors_per_process: MAX_ACCELERATOR_FDS_PER_PROCESS,
            max_fdinfo_bytes: MAX_ACCELERATOR_FDINFO_BYTES,
            max_fdinfo_lines: MAX_ACCELERATOR_FDINFO_LINES,
        }
    }
}

/// Descriptor class recognized from a `/proc/<pid>/fd/<n>` readlink target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AcceleratorDescriptorKind {
    /// DRM render or primary node under `/dev/dri/`.
    Gpu,
    /// Accel/NPU node under `/dev/accel/`.
    Npu,
}

/// Classify an fd readlink target as a GPU or NPU accelerator descriptor.
#[must_use]
pub fn classify_accelerator_target(target: &str) -> Option<AcceleratorDescriptorKind> {
    if target.contains("/dev/accel/") {
        Some(AcceleratorDescriptorKind::Npu)
    } else if target.contains("/dev/dri/") {
        Some(AcceleratorDescriptorKind::Gpu)
    } else {
        None
    }
}

/// One memory fact parsed from a single fdinfo blob.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedMemoryFact {
    /// Parsed byte count.
    pub bytes: u64,
    /// Key-family provenance.
    pub source: AcceleratorMemorySource,
    priority: u8,
}

/// Pure parse result of one accelerator fdinfo blob.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedAcceleratorFdinfo {
    /// Standard DRM engine counters keyed by observed engine name.
    pub gpu_engines: BTreeMap<String, RawEngineCounters>,
    /// Recognized `accel-*` engine counters keyed by observed engine name.
    pub accel_engines: BTreeMap<String, RawEngineCounters>,
    /// Highest-priority memory fact per ownership category.
    pub memory: BTreeMap<AcceleratorMemoryCategory, ParsedMemoryFact>,
    /// True when any `drm-*` key was seen.
    pub saw_drm_keys: bool,
    /// True when any `accel-*` key was seen.
    pub saw_accel_keys: bool,
    /// Lines skipped after the line bound.
    pub lines_truncated: usize,
}

/// Parse a DRM/accel fdinfo blob with a hard line bound.
///
/// Engine keys are checked before memory keys so `drm-total-busy-*` and
/// `drm-total-cycles-*` can never be mistaken for a memory region.
#[must_use]
pub fn parse_accelerator_fdinfo(text: &str, max_lines: usize) -> ParsedAcceleratorFdinfo {
    let mut parsed = ParsedAcceleratorFdinfo::default();
    for (index, line) in text.lines().enumerate() {
        if index >= max_lines {
            parsed.lines_truncated = parsed.lines_truncated.saturating_add(1);
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key.starts_with("drm-") {
            parsed.saw_drm_keys = true;
        }
        if key.starts_with("accel-") {
            parsed.saw_accel_keys = true;
        }
        if apply_engine_line(&mut parsed, key, value) {
            continue;
        }
        apply_memory_line(&mut parsed, key, value);
    }
    parsed
}

fn apply_engine_line(parsed: &mut ParsedAcceleratorFdinfo, key: &str, value: &str) -> bool {
    if let Some(name) = key.strip_prefix("drm-engine-") {
        if let Some(ns) = parse_engine_ns(value) {
            add_engine_ns(&mut parsed.gpu_engines, name, ns);
        }
        true
    } else if let Some(name) = key.strip_prefix("drm-total-busy-") {
        if let Some(ns) = parse_engine_ns(value) {
            add_engine_ns(&mut parsed.gpu_engines, name, ns);
        }
        true
    } else if let Some(name) = key.strip_prefix("drm-total-cycles-") {
        if let Some(cycles) = parse_plain_u64(value) {
            add_engine_cycles(&mut parsed.gpu_engines, name, cycles);
        }
        true
    } else if let Some(name) = key.strip_prefix("drm-cycles-") {
        if let Some(cycles) = parse_plain_u64(value) {
            add_engine_cycles(&mut parsed.gpu_engines, name, cycles);
        }
        true
    } else if let Some(name) = key.strip_prefix("accel-engine-") {
        if let Some(ns) = parse_engine_ns(value) {
            add_engine_ns(&mut parsed.accel_engines, name, ns);
        }
        true
    } else if let Some(name) = key.strip_prefix("accel-total-busy-") {
        if let Some(ns) = parse_engine_ns(value) {
            add_engine_ns(&mut parsed.accel_engines, name, ns);
        }
        true
    } else if let Some(name) = key.strip_prefix("accel-total-cycles-") {
        if let Some(cycles) = parse_plain_u64(value) {
            add_engine_cycles(&mut parsed.accel_engines, name, cycles);
        }
        true
    } else if let Some(name) = key.strip_prefix("accel-cycles-") {
        if let Some(cycles) = parse_plain_u64(value) {
            add_engine_cycles(&mut parsed.accel_engines, name, cycles);
        }
        true
    } else {
        false
    }
}

fn add_engine_ns(engines: &mut BTreeMap<String, RawEngineCounters>, name: &str, ns: u64) {
    if name.is_empty() {
        return;
    }
    let entry = engines.entry(name.to_owned()).or_default();
    entry.ns = Some(entry.ns.unwrap_or(0).saturating_add(ns));
}

fn add_engine_cycles(engines: &mut BTreeMap<String, RawEngineCounters>, name: &str, cycles: u64) {
    if name.is_empty() {
        return;
    }
    let entry = engines.entry(name.to_owned()).or_default();
    entry.cycles = Some(entry.cycles.unwrap_or(0).saturating_add(cycles));
}

fn apply_memory_line(parsed: &mut ParsedAcceleratorFdinfo, key: &str, value: &str) {
    let candidates = [
        ("drm-total-", AcceleratorMemorySource::DrmFdinfoTotal, 3_u8),
        (
            "drm-memory-",
            AcceleratorMemorySource::DrmFdinfoMemory,
            2_u8,
        ),
        (
            "drm-resident-",
            AcceleratorMemorySource::DrmFdinfoResident,
            1_u8,
        ),
        ("accel-total-", AcceleratorMemorySource::AccelFdinfo, 3_u8),
        ("accel-memory-", AcceleratorMemorySource::AccelFdinfo, 2_u8),
        (
            "accel-resident-",
            AcceleratorMemorySource::AccelFdinfo,
            1_u8,
        ),
    ];
    for (prefix, source, priority) in candidates {
        let Some(region) = key.strip_prefix(prefix) else {
            continue;
        };
        let Some(bytes) = parse_accelerator_memory_bytes(value) else {
            return;
        };
        let category = memory_category_for_region(region);
        let candidate = ParsedMemoryFact {
            bytes,
            source,
            priority,
        };
        match parsed.memory.get_mut(&category) {
            Some(existing) if candidate.priority > existing.priority => {
                *existing = candidate;
            }
            Some(existing) if candidate.priority == existing.priority => {
                existing.bytes = existing.bytes.saturating_add(bytes);
            }
            Some(_) => {}
            None => {
                parsed.memory.insert(category, candidate);
            }
        }
        return;
    }
}

/// Map an observed DRM/accel memory region name to an ownership category.
///
/// Only explicit region key names are mapped; unknown regions are preserved as
/// [`AcceleratorMemoryCategory::Unknown`] rather than dropped or guessed.
#[must_use]
pub fn memory_category_for_region(region: &str) -> AcceleratorMemoryCategory {
    let region = region.trim().to_ascii_lowercase();
    if region.starts_with("vram") || region.starts_with("dedicated") {
        AcceleratorMemoryCategory::Dedicated
    } else if region.starts_with("gtt") || region.starts_with("shared") {
        AcceleratorMemoryCategory::Shared
    } else if region.starts_with("system") {
        AcceleratorMemoryCategory::System
    } else {
        AcceleratorMemoryCategory::Unknown
    }
}

/// Parse `<number> ns` strictly; the unit is mandatory.
fn parse_engine_ns(value: &str) -> Option<u64> {
    let mut parts = value.split_whitespace();
    let number = parts.next()?.parse::<u64>().ok()?;
    let unit = parts.next()?;
    if !unit.eq_ignore_ascii_case("ns") || parts.next().is_some() {
        return None;
    }
    Some(number)
}

/// Parse a bare cumulative cycle counter.
fn parse_plain_u64(value: &str) -> Option<u64> {
    value.parse::<u64>().ok()
}

/// Parse a DRM/accel memory size (`<number> <unit>`), rejecting overflow and
/// unknown units.
#[must_use]
pub fn parse_accelerator_memory_bytes(value: &str) -> Option<u64> {
    let mut parts = value.split_whitespace();
    let number = parts.next()?.parse::<u64>().ok()?;
    let unit = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let multiplier = match unit {
        "B" => 1_u64,
        "KiB" | "kB" => 1024,
        "MiB" => 1024 * 1024,
        "GiB" => 1024 * 1024 * 1024,
        "TiB" => 1024 * 1024 * 1024 * 1024,
        _ => return None,
    };
    number.checked_mul(multiplier)
}

/// Map an IO error into the diagnostic evidence vocabulary.
#[must_use]
pub fn evidence_state_for_io_error(error: &io::Error) -> DiagnosticEvidenceState {
    match error.kind() {
        io::ErrorKind::PermissionDenied => DiagnosticEvidenceState::PermissionDenied,
        io::ErrorKind::NotFound => DiagnosticEvidenceState::MissingObservation,
        io::ErrorKind::Unsupported => DiagnosticEvidenceState::Unsupported,
        _ => DiagnosticEvidenceState::ExternalBlocked,
    }
}

/// Read one fdinfo file with a hard byte bound.
///
/// Returns the lossy UTF-8 text and whether bytes past the bound were clipped.
pub fn read_bounded_fdinfo_text(path: &Path, max_bytes: usize) -> io::Result<(String, bool)> {
    let file = File::open(path)?;
    let mut limited = file.take(max_bytes.saturating_add(1) as u64);
    let mut buffer = Vec::new();
    limited.read_to_end(&mut buffer)?;
    let truncated = buffer.len() > max_bytes;
    if truncated {
        buffer.truncate(max_bytes);
    }
    Ok((String::from_utf8_lossy(&buffer).into_owned(), truncated))
}

fn merge_engine_map(
    target: &mut BTreeMap<String, RawEngineCounters>,
    source: &BTreeMap<String, RawEngineCounters>,
) {
    for (name, counters) in source {
        let entry = target.entry(name.clone()).or_default();
        if let Some(ns) = counters.ns {
            entry.ns = Some(entry.ns.unwrap_or(0).saturating_add(ns));
        }
        if let Some(cycles) = counters.cycles {
            entry.cycles = Some(entry.cycles.unwrap_or(0).saturating_add(cycles));
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct MemoryAccumulator {
    bytes: u64,
    source: Option<AcceleratorMemorySource>,
    mixed: bool,
}

impl MemoryAccumulator {
    fn merge(&mut self, fact: ParsedMemoryFact) {
        self.bytes = self.bytes.saturating_add(fact.bytes);
        match self.source {
            None => self.source = Some(fact.source),
            Some(existing) if existing != fact.source => self.mixed = true,
            Some(_) => {}
        }
    }

    fn source(&self) -> AcceleratorMemorySource {
        if self.mixed {
            AcceleratorMemorySource::Mixed
        } else {
            self.source.unwrap_or(AcceleratorMemorySource::Unspecified)
        }
    }
}

/// Bounded per-process accelerator attribution collector.
///
/// GPU and NPU rate baselines are generation-scoped by [`ProcessIdentity`];
/// the first sighting seeds the baseline and stays a typed gap.
#[derive(Debug, Default)]
pub struct ProcessAcceleratorAttributionCollector {
    gpu_rates: ProcessGpuEngineRateTracker,
    npu_rates: ProcessGpuEngineRateTracker,
}

impl ProcessAcceleratorAttributionCollector {
    /// Collect one process attribution from a fixture or live proc directory.
    pub fn collect_for_identity(
        &mut self,
        proc_dir: &Path,
        identity: ProcessIdentity,
        now_ms: u64,
        limits: &AcceleratorAttributionLimits,
    ) -> ProcessAcceleratorAttribution {
        let fd_dir = proc_dir.join("fd");
        let entries = match std::fs::read_dir(&fd_dir) {
            Ok(entries) => entries,
            Err(error) => {
                let evidence =
                    DiagnosticEvidenceState::from_device_status(status_from_io_error(&error));
                return ProcessAcceleratorAttribution::unavailable(identity, evidence, now_ms);
            }
        };

        let mut fds: Vec<u32> = entries
            .flatten()
            .filter_map(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .and_then(|name| name.parse::<u32>().ok())
            })
            .collect();
        fds.sort_unstable();
        fds.dedup();
        let mut truncation = AcceleratorAttributionTruncation::default();
        if fds.len() > limits.max_descriptors_per_process {
            truncation.descriptors_truncated = fds.len() - limits.max_descriptors_per_process;
            fds.truncate(limits.max_descriptors_per_process);
        }

        let mut gpu_engines: BTreeMap<String, RawEngineCounters> = BTreeMap::new();
        let mut npu_engines: BTreeMap<String, RawEngineCounters> = BTreeMap::new();
        let mut memory: BTreeMap<AcceleratorMemoryCategory, MemoryAccumulator> = BTreeMap::new();
        let mut saw_npu_descriptor = false;
        let mut gpu_denied = false;
        let mut npu_denied = false;
        let mut gpu_io_error = false;
        let mut npu_io_error = false;
        let mut any_denied = false;
        let mut any_io_error = false;

        for fd in fds {
            let link_path = fd_dir.join(fd.to_string());
            let target = match std::fs::read_link(&link_path) {
                Ok(target) => target.to_string_lossy().into_owned(),
                Err(_) => continue,
            };
            let Some(kind) = classify_accelerator_target(&target) else {
                continue;
            };
            if kind == AcceleratorDescriptorKind::Npu {
                saw_npu_descriptor = true;
            }
            let fdinfo_path = proc_dir.join("fdinfo").join(fd.to_string());
            let (text, truncated_bytes) =
                match read_bounded_fdinfo_text(&fdinfo_path, limits.max_fdinfo_bytes) {
                    Ok(result) => result,
                    Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                        any_denied = true;
                        match kind {
                            AcceleratorDescriptorKind::Gpu => gpu_denied = true,
                            AcceleratorDescriptorKind::Npu => npu_denied = true,
                        }
                        continue;
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        continue;
                    }
                    Err(_) => {
                        any_io_error = true;
                        match kind {
                            AcceleratorDescriptorKind::Gpu => gpu_io_error = true,
                            AcceleratorDescriptorKind::Npu => npu_io_error = true,
                        }
                        continue;
                    }
                };
            if truncated_bytes {
                truncation.fdinfo_bytes_truncated = true;
            }
            let parsed = parse_accelerator_fdinfo(&text, limits.max_fdinfo_lines);
            truncation.fdinfo_lines_truncated = truncation
                .fdinfo_lines_truncated
                .saturating_add(parsed.lines_truncated);
            for (category, fact) in parsed.memory {
                memory.entry(category).or_default().merge(fact);
            }
            match kind {
                AcceleratorDescriptorKind::Gpu => {
                    merge_engine_map(&mut gpu_engines, &parsed.gpu_engines);
                }
                AcceleratorDescriptorKind::Npu => {
                    let source = if parsed.accel_engines.is_empty() {
                        &parsed.gpu_engines
                    } else {
                        &parsed.accel_engines
                    };
                    merge_engine_map(&mut npu_engines, source);
                }
            }
        }

        let gpu_status = if gpu_engines.is_empty() && gpu_denied {
            DeviceStatus::PermissionDenied
        } else if gpu_engines.is_empty() && gpu_io_error {
            DeviceStatus::Stale
        } else {
            DeviceStatus::Healthy
        };
        let raw_gpu = RawGpuEngineSnapshot {
            state: state_for_status(gpu_status, now_ms),
            engines: gpu_engines.into_iter().collect(),
        };
        let gpu_breakdown = self.gpu_rates.observe(identity, now_ms, raw_gpu);

        let npu = if !saw_npu_descriptor {
            ProcessNpuAttribution::unavailable(DiagnosticEvidenceState::Unsupported)
        } else if !npu_engines.is_empty() {
            let raw_npu = RawGpuEngineSnapshot {
                state: DeviceState::healthy(now_ms),
                engines: npu_engines.into_iter().collect(),
            };
            let observed = self.npu_rates.observe(identity, now_ms, raw_npu);
            let entries = observed
                .engines
                .into_iter()
                .map(|engine| {
                    ProcessNpuEngineUsage::new(
                        engine.name,
                        engine.usage_pct,
                        engine.engine_time_ns,
                        engine.engine_cycles,
                    )
                })
                .collect();
            let (attribution, excess) = ProcessNpuAttribution::bounded(entries);
            truncation.npu_engines_truncated =
                truncation.npu_engines_truncated.saturating_add(excess);
            attribution
        } else if npu_denied {
            ProcessNpuAttribution::unavailable(DiagnosticEvidenceState::PermissionDenied)
        } else if npu_io_error {
            ProcessNpuAttribution::unavailable(DiagnosticEvidenceState::ExternalBlocked)
        } else {
            ProcessNpuAttribution::unavailable(DiagnosticEvidenceState::MissingObservation)
        };

        let memory_fact = |category: AcceleratorMemoryCategory| {
            if let Some(accumulator) = memory.get(&category) {
                AcceleratorMemoryFact::observed(
                    category,
                    accumulator.bytes,
                    accumulator.source(),
                    now_ms,
                )
            } else if any_denied {
                AcceleratorMemoryFact::unavailable(
                    category,
                    DiagnosticEvidenceState::PermissionDenied,
                )
            } else if any_io_error {
                AcceleratorMemoryFact::unavailable(
                    category,
                    DiagnosticEvidenceState::ExternalBlocked,
                )
            } else {
                AcceleratorMemoryFact::unavailable(
                    category,
                    DiagnosticEvidenceState::MissingObservation,
                )
            }
        };
        let memory_attribution = AcceleratorMemoryAttribution::new(
            memory_fact(AcceleratorMemoryCategory::Dedicated),
            memory_fact(AcceleratorMemoryCategory::Shared),
            memory_fact(AcceleratorMemoryCategory::System),
            memory_fact(AcceleratorMemoryCategory::Unknown),
        );

        ProcessAcceleratorAttribution::new(
            identity,
            gpu_breakdown,
            npu,
            memory_attribution,
            truncation,
        )
    }

    /// Collect one process while pinning its identity before and after the
    /// bounded procfs read.
    #[cfg(target_os = "linux")]
    pub fn collect_pinned(
        &mut self,
        proc_root: &Path,
        identity: ProcessIdentity,
        now_ms: u64,
        limits: &AcceleratorAttributionLimits,
    ) -> Result<ProcessAcceleratorAttribution, ProviderFailure> {
        let observed = read_process_identity(proc_root, identity.pid)?;
        if observed != identity {
            return Err(ProviderFailure::IdentityChanged);
        }
        let proc_dir = proc_root.join(identity.pid.to_string());
        let value = self.collect_for_identity(&proc_dir, identity, now_ms, limits);
        validate_post_collection_identity(proc_root, identity)?;
        Ok(value)
    }

    /// Collect one process from a proc root (default `/proc` when called by the
    /// live provider).
    #[cfg(target_os = "linux")]
    pub fn collect_from_root(
        &mut self,
        proc_root: &Path,
        pid: u32,
        now_ms: u64,
    ) -> Result<ProcessInsightSnapshot<ProcessAcceleratorAttribution>, ProviderFailure> {
        let identity = read_process_identity(proc_root, pid)?;
        let limits = AcceleratorAttributionLimits::default();
        let value = self.collect_pinned(proc_root, identity, now_ms, &limits)?;
        Ok(ProcessInsightSnapshot { identity, value })
    }
}

/// Bounded bulk collection over every numeric pid directory under `proc_root`.
///
/// Process directories are sorted by pid before the process bound is applied
/// so truncation is deterministic. Identity mismatches and vanished processes
/// are skipped; a permission denial with no readable process yields a typed
/// `PermissionDenied` collection state.
#[cfg(target_os = "linux")]
pub fn collect_accelerator_attribution_from_proc_root(
    collector: &mut ProcessAcceleratorAttributionCollector,
    proc_root: &Path,
    now_ms: u64,
    limits: &AcceleratorAttributionLimits,
) -> AcceleratorAttributionCollection {
    let entries = match std::fs::read_dir(proc_root) {
        Ok(entries) => entries,
        Err(error) => {
            return AcceleratorAttributionCollection::unavailable(
                evidence_state_for_io_error(&error),
                now_ms,
            );
        }
    };
    let mut pids: Vec<u32> = entries
        .flatten()
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
        })
        .collect();
    pids.sort_unstable();
    pids.dedup();
    let truncated = pids.len().saturating_sub(limits.max_processes);
    pids.truncate(limits.max_processes);

    let mut processes = Vec::new();
    let mut saw_denied = false;
    for pid in pids {
        match read_process_identity(proc_root, pid) {
            Ok(identity) => match collector.collect_pinned(proc_root, identity, now_ms, limits) {
                Ok(value) => processes.push(value),
                Err(ProviderFailure::PermissionDenied) => saw_denied = true,
                Err(_) => {}
            },
            Err(ProviderFailure::PermissionDenied) => saw_denied = true,
            Err(_) => {}
        }
    }
    let state = if processes.is_empty() && saw_denied {
        DiagnosticEvidenceState::PermissionDenied
    } else {
        DiagnosticEvidenceState::Observed
    };
    AcceleratorAttributionCollection::new(state, now_ms, processes, truncated)
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_accelerator_attribution_tests.rs"]
mod tests;
