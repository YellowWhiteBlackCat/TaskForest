//! Bounded `/proc` provider and pure parsers for process deep inspection.
//!
//! This module implements the Linux side of DIAG-0901: one on-demand,
//! read-only collection of threads/wchan/D-state, handles/FDs, loaded modules
//! derived from the maps inventory, a redacted environment summary, VMA rows,
//! and the wait-chain projection. Every section is bounded by
//! [`ProcessInspectionLimits`] (rows, bytes and wall-clock timeout) and reports
//! its own [`DiagnosticEvidenceState`] plus truncation count; failures are
//! never folded into an empty "healthy" section.
//!
//! The pure parsers are separated from filesystem reads so fixture tests can
//! exercise malformed lines, truncation, redaction, and state folding without
//! consulting the live host.

use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use taskforest_contract::ProviderFailure;
#[cfg(target_os = "linux")]
use taskforest_core::ProcessInsightSnapshot;
use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::{
    EnvironmentExposure, LoadedModule, MAX_ENVIRONMENT_ENTRIES, MemoryRegion, OpenFileEntry,
    OpenFileKind, ProcessDeepInspection, ProcessDeepInspectionSections, ProcessEnvironment,
    ProcessEnvironmentEntry, ProcessEnvironmentInspection, ProcessIdentity,
    ProcessInspectionLimits, ProcessInspectionSection, ProcessMemoryMaps, ProcessOpenFiles,
    ProcessThreadInfo, ProcessThreads, ThreadState, ThreadWaitKind,
    loaded_modules_from_memory_regions, project_environment_inspection,
};

#[cfg(target_os = "linux")]
use super::facets::{read_process_identity, validate_post_collection_identity};
use super::memory_maps::parse_memory_region_line;
use super::open_files::classify_open_file_target;
use super::threads::{
    PROC_CLK_TCK, parse_thread_stat, read_context_switches, read_cpu_affinity, read_futex_wait,
    read_run_queue_wait_ns,
};
use super::{state_for_status, status_from_io_error};

/// Fold a procfs `io::Error` into the shared diagnostic-evidence vocabulary.
///
/// Permission denials, vanished targets, explicit platform unsupported
/// errors, and external/timeout failures stay distinct; any other provider
/// fault folds to `ExternalBlocked` rather than masquerading as missing data.
#[must_use]
pub fn diagnostic_state_for_io_error(error: &io::Error) -> DiagnosticEvidenceState {
    match error.kind() {
        io::ErrorKind::PermissionDenied => DiagnosticEvidenceState::PermissionDenied,
        io::ErrorKind::NotFound => DiagnosticEvidenceState::MissingObservation,
        io::ErrorKind::Unsupported => DiagnosticEvidenceState::Unsupported,
        _ => DiagnosticEvidenceState::ExternalBlocked,
    }
}

/// Parse a `/proc/<pid>/task/<tid>/wchan` value.
///
/// `0`, empty, and whitespace-only values mean "no kernel wait channel" and
/// yield `None` rather than a fabricated symbol.
#[must_use]
pub fn parse_thread_wchan(text: &str) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty() && trimmed != "0").then(|| trimmed.to_owned())
}

/// Parse the scheduler run-queue delay (second `schedstat` field) in
/// nanoseconds. A missing or malformed field yields `None`.
#[must_use]
pub fn parse_schedstat_run_queue_ns(text: &str) -> Option<u64> {
    text.split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<u64>().ok())
}

/// Wait-relevant fields parsed from one task's `stat`, `wchan`, and `schedstat`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedThreadWait {
    pub comm: String,
    pub state: ThreadState,
    pub wchan: Option<String>,
    pub run_queue_wait_ns: Option<u64>,
    pub wait_kind: Option<ThreadWaitKind>,
}

/// Parse one thread's wait evidence from fixture text.
#[must_use]
pub fn parse_thread_wait_sample(
    stat_text: &str,
    wchan_text: Option<&str>,
    schedstat_text: Option<&str>,
) -> Option<ParsedThreadWait> {
    let fields = parse_thread_stat(stat_text)?;
    let state = ThreadState::from_char(fields.state_char);
    let wchan = wchan_text.and_then(parse_thread_wchan);
    let run_queue_wait_ns = schedstat_text.and_then(parse_schedstat_run_queue_ns);
    let wait_kind = ThreadWaitKind::from_observation(state, wchan.as_deref(), run_queue_wait_ns);
    Some(ParsedThreadWait {
        comm: fields.comm,
        state,
        wchan,
        run_queue_wait_ns,
        wait_kind,
    })
}

/// Parse a bounded NUL-separated environ blob into ordered key/value entries.
///
/// Entries without `=` and empty keys are skipped. When the byte cap clipped
/// the blob, a partial final entry counts as truncated; even a clean boundary
/// clip records at least one omitted entry so a byte-budget hit is never
/// reported as complete. Entries beyond `max_entries` are counted, not kept.
#[must_use]
pub fn parse_environment_entries(
    bytes: &[u8],
    hit_byte_cap: bool,
    max_entries: usize,
) -> (Vec<ProcessEnvironmentEntry>, u32) {
    let max_entries = max_entries.min(MAX_ENVIRONMENT_ENTRIES);
    let mut entries = Vec::new();
    let mut truncated = 0_u32;
    let mut tail_is_partial = hit_byte_cap && !bytes.ends_with(&[0]);
    for raw in bytes.split(|byte| *byte == 0) {
        if raw.is_empty() {
            continue;
        }
        if tail_is_partial {
            tail_is_partial = false;
            truncated = truncated.saturating_add(1);
            continue;
        }
        let Some(separator) = raw.iter().position(|byte| *byte == b'=') else {
            continue;
        };
        let key = String::from_utf8_lossy(&raw[..separator]).into_owned();
        if key.is_empty() {
            continue;
        }
        if entries.len() >= max_entries {
            truncated = truncated.saturating_add(1);
            continue;
        }
        let value = String::from_utf8_lossy(&raw[separator + 1..]).into_owned();
        entries.push(ProcessEnvironmentEntry { key, value });
    }
    if hit_byte_cap && truncated == 0 {
        truncated = 1;
    }
    (entries, truncated)
}

/// Build one typed open-file row from a descriptor number and optional
/// readlink target. A missing target stays an explicit unreadable row rather
/// than disappearing.
#[must_use]
pub fn open_file_entry_from_target(fd: u32, target: Option<&str>) -> OpenFileEntry {
    match target {
        Some(target) => OpenFileEntry {
            fd,
            kind: classify_open_file_target(target),
            target: Some(target.to_owned()),
            deleted: target.ends_with(" (deleted)"),
            seals: None,
        },
        None => OpenFileEntry {
            fd,
            kind: OpenFileKind::Other,
            target: None,
            deleted: false,
            seals: None,
        },
    }
}

/// Parse `/proc/<pid>/maps` text into at most `max_regions` VMA rows and the
/// count of valid rows omitted beyond the bound. Malformed lines are skipped,
/// matching the live kernel-row contract.
#[must_use]
pub fn parse_deep_memory_maps(text: &str, max_regions: usize) -> (Vec<MemoryRegion>, u64) {
    let mut regions = Vec::new();
    let mut truncated = 0_u64;
    for line in text.lines() {
        let Some(region) = parse_memory_region_line(line) else {
            continue;
        };
        if regions.len() < max_regions {
            regions.push(region);
        } else {
            truncated = truncated.saturating_add(1);
        }
    }
    (regions, truncated)
}

struct InspectionDeadline {
    start: Instant,
    timeout_ms: u64,
}

impl InspectionDeadline {
    fn new(timeout_ms: u64) -> Self {
        Self {
            start: Instant::now(),
            timeout_ms,
        }
    }

    fn is_expired(&self) -> bool {
        self.start.elapsed() >= Duration::from_millis(self.timeout_ms)
    }
}

/// Read a file up to `max_bytes`, reporting whether more bytes existed.
fn read_bounded(path: &Path, max_bytes: usize) -> io::Result<(Vec<u8>, bool)> {
    let mut file = fs::File::open(path)?;
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 8_192];
    loop {
        let remaining = max_bytes.saturating_sub(buffer.len());
        let limit = remaining.saturating_add(1).min(chunk.len());
        let read = file.read(&mut chunk[..limit])?;
        if read == 0 {
            break;
        }
        if buffer.len().saturating_add(read) > max_bytes {
            let take = max_bytes.saturating_sub(buffer.len());
            buffer.extend_from_slice(&chunk[..take]);
            return Ok((buffer, true));
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    Ok((buffer, false))
}

fn failed_device_state(error: &io::Error, now_ms: u64) -> taskforest_core::DeviceState {
    state_for_status(status_from_io_error(error), now_ms)
}

fn collect_threads_bounded(
    proc_dir: &Path,
    now_ms: u64,
    max_threads: usize,
) -> (ProcessThreads, u64) {
    let task_dir = proc_dir.join("task");
    let entries = match fs::read_dir(&task_dir) {
        Ok(entries) => entries,
        Err(error) => {
            return (
                ProcessThreads {
                    state: failed_device_state(&error, now_ms),
                    ..ProcessThreads::default()
                },
                0,
            );
        }
    };
    let mut tids: Vec<u32> = entries
        .flatten()
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
        })
        .collect();
    tids.sort_unstable();
    tids.dedup();
    let total = tids.len();
    let keep = total.min(max_threads);
    let mut threads = Vec::with_capacity(keep);
    for &tid in tids.iter().take(keep) {
        let tid_dir = task_dir.join(tid.to_string());
        let Ok(stat_text) = fs::read_to_string(tid_dir.join("stat")) else {
            continue;
        };
        let Some(fields) = parse_thread_stat(&stat_text) else {
            continue;
        };
        let Some(cpu_ticks) = fields.cpu_ticks_total() else {
            continue;
        };
        let state = ThreadState::from_char(fields.state_char);
        let wchan = fs::read_to_string(tid_dir.join("wchan"))
            .ok()
            .and_then(|text| parse_thread_wchan(&text));
        let run_queue_wait_ns = read_run_queue_wait_ns(&tid_dir.join("schedstat"));
        let wait_kind =
            ThreadWaitKind::from_observation(state, wchan.as_deref(), run_queue_wait_ns);
        let status_path = tid_dir.join("status");
        let (voluntary_context_switches, involuntary_context_switches) =
            read_context_switches(&status_path);
        let cpu_affinity = read_cpu_affinity(&status_path);
        let futex_wait = read_futex_wait(&tid_dir.join("syscall"));
        threads.push(ProcessThreadInfo {
            tid,
            comm: fields.comm,
            state,
            cpu_time_secs: Some(cpu_ticks as f64 / PROC_CLK_TCK as f64),
            cpu_percent: None,
            wchan,
            run_queue_wait_ns,
            wait_kind,
            voluntary_context_switches,
            involuntary_context_switches,
            nice: fields.nice,
            cpu_affinity,
            futex_wait,
        });
    }
    let truncated = total.saturating_sub(keep) as u64;
    (
        ProcessThreads {
            state: state_for_status(DeviceStatus::Healthy, now_ms),
            threads,
            tls: None,
            churn: None,
            wakeup_frequency: None,
        },
        truncated,
    )
}

fn collect_handles_bounded(
    proc_dir: &Path,
    now_ms: u64,
    max_handles: usize,
) -> (ProcessOpenFiles, u64) {
    let fd_dir = proc_dir.join("fd");
    let entries = match fs::read_dir(&fd_dir) {
        Ok(entries) => entries,
        Err(error) => {
            return (
                ProcessOpenFiles {
                    state: failed_device_state(&error, now_ms),
                    ..ProcessOpenFiles::default()
                },
                0,
            );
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
    let total = fds.len();
    let keep = total.min(max_handles);
    let mut found = Vec::with_capacity(keep);
    let mut unreadable_count = 0_u32;
    for &fd in fds.iter().take(keep) {
        let target = fs::read_link(fd_dir.join(fd.to_string()))
            .ok()
            .map(|path| path.to_string_lossy().into_owned());
        if target.is_none() {
            unreadable_count = unreadable_count.saturating_add(1);
        }
        found.push(open_file_entry_from_target(fd, target.as_deref()));
    }
    (
        ProcessOpenFiles {
            state: state_for_status(DeviceStatus::Healthy, now_ms),
            entries: found,
            unreadable_count,
            notifiers: Vec::new(),
            epoll_subscriptions: Vec::new(),
            pipe_peer_links: Vec::new(),
            uds_peer_links: Vec::new(),
        },
        total.saturating_sub(keep) as u64,
    )
}

fn collect_environment_bounded(
    proc_dir: &Path,
    now_ms: u64,
    max_bytes: usize,
    max_entries: usize,
) -> ProcessEnvironment {
    let working_directory = fs::read_link(proc_dir.join("cwd")).ok();
    match read_bounded(&proc_dir.join("environ"), max_bytes) {
        Ok((bytes, hit_cap)) => {
            let (entries, truncated_count) =
                parse_environment_entries(&bytes, hit_cap, max_entries);
            ProcessEnvironment {
                state: state_for_status(DeviceStatus::Healthy, now_ms),
                working_directory,
                entries,
                truncated_count,
            }
        }
        Err(error) => ProcessEnvironment {
            state: failed_device_state(&error, now_ms),
            working_directory,
            entries: Vec::new(),
            truncated_count: 0,
        },
    }
}

fn collect_maps_and_modules(
    proc_dir: &Path,
    now_ms: u64,
    limits: &ProcessInspectionLimits,
) -> (
    ProcessInspectionSection<ProcessMemoryMaps>,
    ProcessInspectionSection<Vec<LoadedModule>>,
) {
    match read_bounded(&proc_dir.join("maps"), limits.max_memory_map_bytes) {
        Ok((bytes, hit_cap)) => {
            let text = String::from_utf8_lossy(&bytes);
            let (regions, mut map_truncated) =
                parse_deep_memory_maps(&text, limits.max_memory_regions);
            if hit_cap {
                map_truncated = map_truncated.saturating_add(1);
            }
            let mut modules = loaded_modules_from_memory_regions(&regions);
            let total_modules = modules.len();
            let omitted_modules = total_modules.saturating_sub(limits.max_modules) as u64;
            if total_modules > limits.max_modules {
                modules.truncate(limits.max_modules);
            }
            let module_truncated = omitted_modules.saturating_add(map_truncated);
            let state = DiagnosticEvidenceState::Observed;
            let maps = ProcessMemoryMaps {
                state: state_for_status(DeviceStatus::Healthy, now_ms),
                regions,
                truncated_count: map_truncated,
                rollup: None,
                string_probe: None,
            };
            (
                ProcessInspectionSection::new(state, maps, map_truncated),
                ProcessInspectionSection::new(state, modules, module_truncated),
            )
        }
        Err(error) => {
            let state = diagnostic_state_for_io_error(&error);
            let maps = ProcessMemoryMaps {
                state: failed_device_state(&error, now_ms),
                ..ProcessMemoryMaps::default()
            };
            (
                ProcessInspectionSection::new(state, maps, 0),
                ProcessInspectionSection::new(state, Vec::new(), 0),
            )
        }
    }
}

/// Collect one bounded deep inspection from a procfs process directory.
///
/// `limits` is clamped to core's hard ceilings before any read. A zero or
/// exhausted timeout marks the remaining sections `ExternalBlocked`; missing
/// and permission-denied files map to `MissingObservation`/`PermissionDenied`.
#[must_use]
pub fn collect_deep_inspection_from_proc_dir(
    proc_dir: &Path,
    identity: ProcessIdentity,
    now_ms: u64,
    limits: ProcessInspectionLimits,
    exposure: EnvironmentExposure,
) -> ProcessDeepInspection {
    let limits = limits.clamped();
    let deadline = InspectionDeadline::new(limits.timeout_ms);

    let threads = if deadline.is_expired() {
        ProcessInspectionSection::new(
            DiagnosticEvidenceState::ExternalBlocked,
            ProcessThreads {
                state: state_for_status(DeviceStatus::Stale, now_ms),
                ..ProcessThreads::default()
            },
            0,
        )
    } else {
        let (value, truncated) = collect_threads_bounded(proc_dir, now_ms, limits.max_threads);
        let state = DiagnosticEvidenceState::from_device_state(value.state);
        ProcessInspectionSection::new(state, value, truncated)
    };

    let handles = if deadline.is_expired() {
        ProcessInspectionSection::new(
            DiagnosticEvidenceState::ExternalBlocked,
            ProcessOpenFiles {
                state: state_for_status(DeviceStatus::Stale, now_ms),
                ..ProcessOpenFiles::default()
            },
            0,
        )
    } else {
        let (value, truncated) = collect_handles_bounded(proc_dir, now_ms, limits.max_handles);
        let state = DiagnosticEvidenceState::from_device_state(value.state);
        ProcessInspectionSection::new(state, value, truncated)
    };

    let (memory_maps, modules) = if deadline.is_expired() {
        (
            ProcessInspectionSection::new(
                DiagnosticEvidenceState::ExternalBlocked,
                ProcessMemoryMaps {
                    state: state_for_status(DeviceStatus::Stale, now_ms),
                    ..ProcessMemoryMaps::default()
                },
                0,
            ),
            ProcessInspectionSection::new(DiagnosticEvidenceState::ExternalBlocked, Vec::new(), 0),
        )
    } else {
        collect_maps_and_modules(proc_dir, now_ms, &limits)
    };

    let environment = if deadline.is_expired() {
        ProcessInspectionSection::new(
            DiagnosticEvidenceState::ExternalBlocked,
            ProcessEnvironmentInspection {
                exposure,
                ..ProcessEnvironmentInspection::default()
            },
            0,
        )
    } else {
        let raw = collect_environment_bounded(
            proc_dir,
            now_ms,
            limits.max_environment_bytes,
            limits.max_environment_entries,
        );
        let state = DiagnosticEvidenceState::from_device_state(raw.state);
        let truncated = u64::from(raw.truncated_count);
        let value = project_environment_inspection(&raw, exposure);
        ProcessInspectionSection::new(state, value, truncated)
    };

    ProcessDeepInspection::new(
        identity,
        now_ms,
        limits,
        ProcessDeepInspectionSections {
            threads,
            handles,
            modules,
            environment,
            memory_maps,
        },
    )
}

/// Stateful seam for identity-pinned deep inspection (one request at a time).
#[derive(Debug, Default)]
pub struct ProcessDeepInspectionCollector;

impl ProcessDeepInspectionCollector {
    #[cfg(target_os = "linux")]
    pub fn collect(
        &mut self,
        pid: u32,
        now_ms: u64,
        limits: ProcessInspectionLimits,
        exposure: EnvironmentExposure,
    ) -> Result<ProcessInsightSnapshot<ProcessDeepInspection>, ProviderFailure> {
        self.collect_from_root(Path::new("/proc"), pid, now_ms, limits, exposure)
    }

    #[cfg(target_os = "linux")]
    pub fn collect_from_root(
        &mut self,
        proc_root: &Path,
        pid: u32,
        now_ms: u64,
        limits: ProcessInspectionLimits,
        exposure: EnvironmentExposure,
    ) -> Result<ProcessInsightSnapshot<ProcessDeepInspection>, ProviderFailure> {
        let identity = read_process_identity(proc_root, pid)?;
        let value = collect_deep_inspection_from_proc_dir(
            &proc_root.join(pid.to_string()),
            identity,
            now_ms,
            limits,
            exposure,
        );
        validate_post_collection_identity(proc_root, identity)?;
        Ok(ProcessInsightSnapshot { identity, value })
    }
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_deep_inspection_tests.rs"]
mod tests;
