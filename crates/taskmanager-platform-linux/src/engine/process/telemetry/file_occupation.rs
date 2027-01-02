//! Linux file-occupation reverse lookup provider seam and parsers (DIAG-0903).
//!
//! The provider is read-only: it enumerates `/proc/<pid>/fd` symlink targets,
//! parses `/proc/locks`, and reads mount-namespace/root hints. It never closes
//! handles, sends signals, spawns external commands such as `lsof`, or writes
//! to the filesystem. Every read failure is mapped to a typed
//! [`DiagnosticEvidenceState`] and reported per process or per handle so the
//! core projection can distinguish a confirmed no-match from an unobserved or
//! partially observed scan.
//!
//! The pure parsers are separated from the bounded scanner so fixture tests can
//! exercise malformed rows, escaped mountinfo fields, deleted suffixes, and
//! failure mapping without touching the live host.
use taskmanager_socket_control::parse_proc_stat_start_token;

use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::file_occupation::{
    FileHandleObservation, FileLockEntry, FileLockInventory, FileLockStatus,
    FileOccupationCancelToken, FileOccupationScanBounds, FileOccupationScanStatus,
    FileOccupationScanSummary, FileOccupationSnapshot, OccupationHandle, OccupationProcessIdentity,
    OccupationTargetKind, ProcessFileObservation, ProcessMountView, normalize_occupation_path,
    split_deleted_suffix,
};
use taskforest_core::{is_device_node_target, parse_namespace_inode};

/// Pure parse result for one `/proc/<pid>/fd/<n>` readlink target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedFdTarget {
    /// Verbatim readlink target.
    pub raw_target: String,
    /// Normalized path for path-like/device targets; `None` for sockets,
    /// pipes, and anonymous kernel inodes.
    pub normalized_path: Option<String>,
    /// Whether the target carried the kernel's ` (deleted)` marker.
    pub ghost: bool,
    /// Coarse target classification.
    pub kind: OccupationTargetKind,
}

/// Parse one `/proc/<pid>/fd/<n>` readlink target.
///
/// A ` (deleted)` suffix is recognized before classification; path-like and
/// device targets strip it for normalization and report `ghost = true`.
/// Socket, pipe, anonymous-inode, and unknown targets keep a verbatim raw
/// target and never fabricate a path.
#[must_use]
pub fn parse_proc_fd_target(raw: &str) -> ParsedFdTarget {
    let (stripped, deleted) = split_deleted_suffix(raw);
    if stripped.starts_with("socket:") {
        return ParsedFdTarget {
            raw_target: raw.to_owned(),
            normalized_path: None,
            ghost: false,
            kind: OccupationTargetKind::Socket,
        };
    }
    if stripped.starts_with("pipe:") || stripped.starts_with("FIFO:") {
        return ParsedFdTarget {
            raw_target: raw.to_owned(),
            normalized_path: None,
            ghost: false,
            kind: OccupationTargetKind::Pipe,
        };
    }
    if stripped.starts_with("anon_inode:")
        || stripped.starts_with("memfd:")
        || stripped.starts_with("/memfd:")
    {
        return ParsedFdTarget {
            raw_target: raw.to_owned(),
            normalized_path: None,
            ghost: false,
            kind: OccupationTargetKind::Anonymous,
        };
    }
    let normalized = normalize_occupation_path(stripped);
    let kind = if is_device_node_target(stripped) {
        OccupationTargetKind::Device
    } else if normalized.is_some() {
        OccupationTargetKind::Path
    } else {
        OccupationTargetKind::Other
    };
    ParsedFdTarget {
        raw_target: raw.to_owned(),
        ghost: deleted && normalized.is_some(),
        normalized_path: normalized,
        kind,
    }
}

/// Unescape one Linux `mountinfo` field (`\040`, `\011`, `\012`, `\134`).
#[must_use]
pub fn unescape_mountinfo_field(field: &str) -> String {
    let mut output = String::with_capacity(field.len());
    let mut chars = field.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            output.push(ch);
            continue;
        }
        let mut digits = String::new();
        while digits.len() < 3 {
            match chars.peek() {
                Some(next) if matches!(next, '0'..='7') => {
                    digits.push(*next);
                    chars.next();
                }
                _ => break,
            }
        }
        match digits.as_str() {
            "040" => output.push(' '),
            "011" => output.push('\t'),
            "012" => output.push('\n'),
            "134" => output.push('\\'),
            "" => output.push('\\'),
            _ => {
                output.push('\\');
                output.push_str(&digits);
            }
        }
    }
    output
}

/// Root mount hint parsed from one Linux `mountinfo` document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountInfoHint {
    /// Filesystem subtree exposed as the root mount (unescaped).
    pub root: String,
    /// Root mount point (unescaped; `/` for the process root).
    pub mount_point: String,
    /// Filesystem type token.
    pub fs_type: String,
    /// Mount source token (unescaped).
    pub source: String,
}

/// Parse the root (`/`) mount entry from a Linux `mountinfo` document.
#[must_use]
pub fn parse_mountinfo_root_hint(text: &str) -> Option<MountInfoHint> {
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 10 {
            continue;
        }
        let mount_point = unescape_mountinfo_field(fields[4]);
        if mount_point != "/" {
            continue;
        }
        let separator = fields.iter().position(|field| *field == "-")?;
        let fs_type = fields.get(separator + 1)?;
        let source = fields.get(separator + 2)?;
        return Some(MountInfoHint {
            root: unescape_mountinfo_field(fields[3]),
            mount_point,
            fs_type: unescape_mountinfo_field(fs_type),
            source: unescape_mountinfo_field(source),
        });
    }
    None
}

/// Parse the command name and start-time token from one `/proc/<pid>/stat`
/// payload. The command name may contain spaces and parentheses, so the first
/// `(` and last `)` delimit it.
#[must_use]
pub fn parse_proc_stat_comm_and_start_token(text: &str) -> Option<(String, u64)> {
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    if close <= open {
        return None;
    }
    let comm = text.get(open + 1..close)?;
    let start_token = parse_proc_stat_start_token(text)?;
    Some((comm.to_owned(), start_token))
}

/// Parse `/proc/locks` text into deterministic typed lock entries.
///
/// Malformed lines are skipped rather than fabricated. A leading `->` after
/// the lock id marks a blocked waiter; `-1` or any negative PID stays `None`
/// (open-file-description locks carry no owning process).
#[must_use]
pub fn parse_proc_locks(text: &str) -> Vec<FileLockEntry> {
    let mut locks: Vec<FileLockEntry> = text.lines().filter_map(parse_proc_lock_line).collect();
    locks.sort();
    locks
}

fn parse_proc_lock_line(line: &str) -> Option<FileLockEntry> {
    let mut tokens = line.split_whitespace();
    let lock_id = tokens.next()?.strip_suffix(':')?;
    if lock_id.is_empty() {
        return None;
    }
    let mut token = tokens.next()?;
    let status = if token == "->" {
        token = tokens.next()?;
        FileLockStatus::Blocked
    } else {
        FileLockStatus::Held
    };
    let lock_type = token.to_owned();
    let class = tokens.next()?.to_owned();
    let mode = tokens.next()?.to_owned();
    let pid_raw = tokens.next()?.parse::<i64>().ok()?;
    let pid = u32::try_from(pid_raw).ok();
    let device_inode = tokens.next()?;
    let (device, inode_raw) = device_inode.rsplit_once(':')?;
    let inode = inode_raw.parse::<u64>().ok()?;
    let start = tokens.next()?.parse::<u64>().ok()?;
    let end_token = tokens.next()?;
    let end = if end_token == "EOF" {
        None
    } else {
        Some(end_token.parse::<u64>().ok()?)
    };
    Some(FileLockEntry {
        lock_id: lock_id.to_owned(),
        lock_type,
        class,
        mode,
        status,
        pid,
        device: device.to_owned(),
        inode,
        start,
        end,
    })
}

/// Fold a procfs I/O error into the shared diagnostic-evidence vocabulary.
#[must_use]
pub fn file_occupation_evidence_state_for_io_error(error: &io::Error) -> DiagnosticEvidenceState {
    match error.kind() {
        io::ErrorKind::PermissionDenied => DiagnosticEvidenceState::PermissionDenied,
        io::ErrorKind::NotFound => DiagnosticEvidenceState::MissingObservation,
        io::ErrorKind::Unsupported => DiagnosticEvidenceState::Unsupported,
        _ => DiagnosticEvidenceState::ExternalBlocked,
    }
}

/// Bounded identity-pinned scanner over a procfs-shaped fixture or live root.
///
/// `proc_root` must contain numeric process directories with `stat`, `fd`,
/// optional `ns/mnt`, `root`, and `mountinfo` entries, plus an optional `locks`
/// file. The scan clamps `bounds` with [`FileOccupationScanBounds::hardened`],
/// polls `cancel` and the wall-clock budget between bounded units, verifies the
/// start token before and after each process's handle scan, and returns a typed
/// partial snapshot rather than an empty success when anything failed.
#[must_use]
pub fn scan_file_occupation_from_proc_root(
    proc_root: &Path,
    now_ms: u64,
    bounds: FileOccupationScanBounds,
    cancel: &FileOccupationCancelToken,
) -> FileOccupationSnapshot {
    let bounds = bounds.hardened();
    let started = Instant::now();
    let timeout = Duration::from_millis(bounds.timeout_ms);
    let mut summary = FileOccupationScanSummary {
        performed: true,
        root_state: DiagnosticEvidenceState::MissingObservation,
        status: FileOccupationScanStatus::Complete,
        ..FileOccupationScanSummary::default()
    };

    if let Some(status) = stop_status(cancel, started, timeout) {
        summary.status = status;
        return FileOccupationSnapshot {
            observed_at_ms: Some(now_ms),
            processes: Vec::new(),
            locks: FileLockInventory::default(),
            scan: summary,
        };
    }

    let locks = read_lock_inventory(proc_root);
    let entries = match fs::read_dir(proc_root) {
        Ok(entries) => entries,
        Err(error) => {
            summary.root_state = file_occupation_evidence_state_for_io_error(&error);
            return FileOccupationSnapshot {
                observed_at_ms: Some(now_ms),
                processes: Vec::new(),
                locks,
                scan: summary,
            };
        }
    };
    summary.root_state = DiagnosticEvidenceState::Observed;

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
    let total = pids.len();
    let keep = total.min(bounds.max_processes);
    if total > keep {
        summary.omitted_processes = (total - keep) as u64;
        summary.status = merge_status(summary.status, FileOccupationScanStatus::Truncated);
    }

    let mut processes = Vec::with_capacity(keep);
    for (index, pid) in pids.iter().copied().take(keep).enumerate() {
        if let Some(status) = stop_status(cancel, started, timeout) {
            summary.omitted_processes = summary
                .omitted_processes
                .saturating_add((keep - index) as u64);
            summary.status = merge_status(summary.status, status);
            break;
        }
        let observation = scan_process(
            proc_root,
            pid,
            &bounds,
            cancel,
            started,
            timeout,
            &mut summary,
        );
        summary.processes_scanned += 1;
        summary.handles_scanned += observation.handles.len();
        processes.push(observation);
        if summary.status == FileOccupationScanStatus::Cancelled
            || summary.status == FileOccupationScanStatus::TimedOut
        {
            summary.omitted_processes = summary
                .omitted_processes
                .saturating_add((keep - index - 1) as u64);
            break;
        }
    }

    FileOccupationSnapshot {
        observed_at_ms: Some(now_ms),
        processes,
        locks,
        scan: summary,
    }
}

/// Scan the live Linux `/proc` root with the bounded read-only provider.
#[cfg(target_os = "linux")]
#[must_use]
pub fn scan_live_file_occupation(
    now_ms: u64,
    bounds: FileOccupationScanBounds,
    cancel: &FileOccupationCancelToken,
) -> FileOccupationSnapshot {
    scan_file_occupation_from_proc_root(Path::new("/proc"), now_ms, bounds, cancel)
}

fn read_lock_inventory(proc_root: &Path) -> FileLockInventory {
    match fs::read_to_string(proc_root.join("locks")) {
        Ok(text) => FileLockInventory {
            state: DiagnosticEvidenceState::Observed,
            entries: parse_proc_locks(&text),
        },
        Err(error) => FileLockInventory {
            state: file_occupation_evidence_state_for_io_error(&error),
            entries: Vec::new(),
        },
    }
}

fn stop_status(
    cancel: &FileOccupationCancelToken,
    started: Instant,
    timeout: Duration,
) -> Option<FileOccupationScanStatus> {
    if cancel.is_cancelled() {
        Some(FileOccupationScanStatus::Cancelled)
    } else if started.elapsed() >= timeout {
        Some(FileOccupationScanStatus::TimedOut)
    } else {
        None
    }
}

fn merge_status(
    current: FileOccupationScanStatus,
    next: FileOccupationScanStatus,
) -> FileOccupationScanStatus {
    let rank = |status| match status {
        FileOccupationScanStatus::Complete => 0_u8,
        FileOccupationScanStatus::Truncated => 1,
        FileOccupationScanStatus::TimedOut => 2,
        FileOccupationScanStatus::Cancelled => 3,
    };
    if rank(next) > rank(current) {
        next
    } else {
        current
    }
}

fn scan_process(
    proc_root: &Path,
    pid: u32,
    bounds: &FileOccupationScanBounds,
    cancel: &FileOccupationCancelToken,
    started: Instant,
    timeout: Duration,
    summary: &mut FileOccupationScanSummary,
) -> ProcessFileObservation {
    let proc_dir = proc_root.join(pid.to_string());
    let stat_path = proc_dir.join("stat");
    let identity = match read_process_stat(&stat_path) {
        Ok((comm, start_token)) => {
            OccupationProcessIdentity::new(pid, Some(start_token), Some(comm))
        }
        Err(state) => {
            return ProcessFileObservation {
                identity: OccupationProcessIdentity::new(pid, None, None),
                mount: read_mount_view(proc_root, &proc_dir, pid),
                state,
                handles: Vec::new(),
                omitted_handles: 0,
            };
        }
    };
    let mount = read_mount_view(proc_root, &proc_dir, pid);
    let fd_dir = proc_dir.join("fd");
    let entries = match fs::read_dir(&fd_dir) {
        Ok(entries) => entries,
        Err(error) => {
            return ProcessFileObservation {
                identity,
                mount,
                state: file_occupation_evidence_state_for_io_error(&error),
                handles: Vec::new(),
                omitted_handles: 0,
            };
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
    let keep = total.min(bounds.max_handles_per_process);
    let omitted = (total - keep) as u64;
    if omitted > 0 {
        summary.omitted_handles = summary.omitted_handles.saturating_add(omitted);
        summary.status = merge_status(summary.status, FileOccupationScanStatus::Truncated);
    }

    let mut handles = Vec::with_capacity(keep);
    for (index, fd) in fds.iter().copied().take(keep).enumerate() {
        if let Some(status) = stop_status(cancel, started, timeout) {
            summary.omitted_handles = summary
                .omitted_handles
                .saturating_add((keep - index) as u64);
            summary.status = merge_status(summary.status, status);
            break;
        }
        let handle = OccupationHandle::FileDescriptor(fd);
        match fs::read_link(fd_dir.join(fd.to_string())) {
            Ok(target) => {
                let raw = target.to_string_lossy();
                if raw.chars().count() > bounds.max_path_chars {
                    summary.truncated_paths = summary.truncated_paths.saturating_add(1);
                    summary.status =
                        merge_status(summary.status, FileOccupationScanStatus::Truncated);
                    handles.push(FileHandleObservation {
                        handle,
                        state: DiagnosticEvidenceState::MissingObservation,
                        raw_target: None,
                        normalized_path: None,
                        ghost: false,
                        kind: OccupationTargetKind::Other,
                    });
                } else {
                    let parsed = parse_proc_fd_target(&raw);
                    handles.push(FileHandleObservation {
                        handle,
                        state: DiagnosticEvidenceState::Observed,
                        raw_target: Some(parsed.raw_target),
                        normalized_path: parsed.normalized_path,
                        ghost: parsed.ghost,
                        kind: parsed.kind,
                    });
                }
            }
            Err(error) => {
                handles.push(FileHandleObservation {
                    handle,
                    state: file_occupation_evidence_state_for_io_error(&error),
                    raw_target: None,
                    normalized_path: None,
                    ghost: false,
                    kind: OccupationTargetKind::Other,
                });
            }
        }
    }

    let start_token = identity.start_token;
    let post_state = match read_process_stat(&stat_path) {
        Ok((_, observed_token)) => {
            if Some(observed_token) == start_token {
                DiagnosticEvidenceState::Observed
            } else {
                DiagnosticEvidenceState::MissingObservation
            }
        }
        Err(state) => state,
    };
    if post_state != DiagnosticEvidenceState::Observed {
        return ProcessFileObservation {
            identity,
            mount,
            state: post_state,
            handles: Vec::new(),
            omitted_handles: omitted,
        };
    }

    ProcessFileObservation {
        identity,
        mount,
        state: DiagnosticEvidenceState::Observed,
        handles,
        omitted_handles: omitted,
    }
}

fn read_process_stat(stat_path: &Path) -> Result<(String, u64), DiagnosticEvidenceState> {
    let text = fs::read_to_string(stat_path)
        .map_err(|error| file_occupation_evidence_state_for_io_error(&error))?;
    parse_proc_stat_comm_and_start_token(&text).ok_or(DiagnosticEvidenceState::ExternalBlocked)
}

fn read_mount_view(proc_root: &Path, proc_dir: &Path, pid: u32) -> ProcessMountView {
    let namespace_inode = fs::read_link(proc_dir.join("ns/mnt"))
        .ok()
        .and_then(|target| parse_namespace_inode(&target.to_string_lossy()));
    let host_namespace_inode = if pid == 1 {
        namespace_inode
    } else {
        fs::read_link(proc_root.join("1/ns/mnt"))
            .ok()
            .and_then(|target| parse_namespace_inode(&target.to_string_lossy()))
    };
    let root_path = fs::read_link(proc_dir.join("root"))
        .ok()
        .map(|target| target.to_string_lossy().into_owned());
    let hint = fs::read_to_string(proc_dir.join("mountinfo"))
        .ok()
        .and_then(|text| parse_mountinfo_root_hint(&text));
    ProcessMountView {
        namespace_inode,
        host_namespace_inode,
        root_path,
        root_fs_type: hint.map(|value| value.fs_type),
    }
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_file_occupation_tests.rs"]
mod tests;
