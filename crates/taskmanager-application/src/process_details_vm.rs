//! Neutral process-details row ViewModel (ARCH.md §8.1 data layer).
//!
//! The single fold from a typed
//! [`taskforest_core::core::process::ProcessItem`] observation to the
//! label/value rows every frontend's process-details panel and
//! process-properties dialog renders. Before this module the TUI
//! (`ui/process_details.rs` + `ui/process_properties.rs`), the Iced
//! properties overlay (`ui/overlays/process_details.rs`), and the GPUI
//! Properties dialog (`root/chrome.rs`) each folded the same typed
//! observations independently, so the field sets and the missing-value
//! semantics could (and did) drift. Frontends now consume
//! [`crate::process_details_vm::process_details_rows`] and only supply per-end
//! labels and layout — the render structure stays owned by each toolkit.
//! Native local-time rules are an explicit fold input; the compatibility-
//! shaped helper supplies `Unsupported`, so no caller can accidentally read
//! or infer the host zone.
//!
//! # Field vocabulary and end coverage
//!
//! | field            | TUI panel | TUI modal | GPUI dialog | Iced overlay |
//! |------------------|-----------|-----------|-------------|--------------|
//! | `Name`           | yes       | overview  | overview + command | overview + command |
//! | `Pid`            | yes       | overview  | overview    | overview     |
//! | `ParentPid`      | —         | overview  | overview    | overview     |
//! | `User`           | yes       | overview  | overview    | overview     |
//! | `Status`         | yes       | overview  | overview    | overview     |
//! | `Cpu`            | combined  | performance current | performance current | overview + performance caption |
//! | `Memory`         | combined  | performance current | performance current | overview + performance caption |
//! | `Pss`            | combined  | —         | —           | —            |
//! | `Uss`            | combined  | —         | overview    | overview     |
//! | `Shared`         | combined  | —         | overview    | overview     |
//! | `Swap`           | combined  | —         | —           | —            |
//! | `Threads`        | combined  | overview  | overview    | overview     |
//! | `Fds`            | combined  | —         | —           | overview     |
//! | `Nice`           | yes       | —         | —           | overview     |
//! | `StartTime`      | yes       | overview  | overview    | overview     |
//! | `CpuTime`        | yes       | —         | —           | overview     |
//! | `DiskReadRate`   | yes       | performance current | performance current | performance caption |
//! | `DiskWriteRate`  | yes       | performance current | performance current | performance caption |
//! | `DiskReadTotal`  | —         | —         | —           | overview     |
//! | `DiskWriteTotal` | —         | —         | —           | overview     |
//! | `Exe`            | yes       | command   | command     | command      |
//! | `Cmdline`        | yes       | command   | command     | command      |
//!
//! Peaks are NOT folded here: they need a history window the row fold does
//! not take, so each end keeps its (shared `peak_of`-based) peak fold and
//! only the CURRENT values come from this VM.
//!
//! # Adjudicated formats
//!
//! * Byte quantities go through the neutral
//!   [`taskforest_core::core::units`] ladder with the
//!   caller's `core::units::UnitPreferences`: memory family for
//!   `Memory`/`Pss`/`Uss`/`Shared`/`Swap`,
//!   drive family for the four disk fields (rates append `/s`). With the
//!   Mission-Center-parity default (bytes, base-2) this matches the
//!   historical TUI/Iced spelling byte-for-byte and converges the GPUI
//!   dialog's previously hardcoded decimal MB readouts onto the shared
//!   ladder.
//! * `CpuTime` uses the shared locale-aware compact hour/minute duration.
//! * `Nice` keeps the majority signed spelling (`+10` / `0` / `-5`).
//! * `StartTime` renders the full UTC wall-clock `YYYY-MM-DD HH:MM:SS`
//!   (the GPUI dialog spelling, previously the only end showing a complete
//!   timestamp; the TUI showed raw epoch seconds and Iced a local
//!   time-of-day). The algorithm moved here from GPUI `root/chrome.rs`,
//!   which now consumes this VM — the implementation stays single-source.
//! * `Cpu` renders `{:.1}%`; per-end column padding stays a layout concern.
//! * A missing observation folds to
//!   [`crate::process_details_vm::DetailValue::Missing`] — never a fabricated
//!   `0`, `0.0%`, or empty string. A whitespace-only `Cmdline`
//!   is missing (the majority TUI/Iced dash-on-empty semantics).

use crate::i18n;
use std::path::Path;

use taskforest_core::core::percent::{percent_text, precise_percent_text};
use taskforest_core::core::process::ProcessItem;
use taskforest_core::core::process_telemetry::{ProcessEnvironment, ProcessEnvironmentEntry};
use taskforest_core::core::time::LocalTimeRulesObservation;
use taskforest_core::core::units::{
    QuantityFamily, UnitPreferences, format_memory, format_quantity,
};

/// One pre-folded properties row: the vocabulary field plus its folded value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessDetailsRowVm {
    pub field: ProcessDetailsField,
    pub value: DetailValue,
}

/// A detected mismatch between the physical executable and the process's
/// advertised `argv[0]`. This is an observation, not a malware verdict: a
/// launcher, symlink or intentional self-renaming can all produce it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessCommandIdentityComparison {
    pub executable_name: String,
    pub argv0: String,
}

/// Compare `/proc/<pid>/exe`'s basename with the first command-line argument.
/// Empty/unavailable observations return `None`; the UI must not claim a
/// mismatch when either side was not actually read.
#[must_use]
pub fn command_identity_comparison(item: &ProcessItem) -> Option<ProcessCommandIdentityComparison> {
    let executable_name = item.current_exe_path()?.file_name()?.to_str()?.trim();
    let argv0 = item
        .cmdline
        .split(['\0', ' ', '\t', '\n'])
        .find(|value| !value.trim().is_empty())?
        .trim();
    let argv0_name = Path::new(argv0).file_name()?.to_str()?.trim();
    if executable_name.is_empty() || argv0_name.is_empty() || executable_name == argv0_name {
        return None;
    }
    Some(ProcessCommandIdentityComparison {
        executable_name: executable_name.to_owned(),
        argv0: argv0_name.to_owned(),
    })
}

/// The process-details field vocabulary — the single list every frontend's
/// label table keys on. Variant docs name the ends that render the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessDetailsField {
    /// Process name. All ends.
    Name,
    /// Process id. All ends.
    Pid,
    /// Parent process id. TUI/GPUI/Iced overview.
    ParentPid,
    /// Ancestor process lineage up to root (`systemd (1) > sway (800)`). All ends.
    AncestorLineage,
    /// Container or sandbox identity ([Docker: 123456], [Flatpak: app.id], etc.).
    Container,
    /// Owner label. All ends.
    User,
    /// Process state string. All ends.
    Status,
    /// CPU percentage, `12.5%`. TUI panel (combined), performance tabs, Iced overview.
    Cpu,
    /// Resident memory. TUI panel (combined), performance tabs, Iced overview.
    Memory,
    /// Hybrid proportional set size. TUI panel (combined) only.
    Pss,
    /// Unique set size (private unshared physical memory).
    Uss,
    /// Derived shared physical memory (`RSS - USS`): the resident pages this
    /// process does not hold privately. The derivation is owned by
    /// [`taskforest_core::core::process::ProcessItem::memory_shared_bytes`],
    /// so it keeps the shared honest-absence semantics when either RSS or USS
    /// was not observed.
    Shared,
    /// Anonymous transparent huge-page charge.
    AnonHugePages,
    /// Swap charged to the process. TUI panel (combined) only.
    Swap,
    /// Thread count. TUI panel (combined), overviews.
    Threads,
    /// Open file-descriptor count. TUI panel (combined), Iced overview.
    Fds,
    /// Scheduling niceness, signed. TUI panel, Iced overview.
    Nice,
    /// Kernel scheduling policy (e.g. SCHED_OTHER, SCHED_BATCH, SCHED_IDLE).
    SchedPolicy,
    /// Linux packed I/O scheduling priority from `ioprio_get(2)`.
    IoPriority,
    /// Linux OOM killer score (0..1000).
    OomScore,
    /// Cumulative page faults (minor / major loaded from disk).
    PageFaults,
    /// Start time, UTC `YYYY-MM-DD HH:MM:SS`. All ends.
    StartTime,
    /// Cumulative CPU time using the shared locale-aware compact duration.
    CpuTime,
    /// Disk read rate (`/s` suffix). TUI panel, performance tabs.
    DiskReadRate,
    /// Disk write rate (`/s` suffix). TUI panel, performance tabs.
    DiskWriteRate,
    /// Instantaneous network transfer rate (`/s` suffix).
    NetworkRate,
    /// Cumulative writes discarded by the kernel after overwrite/truncation.
    CancelledWriteBytes,
    /// Cumulative disk read bytes. Iced overview.
    DiskReadTotal,
    /// Cumulative disk write bytes. Iced overview.
    DiskWriteTotal,
    /// Executable path. Command tabs, TUI panel.
    Exe,
    /// Full command line. Command tabs, TUI panel.
    Cmdline,
}

impl ProcessDetailsField {
    /// Every field in the canonical row order — the single variant list
    /// ([`process_details_rows`] emits exactly this sequence).
    pub const ALL: [Self; 31] = [
        Self::Name,
        Self::Pid,
        Self::ParentPid,
        Self::AncestorLineage,
        Self::Container,
        Self::User,
        Self::Status,
        Self::Cpu,
        Self::Memory,
        Self::Pss,
        Self::Uss,
        Self::Shared,
        Self::AnonHugePages,
        Self::Swap,
        Self::Threads,
        Self::Fds,
        Self::Nice,
        Self::SchedPolicy,
        Self::IoPriority,
        Self::OomScore,
        Self::PageFaults,
        Self::StartTime,
        Self::CpuTime,
        Self::DiskReadRate,
        Self::DiskWriteRate,
        Self::NetworkRate,
        Self::CancelledWriteBytes,
        Self::DiskReadTotal,
        Self::DiskWriteTotal,
        Self::Exe,
        Self::Cmdline,
    ];

    /// The stable field id — the label-vocabulary key frontends map their
    /// own localized labels through.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Pid => "pid",
            Self::ParentPid => "parent_pid",
            Self::AncestorLineage => "ancestor_lineage",
            Self::Container => "container",
            Self::User => "user",
            Self::Status => "status",
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::Pss => "pss",
            Self::Uss => "uss",
            Self::Shared => "shared",
            Self::AnonHugePages => "anon_huge_pages",
            Self::Swap => "swap",
            Self::Threads => "threads",
            Self::Fds => "fds",
            Self::Nice => "nice",
            Self::SchedPolicy => "sched_policy",
            Self::IoPriority => "io_priority",
            Self::OomScore => "oom_score",
            Self::PageFaults => "page_faults",
            Self::StartTime => "start_time",
            Self::CpuTime => "cpu_time",
            Self::DiskReadRate => "disk_read_rate",
            Self::DiskWriteRate => "disk_write_rate",
            Self::NetworkRate => "network_rate",
            Self::CancelledWriteBytes => "cancelled_write_bytes",
            Self::DiskReadTotal => "disk_read_total",
            Self::DiskWriteTotal => "disk_write_total",
            Self::Exe => "exe",
            Self::Cmdline => "cmdline",
        }
    }
}

/// The folded value of one row: a display string, or the shared missing
/// marker (an unavailable observation never fabricates a zero).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetailValue {
    Text(String),
    Missing,
}

impl DetailValue {
    /// The shared missing sentinel for lookups on absent rows.
    pub const MISSING: Self = Self::Missing;

    /// The folded text, or `None` when the observation is missing.
    #[must_use]
    pub const fn as_str(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text.as_str()),
            Self::Missing => None,
        }
    }

    /// The folded text, or `dash` when the observation is missing — the
    /// single place a frontend's dash spelling plugs in.
    #[must_use]
    pub fn text_or<'a>(&'a self, dash: &'a str) -> &'a str {
        match self {
            Self::Text(text) => text.as_str(),
            Self::Missing => dash,
        }
    }

    /// Whether this row's observation is missing.
    #[must_use]
    pub const fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }
}

/// Fold one [`ProcessItem`] into its properties rows, exactly
/// [`ProcessDetailsField::ALL`] long and ordered. Every byte quantity goes
/// through the neutral unit ladder under `units`; every unavailable
/// observation folds to [`DetailValue::Missing`].
#[must_use]
pub fn process_details_rows(
    item: &ProcessItem,
    units: &UnitPreferences,
) -> Vec<ProcessDetailsRowVm> {
    process_details_rows_with_local_time(item, units, &LocalTimeRulesObservation::unsupported(0))
}

/// Fold process details with an explicit slice of all current processes for
/// ancestor lineage resolution.
#[must_use]
pub fn process_details_rows_with_process_list(
    item: &ProcessItem,
    all_processes: Option<&[ProcessItem]>,
    units: &UnitPreferences,
    local_time_rules: &LocalTimeRulesObservation,
) -> Vec<ProcessDetailsRowVm> {
    if let Some(processes) = all_processes {
        let mut cloned = item.clone();
        if cloned.ancestor_lineage.is_none() {
            cloned.populate_ancestor_lineage(processes);
        }
        process_details_rows_with_local_time(&cloned, units, local_time_rules)
    } else {
        process_details_rows_with_local_time(item, units, local_time_rules)
    }
}

/// Fold process details with a composition-injected local-time snapshot.
#[must_use]
pub fn process_details_rows_with_local_time(
    item: &ProcessItem,
    units: &UnitPreferences,
    local_time_rules: &LocalTimeRulesObservation,
) -> Vec<ProcessDetailsRowVm> {
    let text = |value: Option<String>| value.map_or(DetailValue::Missing, DetailValue::Text);
    vec![
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Name,
            value: DetailValue::Text(item.name.clone()),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Pid,
            value: DetailValue::Text(item.pid.to_string()),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::ParentPid,
            value: text(item.parent_pid.map(|pid| pid.to_string())),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::AncestorLineage,
            value: text(item.current_ancestor_lineage_formatted()),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Container,
            value: text(item.current_container_metadata().map(|m| m.display_badge())),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::User,
            value: text(item.current_user()),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Status,
            value: DetailValue::Text(item.status.clone()),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Cpu,
            value: text(item.current_cpu_percentage().map(format_cpu_percent)),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Memory,
            value: text(
                item.current_memory_bytes()
                    .map(|bytes| format_memory(bytes, units)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Pss,
            value: text(
                item.current_memory_pss_bytes()
                    .map(|bytes| format_memory(bytes, units)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Uss,
            value: text(
                item.memory_uss_bytes()
                    .map(|bytes| format_memory(bytes, units)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Shared,
            value: text(
                item.memory_shared_bytes()
                    .map(|bytes| format_memory(bytes, units)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::AnonHugePages,
            value: text(item.memory_anon_huge_pages_bytes().map(|bytes| {
                let value = format_memory(bytes, units);
                item.memory_anon_huge_pages_ratio()
                    .map_or(value.clone(), |ratio| {
                        format!("{value} ({} RSS)", percent_text(ratio))
                    })
            })),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Swap,
            value: text(
                item.current_swap_bytes()
                    .map(|bytes| format_memory(bytes, units)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Threads,
            value: text(item.current_threads().map(|threads| threads.to_string())),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Fds,
            value: text(item.current_fds().map(|fds| fds.to_string())),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Nice,
            value: text(item.current_nice().map(format_nice)),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::SchedPolicy,
            value: text(
                item.current_scheduling_policy()
                    .map(|p| p.label().to_string()),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::IoPriority,
            value: text(item.current_io_priority().map(format_io_priority)),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::OomScore,
            value: text(item.current_oom_score().map(|s| s.to_string())),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::PageFaults,
            value: text(
                item.current_page_faults()
                    .map(|(minor, major)| format!("{minor} (I/O: {major})")),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::StartTime,
            value: text(
                item.current_start_time_secs()
                    .filter(|seconds| *seconds != 0)
                    .and_then(|seconds| format_local_timestamp_seconds(seconds, local_time_rules)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::CpuTime,
            value: text(item.current_cpu_time_secs().map(format_duration_hm)),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::DiskReadRate,
            value: text(
                item.current_disk_read_bytes_per_sec()
                    .map(|bytes| format_quantity(bytes, QuantityFamily::Drive, true, units)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::DiskWriteRate,
            value: text(
                item.current_disk_write_bytes_per_sec()
                    .map(|bytes| format_quantity(bytes, QuantityFamily::Drive, true, units)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::NetworkRate,
            value: text(
                item.current_network_bytes_per_sec()
                    .map(|bytes| format_quantity(bytes, QuantityFamily::Drive, true, units)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::CancelledWriteBytes,
            value: text(
                item.current_cancelled_write_bytes()
                    .map(|bytes| format_quantity(bytes, QuantityFamily::Drive, true, units)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::DiskReadTotal,
            value: text(
                item.current_disk_read_bytes_total()
                    .map(|bytes| format_quantity(bytes, QuantityFamily::Drive, false, units)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::DiskWriteTotal,
            value: text(
                item.current_disk_write_bytes_total()
                    .map(|bytes| format_quantity(bytes, QuantityFamily::Drive, false, units)),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Exe,
            value: text(
                item.current_exe_path()
                    .map(|path| path.display().to_string()),
            ),
        },
        ProcessDetailsRowVm {
            field: ProcessDetailsField::Cmdline,
            value: if item.cmdline.trim().is_empty() {
                DetailValue::Missing
            } else {
                DetailValue::Text(item.cmdline.clone())
            },
        },
    ]
}

/// Borrow one field's folded value from a rendered row set — [`DetailValue::MISSING`]
/// when the field is absent (callers passing [`process_details_rows`] output
/// always find every [`ProcessDetailsField::ALL`] entry).
#[must_use]
pub fn detail_value(rows: &[ProcessDetailsRowVm], field: ProcessDetailsField) -> &DetailValue {
    rows.iter()
        .find(|row| row.field == field)
        .map_or(&DetailValue::MISSING, |row| &row.value)
}

/// The precise percent spelling — the majority CPU spelling (alignment
/// padding stays a layout concern).
fn format_cpu_percent(cpu: f32) -> String {
    precise_percent_text(cpu)
}

/// `+10` / `0` / `-5` — the majority niceness spelling, pinned to the
/// `taskmanager-shell::presentation::optional_nice` string contract.
fn format_nice(nice: i32) -> String {
    if nice > 0 {
        format!("+{nice}")
    } else {
        nice.to_string()
    }
}

fn format_io_priority(priority: u16) -> String {
    let class = match priority >> 13 {
        1 => "realtime",
        2 => "best-effort",
        3 => "idle",
        _ => "none",
    };
    format!("{class} ({})", priority & 0x1fff)
}

/// CPU time shares the localized compact duration spelling used by shell
/// presentation.
fn format_duration_hm(seconds: u64) -> String {
    i18n::format_duration(seconds)
}

/// Format a non-zero epoch second using only injected local-time rules.
/// Unsupported, expired, or otherwise unavailable rules return `None`.
#[must_use]
pub fn format_local_timestamp_seconds(
    seconds: u64,
    rules: &LocalTimeRulesObservation,
) -> Option<String> {
    let seconds = i64::try_from(seconds).ok()?;
    let local = rules.date_time_at(seconds)?;
    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        local.year(),
        local.month(),
        local.day(),
        local.hour(),
        local.minute(),
        local.second()
    ))
}

/// Canonical mask string of asterisks used to redact sensitive environment variable values.
pub const SENSITIVE_VALUE_MASK: &str = "********";

/// Alias for [`SENSITIVE_VALUE_MASK`].
pub const SENSITIVE_ENV_MASK: &str = SENSITIVE_VALUE_MASK;

/// Substring patterns identifying sensitive environment variable keys.
pub const SENSITIVE_KEY_PATTERNS: &[&str] = &["TOKEN", "KEY", "SECRET", "PASSWORD", "AUTH"];

/// Returns true if an environment variable key contains any sensitive pattern
/// (`TOKEN`, `KEY`, `SECRET`, `PASSWORD`, `AUTH`), matched case-insensitively.
#[must_use]
pub fn is_sensitive_env_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    SENSITIVE_KEY_PATTERNS
        .iter()
        .any(|pattern| upper.contains(pattern))
}

/// Alias for [`is_sensitive_env_key`].
#[must_use]
pub fn is_sensitive_environment_key(key: &str) -> bool {
    is_sensitive_env_key(key)
}

/// Render an environment variable's value, masking sensitive values with asterisks.
///
/// If `key` is sensitive (contains `TOKEN`, `KEY`, `SECRET`, `PASSWORD`, or `AUTH`),
/// returns [`SENSITIVE_VALUE_MASK`]. Otherwise returns the original value.
#[must_use]
pub fn render_environment_value(key: &str, value: &str) -> String {
    if is_sensitive_env_key(key) {
        SENSITIVE_VALUE_MASK.to_string()
    } else {
        value.to_string()
    }
}

/// Mask an environment variable's value with asterisks if its key is sensitive.
#[must_use]
pub fn mask_environment_value(key: &str, value: &str) -> String {
    render_environment_value(key, value)
}

/// Mask an environment variable's value with asterisks if its key is sensitive.
#[must_use]
pub fn mask_sensitive_env_value(key: &str, value: &str) -> String {
    render_environment_value(key, value)
}

/// Render an environment variable as a `(key, value)` pair, masking sensitive values with asterisks.
#[must_use]
pub fn render_environment_key_value(key: &str, value: &str) -> (String, String) {
    (key.to_string(), render_environment_value(key, value))
}

/// Render one environment variable as `KEY=VALUE`, with sensitive values masked by asterisks.
#[must_use]
pub fn render_environment_variable(key: &str, value: &str) -> String {
    format!("{key}={}", render_environment_value(key, value))
}

/// Format one environment entry as `KEY=VALUE`, with sensitive values masked by asterisks.
#[must_use]
pub fn format_environment_entry(key: &str, value: &str) -> String {
    render_environment_variable(key, value)
}

/// Render a single [`ProcessEnvironmentEntry`], masking its value with asterisks if sensitive.
#[must_use]
pub fn render_environment_entry(entry: &ProcessEnvironmentEntry) -> ProcessEnvironmentEntry {
    ProcessEnvironmentEntry {
        key: entry.key.clone(),
        value: render_environment_value(&entry.key, &entry.value),
    }
}

/// Render a slice of [`ProcessEnvironmentEntry`], returning a new list where sensitive values are masked with asterisks.
#[must_use]
pub fn render_environment_entries(
    entries: &[ProcessEnvironmentEntry],
) -> Vec<ProcessEnvironmentEntry> {
    entries.iter().map(render_environment_entry).collect()
}

/// Render a [`ProcessEnvironment`], returning a cloned environment snapshot where all sensitive entry values are masked with asterisks.
#[must_use]
pub fn render_process_environment(env: &ProcessEnvironment) -> ProcessEnvironment {
    ProcessEnvironment {
        state: env.state,
        working_directory: env.working_directory.clone(),
        entries: render_environment_entries(&env.entries),
        truncated_count: env.truncated_count,
    }
}

/// Alias for [`render_process_environment`].
#[must_use]
pub fn render_environment(env: &ProcessEnvironment) -> ProcessEnvironment {
    render_process_environment(env)
}

/// Format one environment entry for single-line display, escaping control characters
/// and masking sensitive values with asterisks.
#[must_use]
pub fn format_env_entry(entry: &ProcessEnvironmentEntry) -> String {
    let masked_val = render_environment_value(&entry.key, &entry.value);
    let escaped = masked_val.replace('\r', "\\r").replace('\n', "\\n");
    format!("{}={}", entry.key, escaped)
}

#[cfg(test)]
#[path = "../tests/headless/application_process_details_vm_tests.rs"]
mod tests;
