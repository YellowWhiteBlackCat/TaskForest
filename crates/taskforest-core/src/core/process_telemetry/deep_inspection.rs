//! Bounded deep-inspection projection for one process (DIAG-0901).
//!
//! [`ProcessDeepInspection`] is the read-only, on-demand view that combines
//! the per-process facets owned by this module tree (threads, open files/FDs,
//! memory maps/VMA rows, environment) with the additional facts a diagnostic
//! inspector needs: loaded modules, a wait-chain/wchan projection, and an
//! explicitly redacted environment view.
//!
//! Every section carries its own [`DiagnosticEvidenceState`] and truncation
//! count, so a missing observation, a permission refusal, an unsupported
//! platform, an external timeout/block, and a bounded partial result stay
//! distinguishable instead of collapsing into an empty list or a zero. The
//! provider-neutral model never reads procfs or the clock; callers supply the
//! collected timestamp and the [`ProcessInspectionLimits`] that bounded the
//! collection.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;

use super::environment::{MAX_ENVIRONMENT_BYTES, MAX_ENVIRONMENT_ENTRIES, ProcessEnvironment};
use super::memory_maps::{MemoryRegion, ProcessMemoryMaps};
use super::open_files::ProcessOpenFiles;
use super::snapshot::ProcessIdentity;
use super::threads::{
    FutexWaitParameters, ProcessThreadInfo, ProcessThreads, ThreadState, ThreadWaitKind,
};

/// Default thread-row budget for one deep-inspection request.
pub const DEFAULT_DEEP_INSPECTION_MAX_THREADS: usize = 2_048;
/// Hard ceiling on thread rows a provider may request.
pub const MAX_DEEP_INSPECTION_THREADS: usize = 4_096;
/// Default handle/FD-row budget for one deep-inspection request.
pub const DEFAULT_DEEP_INSPECTION_MAX_HANDLES: usize = 2_048;
/// Hard ceiling on handle/FD rows a provider may request.
pub const MAX_DEEP_INSPECTION_HANDLES: usize = 4_096;
/// Default loaded-module row budget for one deep-inspection request.
pub const DEFAULT_DEEP_INSPECTION_MAX_MODULES: usize = 512;
/// Hard ceiling on loaded-module rows a provider may request.
pub const MAX_DEEP_INSPECTION_MODULES: usize = 1_024;
/// Default VMA-row budget for one deep-inspection request.
pub const DEFAULT_DEEP_INSPECTION_MAX_MEMORY_REGIONS: usize = 512;
/// Hard ceiling on VMA rows a provider may request.
pub const MAX_DEEP_INSPECTION_MEMORY_REGIONS: usize = 4_096;
/// Default byte budget for one process maps read.
pub const DEFAULT_DEEP_INSPECTION_MEMORY_MAP_BYTES: usize = 1024 * 1024;
/// Hard ceiling on bytes read for one process maps file.
pub const MAX_DEEP_INSPECTION_MEMORY_MAP_BYTES: usize = 4 * 1024 * 1024;
/// Default wall-clock budget for one deep-inspection collection.
pub const DEFAULT_DEEP_INSPECTION_TIMEOUT_MS: u64 = 2_000;
/// Hard ceiling on the deep-inspection timeout.
pub const MAX_DEEP_INSPECTION_TIMEOUT_MS: u64 = 10_000;

/// Bounds and timeout encoded for one deep-inspection request.
///
/// Providers must clamp the request with [`Self::clamped`] before reading the
/// target so a malformed caller cannot ask for unbounded rows, bytes, or time.
/// A zero timeout is a valid explicit request for an already-expired budget and
/// surfaces as an `ExternalBlocked` section rather than an empty observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessInspectionLimits {
    pub max_threads: usize,
    pub max_handles: usize,
    pub max_modules: usize,
    pub max_memory_regions: usize,
    pub max_environment_entries: usize,
    pub max_environment_bytes: usize,
    pub max_memory_map_bytes: usize,
    pub timeout_ms: u64,
}

impl Default for ProcessInspectionLimits {
    fn default() -> Self {
        Self {
            max_threads: DEFAULT_DEEP_INSPECTION_MAX_THREADS,
            max_handles: DEFAULT_DEEP_INSPECTION_MAX_HANDLES,
            max_modules: DEFAULT_DEEP_INSPECTION_MAX_MODULES,
            max_memory_regions: DEFAULT_DEEP_INSPECTION_MAX_MEMORY_REGIONS,
            max_environment_entries: MAX_ENVIRONMENT_ENTRIES,
            max_environment_bytes: MAX_ENVIRONMENT_BYTES,
            max_memory_map_bytes: DEFAULT_DEEP_INSPECTION_MEMORY_MAP_BYTES,
            timeout_ms: DEFAULT_DEEP_INSPECTION_TIMEOUT_MS,
        }
    }
}

impl ProcessInspectionLimits {
    /// Clamp every field to the hard ceiling owned by core.
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            max_threads: self.max_threads.min(MAX_DEEP_INSPECTION_THREADS),
            max_handles: self.max_handles.min(MAX_DEEP_INSPECTION_HANDLES),
            max_modules: self.max_modules.min(MAX_DEEP_INSPECTION_MODULES),
            max_memory_regions: self
                .max_memory_regions
                .min(MAX_DEEP_INSPECTION_MEMORY_REGIONS),
            max_environment_entries: self.max_environment_entries.min(MAX_ENVIRONMENT_ENTRIES),
            max_environment_bytes: self.max_environment_bytes.min(MAX_ENVIRONMENT_BYTES),
            max_memory_map_bytes: self
                .max_memory_map_bytes
                .min(MAX_DEEP_INSPECTION_MEMORY_MAP_BYTES),
            timeout_ms: self.timeout_ms.min(MAX_DEEP_INSPECTION_TIMEOUT_MS),
        }
    }
}

/// One independently bounded section of a deep inspection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessInspectionSectionKind {
    Threads,
    Handles,
    Modules,
    Environment,
    MemoryMaps,
    WaitChain,
}

impl ProcessInspectionSectionKind {
    /// Every section, in declaration order.
    pub const ALL: [Self; 6] = [
        Self::Threads,
        Self::Handles,
        Self::Modules,
        Self::Environment,
        Self::MemoryMaps,
        Self::WaitChain,
    ];

    /// Stable machine-readable token shared by exports and gates.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Threads => "threads",
            Self::Handles => "handles",
            Self::Modules => "modules",
            Self::Environment => "environment",
            Self::MemoryMaps => "memory_maps",
            Self::WaitChain => "wait_chain",
        }
    }
}

/// One bounded section plus its truthful availability and truncation metadata.
///
/// `state` is authoritative for availability reporting. `truncated_count` is
/// the number of rows/entries the provider omitted because of the request's
/// bounds; zero means the bounded read completed without dropping rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessInspectionSection<T> {
    pub state: DiagnosticEvidenceState,
    pub value: T,
    #[serde(default)]
    pub truncated_count: u64,
}

impl<T> ProcessInspectionSection<T> {
    /// Build one section from an explicit state, value and truncation count.
    #[must_use]
    pub fn new(state: DiagnosticEvidenceState, value: T, truncated_count: u64) -> Self {
        Self {
            state,
            value,
            truncated_count,
        }
    }

    /// Build an observed section with a bounded value.
    #[must_use]
    pub fn observed(value: T, truncated_count: u64) -> Self {
        Self::new(DiagnosticEvidenceState::Observed, value, truncated_count)
    }

    /// Whether the section carries a real observation.
    #[must_use]
    pub fn is_observed(&self) -> bool {
        self.state.is_observed()
    }

    /// Whether the bounded read omitted at least one row.
    #[must_use]
    pub fn is_truncated(&self) -> bool {
        self.truncated_count > 0
    }
}

/// One section that is unavailable or truncated, with its reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessInspectionIssue {
    pub section: ProcessInspectionSectionKind,
    pub state: DiagnosticEvidenceState,
    pub truncated_count: u64,
}

/// Loaded module/DLL row derived from the process image map.
///
/// A module is a file-backed memory mapping that has at least one executable
/// segment; its virtual size is the sum of the mapped segments. The path is
/// preserved verbatim (including a kernel ` (deleted)` suffix). Signature
/// state is optional because most procfs-style providers cannot establish it;
/// `None` means not observed, never "unsigned by assumption".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadedModule {
    pub path: PathBuf,
    pub start: u64,
    pub end: u64,
    pub size_bytes: u64,
    pub mapping_count: u32,
    pub deleted: bool,
    #[serde(default)]
    pub signature: Option<ModuleSignatureState>,
}

/// Signature verification state of one loaded module, when a provider can
/// establish it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleSignatureState {
    Signed,
    Unsigned,
    Invalid,
    Unverified,
}

/// How environment values are exposed to the caller.
///
/// `Redacted` is the default and masks values of sensitive keys. `Revealed`
/// must only be passed after the caller obtained explicit user permission; the
/// pure projection never upgrades itself, and serialized redacted documents
/// contain no sensitive value bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentExposure {
    #[default]
    Redacted,
    Revealed,
}

impl EnvironmentExposure {
    /// Whether sensitive values may be serialized verbatim.
    #[must_use]
    pub const fn reveals_values(self) -> bool {
        matches!(self, Self::Revealed)
    }
}

/// Value of one projected environment variable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentVariableValue {
    /// The value exists but is withheld under the redaction policy.
    Redacted,
    /// The value is exposed verbatim.
    Revealed(String),
}

impl EnvironmentVariableValue {
    /// The revealed value, or `None` when the value is withheld.
    #[must_use]
    pub fn revealed(&self) -> Option<&str> {
        match self {
            Self::Redacted => None,
            Self::Revealed(value) => Some(value.as_str()),
        }
    }
}

/// One environment variable after applying the requested exposure policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessEnvironmentVariable {
    pub key: String,
    pub value: EnvironmentVariableValue,
    /// Whether the key matched the sensitive-key policy.
    pub sensitive: bool,
}

/// Redacted (or explicitly revealed) environment summary for one process.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProcessEnvironmentInspection {
    pub working_directory: Option<PathBuf>,
    #[serde(default)]
    pub exposure: EnvironmentExposure,
    pub entries: Vec<ProcessEnvironmentVariable>,
    /// Count of sensitive entries whose value was withheld.
    #[serde(default)]
    pub redacted_count: u32,
}

/// One waiting thread's wchan/D-state wait-chain entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessWaitChainEntry {
    pub tid: u32,
    pub comm: String,
    pub state: ThreadState,
    /// Whether the thread is in uninterruptible (D) sleep.
    pub d_state: bool,
    /// Kernel wait-channel symbol, when procfs exposed one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wchan: Option<String>,
    /// Typed classification of the wait evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_kind: Option<ThreadWaitKind>,
    /// Scheduler run-queue delay in nanoseconds, kept distinct from sleep time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_queue_wait_ns: Option<u64>,
    /// Observed futex wait parameters, when the provider exposed them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub futex_wait: Option<FutexWaitParameters>,
}

impl ProcessWaitChainEntry {
    /// Whether the thread is in uninterruptible (D) sleep.
    #[must_use]
    pub const fn is_d_state(&self) -> bool {
        self.d_state
    }
}

/// Pure wait-chain projection over the process's thread inventory.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProcessWaitChain {
    /// Waiting threads ordered by ascending tid.
    pub entries: Vec<ProcessWaitChainEntry>,
}

impl ProcessWaitChain {
    /// Project the waiting threads of one thread inventory.
    #[must_use]
    pub fn from_threads(threads: &ProcessThreads) -> Self {
        Self {
            entries: wait_chain_entries(&threads.threads),
        }
    }

    /// Number of observed D-state threads.
    #[must_use]
    pub fn d_state_count(&self) -> u32 {
        count_entries(self.entries.iter().filter(|entry| entry.d_state))
    }

    /// Number of observed lock-shaped waits.
    #[must_use]
    pub fn kernel_lock_count(&self) -> u32 {
        count_entries(
            self.entries
                .iter()
                .filter(|entry| entry.wait_kind == Some(ThreadWaitKind::KernelLock)),
        )
    }

    /// Number of observed scheduler run-queue waits.
    #[must_use]
    pub fn run_queue_count(&self) -> u32 {
        count_entries(
            self.entries
                .iter()
                .filter(|entry| entry.wait_kind == Some(ThreadWaitKind::RunQueue)),
        )
    }
}

fn count_entries<'a>(iter: impl Iterator<Item = &'a ProcessWaitChainEntry>) -> u32 {
    u32::try_from(iter.count()).unwrap_or(u32::MAX)
}

/// Project waiting threads into wait-chain rows ordered by ascending tid.
///
/// A thread is included only when it carries wait evidence (a wait-channel
/// symbol, a typed wait class, a futex wait, or D-state); a running thread
/// without wait evidence is omitted rather than shown as a fabricated wait.
#[must_use]
pub fn wait_chain_entries(threads: &[ProcessThreadInfo]) -> Vec<ProcessWaitChainEntry> {
    let mut entries: Vec<ProcessWaitChainEntry> = threads
        .iter()
        .filter_map(wait_chain_entry_from_thread)
        .collect();
    entries.sort_by_key(|entry| entry.tid);
    entries
}

fn wait_chain_entry_from_thread(thread: &ProcessThreadInfo) -> Option<ProcessWaitChainEntry> {
    let d_state = matches!(thread.state, ThreadState::UninterruptibleSleep);
    let has_evidence = d_state
        || thread.wait_kind.is_some()
        || thread.wchan.is_some()
        || thread.futex_wait.is_some();
    has_evidence.then(|| ProcessWaitChainEntry {
        tid: thread.tid,
        comm: thread.comm.clone(),
        state: thread.state,
        d_state,
        wchan: thread.wchan.clone(),
        wait_kind: thread.wait_kind,
        run_queue_wait_ns: thread.run_queue_wait_ns,
        futex_wait: thread.futex_wait,
    })
}

/// Group file-backed executable memory regions into loaded-module rows.
///
/// Synthetic kernel mappings (`[heap]`, `[vdso]`, anonymous memory), device
/// mappings, and shared-memory objects are not modules. The returned rows are
/// ordered by path and start address; `signature` stays `None` because a maps
/// inventory alone cannot establish signature verification.
#[must_use]
pub fn loaded_modules_from_memory_regions(regions: &[MemoryRegion]) -> Vec<LoadedModule> {
    struct Accum {
        path: PathBuf,
        start: u64,
        end: u64,
        size_bytes: u64,
        mapping_count: u32,
        executable: bool,
    }
    let mut modules: Vec<Accum> = Vec::new();
    for region in regions {
        let Some(pathname) = region.pathname.as_deref() else {
            continue;
        };
        if !is_loadable_module_path(pathname) {
            continue;
        }
        let size = region.size_bytes();
        if let Some(existing) = modules
            .iter_mut()
            .find(|module| module.path.as_path() == Path::new(pathname))
        {
            existing.start = existing.start.min(region.start);
            existing.end = existing.end.max(region.end);
            existing.size_bytes = existing.size_bytes.saturating_add(size);
            existing.mapping_count = existing.mapping_count.saturating_add(1);
            existing.executable |= region.executable;
        } else {
            modules.push(Accum {
                path: PathBuf::from(pathname),
                start: region.start,
                end: region.end,
                size_bytes: size,
                mapping_count: 1,
                executable: region.executable,
            });
        }
    }
    let mut rows: Vec<LoadedModule> = modules
        .into_iter()
        .filter(|module| module.executable)
        .map(|module| {
            let deleted = module.path.to_string_lossy().ends_with(" (deleted)");
            LoadedModule {
                path: module.path,
                start: module.start,
                end: module.end,
                size_bytes: module.size_bytes,
                mapping_count: module.mapping_count,
                deleted,
                signature: None,
            }
        })
        .collect();
    rows.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then(left.start.cmp(&right.start))
    });
    rows
}

fn is_loadable_module_path(path: &str) -> bool {
    path.starts_with('/') && !path.starts_with("/dev/") && !path.starts_with("/memfd:")
}

/// Whether an environment key name matches the sensitive-key policy.
///
/// Matching is deliberately conservative: common credential, token, session,
/// authentication, private-key, and password spellings are masked by default.
#[must_use]
pub fn is_sensitive_environment_key(key: &str) -> bool {
    const MARKERS: [&str; 13] = [
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "PASSPHRASE",
        "CREDENTIAL",
        "API_KEY",
        "APIKEY",
        "ACCESS_KEY",
        "PRIVATE_KEY",
        "AUTH",
        "COOKIE",
        "SESSION",
    ];
    let normalized = key.to_ascii_uppercase();
    if normalized.is_empty() {
        return false;
    }
    if MARKERS.iter().any(|marker| normalized.contains(marker)) {
        return true;
    }
    normalized == "KEY" || normalized.ends_with("_KEY") || normalized.starts_with("KEY_")
}

/// Project a raw environment facet through the redaction policy.
///
/// Under [`EnvironmentExposure::Redacted`] only sensitive keys are withheld
/// and counted in [`ProcessEnvironmentInspection::redacted_count`]; other
/// values stay visible. Under [`EnvironmentExposure::Revealed`] every value is
/// retained and `redacted_count` is zero. The projection is pure and never
/// changes the exposure on its own.
#[must_use]
pub fn project_environment_inspection(
    environment: &ProcessEnvironment,
    exposure: EnvironmentExposure,
) -> ProcessEnvironmentInspection {
    let mut entries = Vec::with_capacity(environment.entries.len());
    let mut redacted_count = 0_u32;
    for entry in &environment.entries {
        let sensitive = is_sensitive_environment_key(&entry.key);
        let value = if sensitive && !exposure.reveals_values() {
            redacted_count = redacted_count.saturating_add(1);
            EnvironmentVariableValue::Redacted
        } else {
            EnvironmentVariableValue::Revealed(entry.value.clone())
        };
        entries.push(ProcessEnvironmentVariable {
            key: entry.key.clone(),
            value,
            sensitive,
        });
    }
    ProcessEnvironmentInspection {
        working_directory: environment.working_directory.clone(),
        exposure,
        entries,
        redacted_count,
    }
}

/// The five independently collected sections prior to wait-chain projection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessDeepInspectionSections {
    pub threads: ProcessInspectionSection<ProcessThreads>,
    pub handles: ProcessInspectionSection<ProcessOpenFiles>,
    pub modules: ProcessInspectionSection<Vec<LoadedModule>>,
    pub environment: ProcessInspectionSection<ProcessEnvironmentInspection>,
    pub memory_maps: ProcessInspectionSection<ProcessMemoryMaps>,
}

/// Complete bounded deep-inspection projection for one process identity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessDeepInspection {
    pub identity: ProcessIdentity,
    pub collected_at_ms: u64,
    pub limits: ProcessInspectionLimits,
    pub threads: ProcessInspectionSection<ProcessThreads>,
    /// Handle/FD rows, reusing the shared open-files facet row shape.
    pub handles: ProcessInspectionSection<ProcessOpenFiles>,
    pub modules: ProcessInspectionSection<Vec<LoadedModule>>,
    pub environment: ProcessInspectionSection<ProcessEnvironmentInspection>,
    /// VMA rows, reusing the shared memory-maps facet.
    pub memory_maps: ProcessInspectionSection<ProcessMemoryMaps>,
    pub wait_chain: ProcessInspectionSection<ProcessWaitChain>,
}

impl ProcessDeepInspection {
    /// Assemble the projection, deriving the wait chain from the thread section.
    ///
    /// The wait chain always mirrors the thread section's availability state and
    /// truncation bound; an unavailable thread read cannot produce an observed
    /// empty wait chain.
    #[must_use]
    pub fn new(
        identity: ProcessIdentity,
        collected_at_ms: u64,
        limits: ProcessInspectionLimits,
        sections: ProcessDeepInspectionSections,
    ) -> Self {
        let wait_chain = if sections.threads.state.is_observed() {
            ProcessInspectionSection {
                state: sections.threads.state,
                value: ProcessWaitChain::from_threads(&sections.threads.value),
                truncated_count: sections.threads.truncated_count,
            }
        } else {
            ProcessInspectionSection {
                state: sections.threads.state,
                value: ProcessWaitChain::default(),
                truncated_count: sections.threads.truncated_count,
            }
        };
        Self {
            identity,
            collected_at_ms,
            limits,
            threads: sections.threads,
            handles: sections.handles,
            modules: sections.modules,
            environment: sections.environment,
            memory_maps: sections.memory_maps,
            wait_chain,
        }
    }

    /// Sections that are unavailable or truncated, each with its reason.
    #[must_use]
    pub fn issues(&self) -> Vec<ProcessInspectionIssue> {
        let mut issues = Vec::new();
        let mut push = |section: ProcessInspectionSectionKind,
                        state: DiagnosticEvidenceState,
                        truncated_count: u64| {
            if !state.is_observed() || truncated_count > 0 {
                issues.push(ProcessInspectionIssue {
                    section,
                    state,
                    truncated_count,
                });
            }
        };
        push(
            ProcessInspectionSectionKind::Threads,
            self.threads.state,
            self.threads.truncated_count,
        );
        push(
            ProcessInspectionSectionKind::Handles,
            self.handles.state,
            self.handles.truncated_count,
        );
        push(
            ProcessInspectionSectionKind::Modules,
            self.modules.state,
            self.modules.truncated_count,
        );
        push(
            ProcessInspectionSectionKind::Environment,
            self.environment.state,
            self.environment.truncated_count,
        );
        push(
            ProcessInspectionSectionKind::MemoryMaps,
            self.memory_maps.state,
            self.memory_maps.truncated_count,
        );
        push(
            ProcessInspectionSectionKind::WaitChain,
            self.wait_chain.state,
            self.wait_chain.truncated_count,
        );
        issues
    }

    /// Whether any section is unavailable or bounded (truncated).
    #[must_use]
    pub fn is_partial(&self) -> bool {
        !self.issues().is_empty()
    }

    /// Whether any section omitted rows because of the request bounds.
    #[must_use]
    pub fn is_truncated(&self) -> bool {
        self.threads.is_truncated()
            || self.handles.is_truncated()
            || self.modules.is_truncated()
            || self.environment.is_truncated()
            || self.memory_maps.is_truncated()
            || self.wait_chain.is_truncated()
    }

    /// The availability state of one section.
    #[must_use]
    pub fn section_state(&self, section: ProcessInspectionSectionKind) -> DiagnosticEvidenceState {
        match section {
            ProcessInspectionSectionKind::Threads => self.threads.state,
            ProcessInspectionSectionKind::Handles => self.handles.state,
            ProcessInspectionSectionKind::Modules => self.modules.state,
            ProcessInspectionSectionKind::Environment => self.environment.state,
            ProcessInspectionSectionKind::MemoryMaps => self.memory_maps.state,
            ProcessInspectionSectionKind::WaitChain => self.wait_chain.state,
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_deep_inspection_tests.rs"]
mod tests;
