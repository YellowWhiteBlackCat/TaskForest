//! Per-thread breakdown of a process, read from `/proc/<pid>/task`.
//!
//! Each `<tid>` directory under `task/` owns a `stat` file with the same layout
//! as `/proc/<pid>/stat`. Field 2 (comm) may contain spaces and is wrapped in
//! parentheses, so it is parsed by locating the outermost parentheses rather
//! than by splitting on whitespace.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::{
    CpuAffinityList, FailureKind, FutexWaitParameters, ProcessIdentity, ProcessThreadInfo,
    ProcessThreads, ThreadChurn, ThreadLocalStorageSizing, ThreadState, ThreadWaitKind,
    parse_elf_pt_tls, parse_futex_syscall, process_wakeup_frequency,
};

use super::{state_for_status, status_from_io_error};

/// Compatibility divisor used only by the public fixture-oriented collector;
/// the identity-bound provider path uses the live `sysconf(_SC_CLK_TCK)` value.
pub const PROC_CLK_TCK: u64 = 100;

/// The futex(2) syscall number on this target architecture, when known.
/// A missing entry means futex wait parameters stay typed-absent rather than
/// misread from an unrelated syscall number.
#[cfg(target_arch = "x86_64")]
const FUTEX_SYSCALL: Option<u64> = Some(202);
#[cfg(target_arch = "aarch64")]
const FUTEX_SYSCALL: Option<u64> = Some(98);
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
const FUTEX_SYSCALL: Option<u64> = None;

#[derive(Debug, Clone, Copy)]
struct ThreadCounterPoint {
    ticks: u64,
    voluntary_switches: Option<u64>,
    observed_at_ms: u64,
}

#[derive(Debug, Clone, Copy, Default)]
struct ThreadSampleRates {
    cpu_percent: Option<f32>,
    wakeups_per_second: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ThreadRateKey {
    process: ProcessIdentity,
    tid: u32,
}

/// Identity-bound per-thread CPU and wakeup rate state. It is deliberately
/// private to the Linux collector: the shared model receives only the measured
/// options, never procfs paths or a provider-specific baseline map.
#[derive(Debug, Default)]
pub(super) struct ThreadCpuRateTracker {
    baselines: HashMap<ThreadRateKey, ThreadCounterPoint>,
    previous_tids: HashMap<ProcessIdentity, HashSet<u32>>,
}

impl ThreadCpuRateTracker {
    fn activate_process(&mut self, process: ProcessIdentity) {
        self.baselines.retain(|key, _| key.process == process);
        self.previous_tids.retain(|key, _| *key == process);
    }

    fn observe(
        &mut self,
        process: ProcessIdentity,
        tid: u32,
        ticks: u64,
        voluntary_switches: Option<u64>,
        observed_at_ms: u64,
        clock_ticks: &Result<u64, FailureKind>,
    ) -> ThreadSampleRates {
        let Some(ticks_per_second) = clock_ticks
            .as_ref()
            .ok()
            .copied()
            .filter(|value| *value > 0)
        else {
            self.reset_process(process);
            return ThreadSampleRates::default();
        };
        let key = ThreadRateKey { process, tid };
        let previous = self.baselines.insert(
            key,
            ThreadCounterPoint {
                ticks,
                voluntary_switches,
                observed_at_ms,
            },
        );
        let Some(previous) = previous else {
            return ThreadSampleRates::default();
        };
        let Some(elapsed_ms) = observed_at_ms.checked_sub(previous.observed_at_ms) else {
            return ThreadSampleRates::default();
        };
        if elapsed_ms == 0 {
            return ThreadSampleRates::default();
        }
        let cpu_percent = ticks.checked_sub(previous.ticks).and_then(|delta_ticks| {
            let percentage =
                (delta_ticks as f64 * 100_000.0) / (ticks_per_second as f64 * elapsed_ms as f64);
            (percentage.is_finite() && percentage >= 0.0).then_some(percentage as f32)
        });
        let wakeups_per_second = match (previous.voluntary_switches, voluntary_switches) {
            (Some(previous), Some(current)) => {
                current.checked_sub(previous).and_then(|delta_switches| {
                    let rate = delta_switches as f64 * 1000.0 / elapsed_ms as f64;
                    (rate.is_finite() && rate >= 0.0).then_some(rate as f32)
                })
            }
            _ => None,
        };
        ThreadSampleRates {
            cpu_percent,
            wakeups_per_second,
        }
    }

    fn retain(&mut self, process: ProcessIdentity, tids: &HashSet<u32>) {
        self.baselines
            .retain(|key, _| key.process == process && tids.contains(&key.tid));
    }

    fn reset_process(&mut self, process: ProcessIdentity) {
        self.baselines.retain(|key, _| key.process != process);
        self.previous_tids.remove(&process);
    }

    /// Differ the observed thread set against the previous frame for the same
    /// process identity. The first frame stores the baseline but carries no
    /// churn observation; an empty observed set is a race, not a mass exit.
    fn track_churn(
        &mut self,
        process: ProcessIdentity,
        seen: &HashSet<u32>,
    ) -> Option<ThreadChurn> {
        if seen.is_empty() {
            return None;
        }
        let churn = self.previous_tids.get(&process).map(|previous| {
            let spawned = seen.iter().filter(|tid| !previous.contains(tid)).count();
            let exited = previous.iter().filter(|tid| !seen.contains(tid)).count();
            ThreadChurn {
                spawned: spawned as u32,
                exited: exited as u32,
            }
        });
        self.previous_tids.insert(process, seen.clone());
        churn
    }
}

/// Parsed fields from one `/proc/<pid>/task/<tid>/stat` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadStatFields {
    /// Field 2: the executable name, with surrounding parentheses removed.
    pub comm: String,
    /// Field 3: the first character of the scheduler state (e.g. `R`, `S`).
    pub state_char: char,
    /// Field 14: user-mode CPU time in clock ticks.
    pub utime: u64,
    /// Field 15: kernel-mode CPU time in clock ticks.
    pub stime: u64,
    /// Field 19: the thread's nice priority. `None` when the field is absent
    /// or unparseable; never a fabricated default.
    pub nice: Option<i16>,
}

impl ThreadStatFields {
    #[must_use]
    pub fn cpu_ticks_total(&self) -> Option<u64> {
        self.utime.checked_add(self.stime)
    }
}

/// Parse `/proc/<pid>/task/<tid>/stat` (same layout as `/proc/<pid>/stat`).
///
/// Returns `None` for any malformed line (missing parentheses, too few
/// fields, non-numeric CPU counters) so callers never fabricate a thread.
#[must_use]
pub fn parse_thread_stat(text: &str) -> Option<ThreadStatFields> {
    let left_paren = text.find('(')?;
    let right_paren = text.rfind(')')?;
    if right_paren <= left_paren {
        return None;
    }
    let comm = text.get(left_paren + 1..right_paren)?.to_string();
    // After the closing paren, fields are 1-indexed starting at field 3
    // (state). utime/stime are fields 14/15, i.e. tail indices 11/12.
    let tail: Vec<&str> = text.get(right_paren + 1..)?.split_whitespace().collect();
    let state_char = tail.first()?.chars().next()?;
    let utime: u64 = tail.get(11)?.parse().ok()?;
    let stime: u64 = tail.get(12)?.parse().ok()?;
    let nice = tail.get(16).and_then(|value| value.parse::<i16>().ok());
    Some(ThreadStatFields {
        comm,
        state_char,
        utime,
        stime,
        nice,
    })
}

/// Read every thread of `proc_dir` (`/proc/<pid>`) into a typed per-thread
/// facet. Designed to be called from a collector that has already pinned the
/// process start-time token.
pub fn collect_threads_from_proc_dir(proc_dir: &Path, now_ms: u64) -> ProcessThreads {
    collect_threads_from_proc_dir_inner(proc_dir, now_ms, None)
}

/// Collect a process's threads and derive identity-bound CPU percentages from
/// consecutive procfs samples. The first sample intentionally carries
/// `cpu_percent = None`, while cumulative CPU time remains available.
pub(super) fn collect_threads_with_cpu_rate(
    proc_dir: &Path,
    identity: ProcessIdentity,
    now_ms: u64,
    clock_ticks: &Result<u64, FailureKind>,
    rates: &mut ThreadCpuRateTracker,
) -> ProcessThreads {
    collect_threads_from_proc_dir_inner(proc_dir, now_ms, Some((identity, clock_ticks, rates)))
}

fn collect_threads_from_proc_dir_inner<'a>(
    proc_dir: &Path,
    now_ms: u64,
    rate_context: Option<(
        ProcessIdentity,
        &'a Result<u64, FailureKind>,
        &'a mut ThreadCpuRateTracker,
    )>,
) -> ProcessThreads {
    let task_dir = proc_dir.join("task");
    let mut seen_tids = HashSet::new();
    let (identity, clock_ticks, mut rates) = match rate_context {
        Some((identity, clock_ticks, rates)) => (Some(identity), Some(clock_ticks), Some(rates)),
        None => (None, None, None),
    };
    if let (Some(identity), Some(rates)) = (identity, rates.as_deref_mut()) {
        rates.activate_process(identity);
    }
    let entries = match std::fs::read_dir(&task_dir) {
        Ok(entries) => entries,
        Err(error) => {
            if let (Some(identity), Some(rates)) = (identity, rates.as_deref_mut()) {
                rates.reset_process(identity);
            }
            return ProcessThreads {
                state: state_for_status(status_from_io_error(&error), now_ms),
                ..ProcessThreads::default()
            };
        }
    };

    let mut threads = Vec::new();
    let mut wakeup_rates = Vec::new();
    for entry in entries.flatten() {
        let Some(tid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        let stat_path = task_dir.join(tid.to_string()).join("stat");
        let Ok(stat_text) = std::fs::read_to_string(&stat_path) else {
            // Threads can exit between enumeration and stat read; skip them
            // rather than failing the whole facet.
            continue;
        };
        let Some(fields) = parse_thread_stat(&stat_text) else {
            continue;
        };
        let Some(cpu_ticks) = fields.cpu_ticks_total() else {
            continue;
        };
        seen_tids.insert(tid);
        let (voluntary_context_switches, involuntary_context_switches) =
            read_context_switches(&task_dir.join(tid.to_string()).join("status"));
        let sample = match (identity, clock_ticks, rates.as_deref_mut()) {
            (Some(identity), Some(clock_ticks), Some(rates)) => rates.observe(
                identity,
                tid,
                cpu_ticks,
                voluntary_context_switches,
                now_ms,
                clock_ticks,
            ),
            _ => ThreadSampleRates::default(),
        };
        let cpu_percent = sample.cpu_percent;
        if let Some(rate) = sample.wakeups_per_second {
            wakeup_rates.push(rate);
        }
        let cpu_time_secs = match clock_ticks {
            None => Some(cpu_ticks as f64 / PROC_CLK_TCK as f64),
            Some(Ok(ticks_per_second)) if *ticks_per_second > 0 => {
                Some(cpu_ticks as f64 / *ticks_per_second as f64)
            }
            Some(_) => None,
        };
        let wchan = std::fs::read_to_string(task_dir.join(tid.to_string()).join("wchan"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != "0");
        let run_queue_wait_ns =
            read_run_queue_wait_ns(&task_dir.join(tid.to_string()).join("schedstat"));
        let wait_kind = ThreadWaitKind::from_observation(
            ThreadState::from_char(fields.state_char),
            wchan.as_deref(),
            run_queue_wait_ns,
        );
        let cpu_affinity = read_cpu_affinity(&task_dir.join(tid.to_string()).join("status"));
        let futex_wait = read_futex_wait(&task_dir.join(tid.to_string()).join("syscall"));
        threads.push(ProcessThreadInfo {
            tid,
            comm: fields.comm,
            state: ThreadState::from_char(fields.state_char),
            cpu_time_secs,
            cpu_percent,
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

    let churn = match (identity, rates) {
        (Some(identity), Some(rates)) => {
            rates.retain(identity, &seen_tids);
            rates.track_churn(identity, &seen_tids)
        }
        _ => None,
    };

    threads.sort_by_key(|thread| thread.tid);
    let tls = read_static_tls_sizing(proc_dir);
    let active_timers = read_active_timer_count(proc_dir);
    let wakeup_frequency = process_wakeup_frequency(&wakeup_rates, active_timers);

    ProcessThreads {
        // An empty thread list on a live process is still a healthy read: the
        // process genuinely has its single representative thread (or the list
        // raced and will be repopulated on the next sample).
        state: state_for_status(DeviceStatus::Healthy, now_ms),
        threads,
        tls,
        churn,
        wakeup_frequency,
    }
}

/// Read the executable's static TLS block sizing from its ELF `PT_TLS`
/// program header. The `/proc/<pid>/exe` link names the executable (possibly
/// with a ` (deleted)` suffix); a non-ELF, unreadable, or vanished image
/// yields `None` rather than a fabricated sizing.
fn read_static_tls_sizing(proc_dir: &Path) -> Option<ThreadLocalStorageSizing> {
    let exe = std::fs::read_link(proc_dir.join("exe")).ok()?;
    let exe_str = exe.to_string_lossy();
    let path_str = exe_str.strip_suffix(" (deleted)").unwrap_or(&exe_str);
    read_elf_tls_from_path(Path::new(path_str))
}

/// Read the executable's `PT_TLS` sizing from the ELF header and program
/// header table at `path`. Only the header and the bounded program-header
/// table are read; a non-ELF or short image yields `None`.
fn read_elf_tls_from_path(path: &Path) -> Option<ThreadLocalStorageSizing> {
    use std::io::{Read, Seek, SeekFrom};

    let mut file = std::fs::File::open(path).ok()?;
    let mut header = [0u8; 64];
    file.read_exact(&mut header).ok()?;
    if header.get(..4)? != b"\x7fELF" || header[4] != 2 || header[5] != 1 {
        return None;
    }
    let phoff = u64::from_le_bytes(header.get(32..40)?.try_into().ok()?);
    let entry_size = usize::from(u16::from_le_bytes(header.get(54..56)?.try_into().ok()?));
    let entry_count = usize::from(u16::from_le_bytes(header.get(56..58)?.try_into().ok()?));
    if !(56..=1_024).contains(&entry_size) || entry_count == 0 || entry_count > 4_096 {
        return None;
    }
    let table_len = entry_size.checked_mul(entry_count)?;
    file.seek(SeekFrom::Start(phoff)).ok()?;
    let mut table = vec![0u8; table_len];
    file.read_exact(&mut table).ok()?;
    parse_elf_pt_tls(&header, &table)
}

/// Read the scheduler run-queue delay (the second field of schedstat). The
/// value is nanoseconds and is intentionally kept separate from D-state or
/// futex sleep time, which procfs does not expose as a portable counter.
pub(super) fn read_run_queue_wait_ns(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path)
        .ok()?
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<u64>().ok())
}

/// Read the active POSIX timer count from `/proc/<pid>/timers`. Each timer
/// entry begins with an `ID:` line; an empty file is a measured zero and a
/// missing or unreadable file stays `None` rather than fabricating a count.
fn read_active_timer_count(proc_dir: &Path) -> Option<u32> {
    let content = std::fs::read_to_string(proc_dir.join("timers")).ok()?;
    let count = content
        .lines()
        .filter(|line| line.trim_start().starts_with("ID:"))
        .count();
    u32::try_from(count).ok()
}

/// Read the cumulative voluntary/involuntary context-switch counters
/// from a task `status` file. Either counter is `None` when the file
/// or its line is absent or unparseable — never a fabricated zero.
pub(super) fn read_context_switches(path: &Path) -> (Option<u64>, Option<u64>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (None, None);
    };
    let mut voluntary = None;
    let mut involuntary = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("voluntary_ctxt_switches:") {
            voluntary = value.trim().parse::<u64>().ok();
        } else if let Some(value) = line.strip_prefix("nonvoluntary_ctxt_switches:") {
            involuntary = value.trim().parse::<u64>().ok();
        }
    }
    (voluntary, involuntary)
}

/// Read the thread's CPU affinity from its `Cpus_allowed_list` status line.
/// An absent file, line, or malformed list yields `None`; a missing affinity
/// is never rendered as an unrestricted core set.
pub(super) fn read_cpu_affinity(path: &Path) -> Option<CpuAffinityList> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return None;
    };
    text.lines().find_map(|line| {
        let value = line.strip_prefix("Cpus_allowed_list:")?.trim();
        CpuAffinityList::parse(value)
    })
}

/// Read the thread's blocked futex wait parameters from its procfs `syscall`
/// file. A running thread, an unreadable or permission-denied file, a
/// non-futex syscall, or an architecture without a known futex syscall
/// number yields `None`; absent parameters are never fabricated.
pub(super) fn read_futex_wait(path: &Path) -> Option<FutexWaitParameters> {
    let futex_syscall = FUTEX_SYSCALL?;
    let text = std::fs::read_to_string(path).ok()?;
    parse_futex_syscall(&text, futex_syscall)
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_threads_tests.rs"]
mod tests;
