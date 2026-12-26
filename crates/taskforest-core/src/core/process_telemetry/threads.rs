//! Per-thread breakdown of a process as a typed insight facet.

use serde::{Deserialize, Serialize};

use crate::core::device_state::DeviceState;

/// Kernel scheduler state of a single thread, parsed from field 3 of
/// `/proc/<pid>/task/<tid>/stat`.
///
/// Only the widely-deployed Linux task-state characters are enumerated;
/// unrecognized characters map to [`ThreadState::Other`] so display never
/// fabricates a state procfs did not report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadState {
    /// `R` — runnable (on or awaiting a CPU).
    Running,
    /// `S` — interruptible sleep.
    Sleep,
    /// `D` — uninterruptible disk sleep.
    UninterruptibleSleep,
    /// `T` — stopped by a job-control signal.
    Stopped,
    /// `t` — stopped by the tracer (debugger).
    Traced,
    /// `Z` — zombie.
    Zombie,
    /// `P` — paging (rare on modern kernels).
    Paging,
    /// `X` — dead.
    Dead,
    /// `I` — idle kernel thread.
    Idle,
    /// Any unrecognized state character.
    Other,
}

impl ThreadState {
    /// Parse the single-character state field (`/proc/<pid>/task/<tid>/stat`
    /// field 3) into a typed value. Unknown characters map to [`Self::Other`].
    #[must_use]
    pub fn from_char(character: char) -> Self {
        match character {
            'R' => Self::Running,
            'S' => Self::Sleep,
            'D' => Self::UninterruptibleSleep,
            'T' => Self::Stopped,
            't' => Self::Traced,
            'Z' => Self::Zombie,
            'P' => Self::Paging,
            'X' => Self::Dead,
            'I' => Self::Idle,
            _ => Self::Other,
        }
    }

    /// Canonical short label for display, mirroring `ps`/`htop` letters.
    #[must_use]
    pub const fn as_short_label(self) -> &'static str {
        match self {
            Self::Running => "R",
            Self::Sleep => "S",
            Self::UninterruptibleSleep => "D",
            Self::Stopped => "T",
            Self::Traced => "t",
            Self::Zombie => "Z",
            Self::Paging => "P",
            Self::Dead => "X",
            Self::Idle => "I",
            Self::Other => "?",
        }
    }
}

/// Best-effort classification of the kernel wait observed for a thread.
///
/// Linux exposes a wait-channel symbol and scheduler run-queue delay, but it
/// does not expose a portable "time blocked on this futex" counter through
/// the unprivileged procfs API. Keeping the class and measured run-queue
/// duration separate prevents a scheduler wait from being misreported as a
/// futex duration while still making D-state and lock-shaped wait channels
/// visible to all frontends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadWaitKind {
    /// The wait channel names a futex/semaphore/mutex-style kernel lock.
    KernelLock,
    /// The thread is in uninterruptible sleep, commonly waiting for I/O.
    UninterruptibleIo,
    /// The scheduler reported non-zero time waiting on a run queue.
    RunQueue,
    /// A provider supplied a wait channel that cannot be classified further.
    Other,
}

impl ThreadWaitKind {
    /// Infer a display class from the scheduler state, wait channel and
    /// measured run-queue delay. `None` means there is no wait evidence.
    #[must_use]
    pub fn from_observation(
        state: ThreadState,
        wchan: Option<&str>,
        run_queue_wait_ns: Option<u64>,
    ) -> Option<Self> {
        if matches!(state, ThreadState::UninterruptibleSleep) {
            return Some(Self::UninterruptibleIo);
        }
        if wchan.is_some_and(is_kernel_lock_wait_channel) {
            return Some(Self::KernelLock);
        }
        if run_queue_wait_ns.is_some_and(|wait| wait > 0) {
            return Some(Self::RunQueue);
        }
        wchan
            .filter(|value| !value.is_empty() && *value != "0")
            .map(|_| Self::Other)
    }

    /// Stable compact label for terminal and dense desktop readouts.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::KernelLock => "lock",
            Self::UninterruptibleIo => "io",
            Self::RunQueue => "runq",
            Self::Other => "wait",
        }
    }
}

fn is_kernel_lock_wait_channel(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    ["futex", "mutex", "semaphore", "sem_wait", "rwsem", "lock"]
        .iter()
        .any(|needle| value.contains(needle))
}

/// One thread's CPU affinity as the kernel's `Cpus_allowed_list` range list.
///
/// The kernel spells the allowed core set as a comma-separated union of
/// singles and inclusive ranges (`0-15`, `1`, `0,2,4-5`); parsing it into a
/// sorted core tuple keeps the fact typed and lets callers render it back
/// compactly. A malformed list yields no affinity rather than a guess.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CpuAffinityList {
    /// The allowed logical core ids, ascending.
    pub cores: Vec<u32>,
}

impl CpuAffinityList {
    /// Parse a `Cpus_allowed_list` value into a sorted, deduplicated core
    /// set. Empty or malformed input yields `None`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut cores: Vec<u32> = Vec::new();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        for token in trimmed.split(',') {
            let token = token.trim();
            let (first, last) = match token.split_once('-') {
                Some((start, end)) => {
                    let start: u32 = start.trim().parse().ok()?;
                    let end: u32 = end.trim().parse().ok()?;
                    // A malformed reversed range or an absurd span is rejected
                    // rather than expanded into an unbounded core set.
                    if end < start || end.saturating_sub(start) > 4_095 {
                        return None;
                    }
                    (start, end)
                }
                None => {
                    let value: u32 = token.parse().ok()?;
                    (value, value)
                }
            };
            cores.extend(first..=last);
        }
        cores.sort_unstable();
        cores.dedup();
        Some(Self { cores })
    }

    /// Render the core set back as the kernel's range-list spelling, with
    /// consecutive cores collapsed into inclusive ranges.
    #[must_use]
    pub fn range_text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        let mut iter = self.cores.iter().copied();
        let Some(mut first) = iter.next() else {
            return String::new();
        };
        let mut last = first;
        for core in iter {
            if core == last.saturating_add(1) {
                last = core;
            } else {
                parts.push(format_range(first, last));
                first = core;
                last = core;
            }
        }
        parts.push(format_range(first, last));
        parts.join(",")
    }
}

fn format_range(first: u32, last: u32) -> String {
    if first == last {
        first.to_string()
    } else {
        format!("{first}-{last}")
    }
}

/// The `futex(2)` wait parameters observed for one blocked thread from
/// `/proc/<pid>/task/<tid>/syscall`, carried verbatim from the kernel.
///
/// The kernel exposes the currently-blocked syscall's arguments for a
/// same-user process; a thread whose syscall line is absent, running, or not
/// a futex wait carries no parameters rather than a fabricated default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FutexWaitParameters {
    /// The futex word address (`uaddr`, syscall argument 0).
    pub uaddr: u64,
    /// The futex operation flags (`op`, syscall argument 1).
    pub op: u32,
    /// The expected futex word value (`val`, syscall argument 2).
    pub value: u64,
}

/// `FUTEX_WAIT` operation value (masking off private/clock flags).
const FUTEX_WAIT_OP: u32 = 0;
/// `FUTEX_WAIT_BITSET` operation value.
const FUTEX_WAIT_BITSET_OP: u32 = 9;
/// `FUTEX_PRIVATE_FLAG`.
const FUTEX_PRIVATE_FLAG: u32 = 0x80;
/// `FUTEX_CLOCK_REALTIME`.
const FUTEX_CLOCK_REALTIME: u32 = 0x100;

impl FutexWaitParameters {
    /// Whether the operation is a wait variant (`FUTEX_WAIT` or
    /// `FUTEX_WAIT_BITSET`), masking off the private and clock flags.
    #[must_use]
    pub const fn is_wait(&self) -> bool {
        let op = self.op & !(FUTEX_PRIVATE_FLAG | FUTEX_CLOCK_REALTIME);
        op == FUTEX_WAIT_OP || op == FUTEX_WAIT_BITSET_OP
    }

    /// Whether the private flag is set on the operation.
    #[must_use]
    pub const fn is_private(&self) -> bool {
        self.op & FUTEX_PRIVATE_FLAG != 0
    }

    /// Whether the clock flag is set on the operation.
    #[must_use]
    pub const fn is_clock_realtime(&self) -> bool {
        self.op & FUTEX_CLOCK_REALTIME != 0
    }
}

/// Parse one `/proc/<pid>/task/<tid>/syscall` line into futex wait
/// parameters, given the architecture's futex syscall number.
///
/// The line is `<nr> <arg0..arg5> <sp> <pc>` with hexadecimal arguments;
/// a running thread shows the literal `running`. A non-futex syscall number
/// or a line without a parseable wait yields `None`.
#[must_use]
pub fn parse_futex_syscall(text: &str, futex_syscall: u64) -> Option<FutexWaitParameters> {
    let mut fields = text.split_whitespace();
    let nr: u64 = fields.next()?.parse().ok()?;
    if nr != futex_syscall {
        return None;
    }
    let uaddr = parse_syscall_hex_u64(fields.next()?)?;
    let op = parse_syscall_hex_u32(fields.next()?)?;
    let value = parse_syscall_hex_u64(fields.next()?)?;
    let parameters = FutexWaitParameters { uaddr, op, value };
    parameters.is_wait().then_some(parameters)
}

fn parse_syscall_hex_u64(value: &str) -> Option<u64> {
    let hex = value.strip_prefix("0x").unwrap_or(value);
    u64::from_str_radix(hex, 16).ok()
}

fn parse_syscall_hex_u32(value: &str) -> Option<u32> {
    let hex = value.strip_prefix("0x").unwrap_or(value);
    u32::from_str_radix(hex, 16).ok()
}

/// One shared futex word with the threads currently blocked on it. The
/// address is the kernel's verbatim futex word address; the tids are the
/// threads the platform observed in a futex wait on that address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FutexContentionGroup {
    /// The shared futex word address.
    pub uaddr: u64,
    /// The tids of the threads waiting on it, ascending.
    pub tids: Vec<u32>,
}

/// Group threads observed in a futex wait by their shared futex word
/// address, the closest unprivileged proxy for the lock they contend on.
/// The result is ordered by ascending address; an empty inventory yields
/// an empty group list.
#[must_use]
pub fn futex_contention_groups(threads: &[ProcessThreadInfo]) -> Vec<FutexContentionGroup> {
    let mut by_address: Vec<(u64, Vec<u32>)> = Vec::new();
    for thread in threads {
        if let Some(wait) = &thread.futex_wait {
            match by_address
                .iter_mut()
                .find(|(address, _)| *address == wait.uaddr)
            {
                Some((_, tids)) => tids.push(thread.tid),
                None => by_address.push((wait.uaddr, vec![thread.tid])),
            }
        }
    }
    by_address.sort_by_key(|(address, _)| *address);
    by_address
        .into_iter()
        .map(|(uaddr, mut tids)| {
            tids.sort_unstable();
            FutexContentionGroup { uaddr, tids }
        })
        .collect()
}

/// Static TLS block sizing parsed from a 64-bit little-endian ELF image's
/// `PT_TLS` program header.
///
/// The static block is the per-thread storage area the runtime reserves for
/// the executable's initial TLS image. Dynamic per-thread allocations made
/// at runtime are not exposed by procfs and stay absent rather than guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ThreadLocalStorageSizing {
    /// `p_memsz`: the per-thread static TLS block size in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub static_block_bytes: Option<u64>,
    /// `p_filesz`: the initialized portion of the static block in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initialized_bytes: Option<u64>,
    /// `p_align`: the alignment requirement of the static block in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align_bytes: Option<u64>,
}

/// The `PT_TLS` program-header type.
const ELF_PT_TLS: u32 = 7;
/// The ELF64 program-header entry size floor.
const ELF64_PHDR_MIN_SIZE: usize = 56;
/// Bound on the program-header count so a malformed image cannot demand an
/// unbounded table read.
const ELF_MAX_PHDR_COUNT: usize = 4_096;

/// Parse the static TLS block sizing from an ELF64 little-endian header and
/// its program-header table slice.
///
/// Returns `None` for a non-ELF64 little-endian header, a malformed table,
/// or an image with no `PT_TLS` segment; absent sizing is never fabricated.
#[must_use]
pub fn parse_elf_pt_tls(header: &[u8], program_headers: &[u8]) -> Option<ThreadLocalStorageSizing> {
    if header.len() < 64 || header.get(..4)? != b"\x7fELF" {
        return None;
    }
    // EI_CLASS 2 = ELFCLASS64; EI_DATA 1 = ELFDATA2LSB.
    if header.get(4)? != &2 || header.get(5)? != &1 {
        return None;
    }
    let entry_size = usize::from(u16::from_le_bytes(header.get(54..56)?.try_into().ok()?));
    let entry_count = usize::from(u16::from_le_bytes(header.get(56..58)?.try_into().ok()?));
    if !(ELF64_PHDR_MIN_SIZE..=1_024).contains(&entry_size)
        || entry_count == 0
        || entry_count > ELF_MAX_PHDR_COUNT
    {
        return None;
    }
    let table_len = entry_size.checked_mul(entry_count)?;
    if program_headers.len() < table_len {
        return None;
    }
    for index in 0..entry_count {
        let start = index.checked_mul(entry_size)?;
        let entry = program_headers.get(start..start + entry_size)?;
        let p_type = u32::from_le_bytes(entry.get(0..4)?.try_into().ok()?);
        if p_type != ELF_PT_TLS {
            continue;
        }
        let p_filesz = u64::from_le_bytes(entry.get(32..40)?.try_into().ok()?);
        let p_memsz = u64::from_le_bytes(entry.get(40..48)?.try_into().ok()?);
        let p_align = u64::from_le_bytes(entry.get(48..56)?.try_into().ok()?);
        return Some(ThreadLocalStorageSizing {
            static_block_bytes: Some(p_memsz),
            initialized_bytes: Some(p_filesz),
            align_bytes: Some(p_align),
        });
    }
    None
}

/// One thread's normalized CPU contribution slice derived from the observed
/// sampled CPU rates.
///
/// The slice is the thread's sampled `cpu_percent` share of the process's
/// total observed rate, in percent. Threads without an observed sample
/// carry no slice; a thread whose observed rate is zero carries a real
/// zero-percent slice. A non-finite observation is treated as unobserved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreadCpuSlice {
    /// The thread the slice belongs to.
    pub tid: u32,
    /// The thread's share of the process's total observed CPU rate, in
    /// percent, within `[0.0, 100.0]`.
    pub share_percent: f32,
}

/// Derive the normalized per-thread CPU contribution slices from the observed
/// `cpu_percent` samples, ordered by ascending tid. An inventory with no
/// sampled rate yields no slices; absent samples are never counted as zero.
#[must_use]
pub fn thread_cpu_slices(threads: &[ProcessThreadInfo]) -> Vec<ThreadCpuSlice> {
    let total: f64 = threads
        .iter()
        .filter_map(|thread| thread.cpu_percent)
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| value as f64)
        .sum();
    threads
        .iter()
        .filter_map(|thread| {
            let rate = thread.cpu_percent?;
            if !rate.is_finite() || rate < 0.0 {
                return None;
            }
            let share = if total > 0.0 {
                rate as f64 / total * 100.0
            } else {
                0.0
            };
            Some(ThreadCpuSlice {
                tid: thread.tid,
                share_percent: share as f32,
            })
        })
        .collect()
}

/// One thread of a process.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessThreadInfo {
    /// Thread (kernel task) id.
    pub tid: u32,
    /// Field 2 of `stat`: the executable name of the thread. May contain
    /// spaces and is wrapped in parentheses in the raw file.
    pub comm: String,
    /// Field 3 of `stat`: scheduler state.
    pub state: ThreadState,
    /// Cumulative CPU time in seconds (`utime + stime` converted with the
    /// provider's reported statistics-clock frequency). `None` when the
    /// counters or clock frequency are unavailable.
    pub cpu_time_secs: Option<f64>,
    /// Instantaneous CPU utilization for this thread, measured against one
    /// logical CPU between two identity-bound samples. The first sample and
    /// any counter/timestamp gap are `None`; a missing rate is never rendered
    /// as a believable zero.
    #[serde(default)]
    pub cpu_percent: Option<f32>,
    /// Kernel wait channel symbol (e.g. `futex_wait_queue_me`, `ep_poll`, `do_select`).
    #[serde(default)]
    pub wchan: Option<String>,
    /// Scheduler run-queue delay from `/proc/<pid>/task/<tid>/schedstat`, in
    /// nanoseconds. This is not a futex/D-state sleep duration; the wait kind
    /// records that distinction explicitly.
    #[serde(default)]
    pub run_queue_wait_ns: Option<u64>,
    /// Typed classification of the observed wait channel/state.
    #[serde(default)]
    pub wait_kind: Option<ThreadWaitKind>,
    /// Cumulative voluntary context switches (`voluntary_ctxt_switches`).
    /// `None` when the provider does not expose the counter; never a
    /// fabricated zero.
    #[serde(default)]
    pub voluntary_context_switches: Option<u64>,
    /// Cumulative involuntary context switches
    /// (`nonvoluntary_ctxt_switches`). `None` under the same contract
    /// as the voluntary counter.
    #[serde(default)]
    pub involuntary_context_switches: Option<u64>,
    /// Field 19 of `stat`: the thread's nice priority (`-20`..=`19`).
    /// `None` when the field is absent or unparseable; never a fabricated
    /// default.
    #[serde(default)]
    pub nice: Option<i16>,
    /// CPU affinity parsed from the thread's `Cpus_allowed_list` status
    /// line. `None` when the file or the line is absent or malformed.
    #[serde(default)]
    pub cpu_affinity: Option<CpuAffinityList>,
    /// The `futex(2)` wait parameters observed from the thread's
    /// `/proc/<pid>/task/<tid>/syscall` line when it is blocked in a futex
    /// wait. `None` for a running thread, a non-futex syscall, or an
    /// unreadable syscall file.
    #[serde(default)]
    pub futex_wait: Option<FutexWaitParameters>,
}

/// Thread lifecycle churn observed between two consecutive thread topology
/// frames.
///
/// A thread is spawned when it appears in the current frame but was absent
/// from the previous frame, and exited when it was present previously and is
/// gone now. The first frame for a process has no previous frame, so it
/// carries no churn observation rather than a guessed zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadChurn {
    /// Threads that appeared since the previous frame.
    pub spawned: u32,
    /// Threads that were present in the previous frame and are gone now.
    pub exited: u32,
}

impl ThreadChurn {
    /// Total thread lifecycle events across the frame pair.
    #[must_use]
    pub const fn total(self) -> u32 {
        self.spawned.saturating_add(self.exited)
    }
}

/// The per-thread facet.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ProcessThreads {
    /// Aggregated collection state.
    pub state: DeviceState,
    /// Threads ordered by ascending tid.
    pub threads: Vec<ProcessThreadInfo>,
    /// Static TLS block sizing from the executable's ELF `PT_TLS` header,
    /// when the provider could resolve the executable image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<ThreadLocalStorageSizing>,
    /// Thread lifecycle churn against the previous topology frame, when a
    /// previous frame was observed for the same process identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub churn: Option<ThreadChurn>,
    /// Process-level wakeup frequency and active POSIX-timer count, when the
    /// provider observed either fact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wakeup_frequency: Option<ProcessWakeupFrequency>,
}

/// Classification of one thread's role in a worker pool, derived from the
/// observed scheduler state and the instantaneous CPU rate.
///
/// A thread is an active worker when it is running or was measured with a
/// positive CPU rate; it is an idle standby when it is not running and its
/// measured CPU rate is exactly zero. When the CPU rate is missing the role
/// stays [`ThreadPoolRole::Unknown`] — an unsampled thread is never turned
/// into a guessed active worker or standby.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadPoolRole {
    Active,
    Standby,
    Unknown,
}

impl ThreadPoolRole {
    /// Stable machine name for the role.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Standby => "standby",
            Self::Unknown => "unknown",
        }
    }
}

impl std::fmt::Display for ThreadPoolRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Classify a thread's pool role from its observed scheduler state and CPU
/// rate. A missing CPU rate only classifies a non-running thread as
/// `Unknown`, never as standby.
#[must_use]
pub fn classify_thread_pool_role(state: ThreadState, cpu_percent: Option<f32>) -> ThreadPoolRole {
    if state == ThreadState::Running {
        return ThreadPoolRole::Active;
    }
    match cpu_percent {
        Some(value) if value > 0.0 => ThreadPoolRole::Active,
        Some(0.0) => ThreadPoolRole::Standby,
        _ => ThreadPoolRole::Unknown,
    }
}

/// Process-level wakeup frequency and active POSIX-timer telemetry.
///
/// `wakeups_per_second` is the sum of thread wakeup rates derived from
/// voluntary context-switch deltas between identity-bound samples; it is
/// `None` when no thread rate was sampled (first observation, counter reset,
/// or a provider that does not expose the counter). `active_timers` is the
/// observed count of active POSIX timers from the process's timer table and
/// remains `None` when that source is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProcessWakeupFrequency {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wakeups_per_second: Option<f32>,
    #[serde(default)]
    pub sampled_threads: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_timers: Option<u32>,
}

/// Fold observed per-thread wakeup rates and the active timer count into one
/// process-level wakeup-frequency fact.
///
/// Non-finite and negative rates are discarded; a measured zero rate remains
/// an observed zero with a non-zero sample count. Returns `None` when neither
/// a thread rate nor an active timer count was observed, so an unsupported
/// source never produces a fabricated zero-frequency line.
#[must_use]
pub fn process_wakeup_frequency(
    wakeup_rates: &[f32],
    active_timers: Option<u32>,
) -> Option<ProcessWakeupFrequency> {
    let mut total = 0.0_f64;
    let mut sampled = 0_u32;
    for rate in wakeup_rates
        .iter()
        .copied()
        .filter(|rate| rate.is_finite() && *rate >= 0.0)
    {
        total += f64::from(rate);
        sampled = sampled.saturating_add(1);
    }
    let wakeups_per_second = if sampled > 0 {
        (total.is_finite() && total >= 0.0).then_some(total as f32)
    } else {
        None
    };
    if wakeups_per_second.is_none() && active_timers.is_none() {
        return None;
    }
    Some(ProcessWakeupFrequency {
        wakeups_per_second,
        sampled_threads: sampled,
        active_timers,
    })
}

impl ProcessThreadInfo {
    /// The thread's role in its worker pool.
    #[must_use]
    pub fn pool_role(&self) -> ThreadPoolRole {
        classify_thread_pool_role(self.state, self.cpu_percent)
    }
}

/// The active/standby/unknown census over one process's thread inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ThreadPoolSummary {
    /// Threads classified as active workers.
    pub active: usize,
    /// Threads classified as idle standby threads.
    pub standby: usize,
    /// Threads whose CPU rate was unavailable, so their role is unknown.
    pub unknown: usize,
}

impl ProcessThreads {
    /// Fold the thread inventory into its pool-role census.
    #[must_use]
    pub fn pool_summary(&self) -> ThreadPoolSummary {
        let mut summary = ThreadPoolSummary::default();
        for thread in &self.threads {
            match thread.pool_role() {
                ThreadPoolRole::Active => summary.active += 1,
                ThreadPoolRole::Standby => summary.standby += 1,
                ThreadPoolRole::Unknown => summary.unknown += 1,
            }
        }
        summary
    }
}

/// The context-switch trigger census of one process's thread inventory,
/// derived from the observed voluntary/involuntary counters and the typed
/// wait-kind classifications.
///
/// Voluntary switches cover the threads' own waits (lock waits, I/O
/// sleeps); involuntary switches cover scheduler preemption. Threads whose
/// counter was not observed contribute nothing to its total, and the
/// census is absent entirely when no trigger was observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ContextSwitchTriggerCensus {
    /// Sum of observed voluntary context switches across the threads.
    pub voluntary_total: u64,
    /// Sum of observed involuntary context switches across the threads.
    pub involuntary_total: u64,
    /// Threads currently in a lock-shaped wait (futex/mutex/semaphore).
    pub lock_waits: usize,
    /// Threads currently in uninterruptible I/O sleep.
    pub io_sleeps: usize,
    /// Threads with at least one observed involuntary switch (preempted).
    pub preempted: usize,
}

/// Derive the trigger census from per-thread context-switch facts. Returns
/// `None` when the inventory carries no observed trigger, so a caller never
/// claims a trigger analysis from nothing.
#[must_use]
pub fn context_switch_trigger_census(
    threads: &[ProcessThreadInfo],
) -> Option<ContextSwitchTriggerCensus> {
    let mut census = ContextSwitchTriggerCensus::default();
    for thread in threads {
        if let Some(voluntary) = thread.voluntary_context_switches {
            census.voluntary_total = census.voluntary_total.saturating_add(voluntary);
        }
        if let Some(involuntary) = thread.involuntary_context_switches {
            census.involuntary_total = census.involuntary_total.saturating_add(involuntary);
            if involuntary > 0 {
                census.preempted += 1;
            }
        }
        match thread.wait_kind {
            Some(ThreadWaitKind::KernelLock) => census.lock_waits += 1,
            Some(ThreadWaitKind::UninterruptibleIo) => census.io_sleeps += 1,
            _ => {}
        }
    }
    let meaningful = census.voluntary_total > 0
        || census.involuntary_total > 0
        || census.lock_waits > 0
        || census.io_sleeps > 0
        || census.preempted > 0;
    meaningful.then_some(census)
}
