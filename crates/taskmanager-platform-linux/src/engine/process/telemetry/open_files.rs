//! Open file descriptors of a process, read from `/proc/<pid>/fd`.
//!
//! Each `fd/N` directory entry is a symlink to the open target. The readlink
//! string is classified into a coarse [`OpenFileKind`] and also preserved
//! verbatim so the caller never loses information. Permission-denied on the
//! descriptor directory and a vanished process produce typed device states
//! rather than panics or fabricated zeros.

use std::collections::HashSet;
use std::path::Path;

use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::{
    EpollSubscription, KernelEventNotifier, KernelNotifierKind, OpenFileEntry, OpenFileKind,
    PipeDescriptor, PipeEndpointRole, PipePeerLink, ProcessOpenFiles, UdsPeerLink,
    UdsSocketDescriptor, is_device_node_target, pipe_descriptor_inode,
    pipe_endpoint_role_from_flags, resolve_pipe_peer_links, resolve_uds_peer_links,
    socket_descriptor_inode,
};

use super::{state_for_status, status_from_io_error};

/// Classify a `/proc/<pid>/fd/<n>` readlink target into a coarse kind.
///
/// `socket:[inode]` and `pipe:[inode]` are recognized by their kernel-assigned
/// prefixes; `anon_inode:*` targets remain [`OpenFileKind::Other`] here and are
/// refined by the owner's `resolved_kind`, while device node paths (`/dev/...`)
/// are collected as [`OpenFileKind::Device`]. Every other target (file path,
/// `/run/sock`, ...) is [`OpenFileKind::File`].
#[must_use]
pub fn classify_open_file_target(target: &str) -> OpenFileKind {
    if target.starts_with("socket:") {
        OpenFileKind::Socket
    } else if target.starts_with("pipe:") {
        OpenFileKind::Pipe
    } else if target.starts_with("anon_inode:") {
        OpenFileKind::Other
    } else if is_device_node_target(target) {
        OpenFileKind::Device
    } else {
        OpenFileKind::File
    }
}

/// Read every readable descriptor of `proc_dir` (`/proc/<pid>`) into a typed
/// open-files facet. Designed to be called from a collector that has already
/// pinned the process start-time token.
pub fn collect_open_files_from_proc_dir(proc_dir: &Path, now_ms: u64) -> ProcessOpenFiles {
    let fd_dir = proc_dir.join("fd");
    let entries = match std::fs::read_dir(&fd_dir) {
        Ok(entries) => entries,
        Err(error) => {
            return ProcessOpenFiles {
                state: state_for_status(status_from_io_error(&error), now_ms),
                ..ProcessOpenFiles::default()
            };
        }
    };

    let mut found = Vec::new();
    let mut notifiers = Vec::new();
    let mut epoll_subscriptions = Vec::new();
    let mut unreadable_count = 0_u32;
    for entry in entries.flatten() {
        let Some(fd) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            // Non-numeric fd directory entries are not real descriptors; skip.
            continue;
        };
        match std::fs::read_link(entry.path()) {
            Ok(target) => {
                let target = target.to_string_lossy().to_string();
                let deleted = target.ends_with(" (deleted)");
                let seals = if target.starts_with("/memfd:") {
                    read_memfd_seals(&proc_dir.join("fdinfo").join(fd.to_string()))
                } else {
                    None
                };
                let fdinfo_path = proc_dir.join("fdinfo").join(fd.to_string());
                if let Some(kind) = kernel_notifier_kind(&target) {
                    let notifier = read_kernel_notifier(&fdinfo_path, fd, kind);
                    notifiers.push(notifier);
                }
                if is_epoll_target(&target) {
                    epoll_subscriptions.extend(read_epoll_subscriptions(&fdinfo_path, fd));
                }
                found.push(OpenFileEntry {
                    fd,
                    kind: classify_open_file_target(&target),
                    target: Some(target),
                    deleted,
                    seals,
                });
            }
            Err(_error) => {
                // A single unreadable descriptor (commonly a privileged fd on a
                // non-root process, or a link that vanished between enumeration
                // and readlink) does not fail the whole facet; it is recorded
                // as an entry with an unknown target and counted as unreadable.
                unreadable_count += 1;
                found.push(OpenFileEntry {
                    fd,
                    kind: OpenFileKind::Other,
                    target: None,
                    deleted: false,
                    seals: None,
                });
            }
        }
    }

    // Ordering is part of the contract so downstream diffing is stable.
    found.sort_by_key(|entry| entry.fd);
    notifiers.sort_by_key(|notifier| notifier.fd);
    epoll_subscriptions
        .sort_by_key(|subscription| (subscription.epoll_fd, subscription.watched_fd));

    // The directory itself was readable, so the facet is Healthy even if some
    // individual descriptors were not (`unreadable_count` surfaces that).
    let pipe_peer_links = pipe_proc_root(proc_dir)
        .map(|(pid, proc_root)| collect_pipe_peer_links(proc_dir, pid, proc_root, &found))
        .unwrap_or_default();
    let uds_peer_links = pipe_proc_root(proc_dir)
        .map(|_| collect_uds_peer_links(&found))
        .unwrap_or_default();
    ProcessOpenFiles {
        state: state_for_status(DeviceStatus::Healthy, now_ms),
        entries: found,
        unreadable_count,
        notifiers,
        epoll_subscriptions,
        pipe_peer_links,
        uds_peer_links,
    }
}

fn collect_uds_peer_links(target_entries: &[OpenFileEntry]) -> Vec<UdsPeerLink> {
    let descriptors: Vec<UdsSocketDescriptor> = target_entries
        .iter()
        .filter_map(|entry| {
            let inode = socket_descriptor_inode(entry.target.as_deref()?)?;
            Some(UdsSocketDescriptor {
                fd: entry.fd,
                inode,
            })
        })
        .collect();
    if descriptors.is_empty() {
        return Vec::new();
    }
    let observations = super::uds_peers::read_unix_socket_observations();
    if observations.is_empty() {
        return Vec::new();
    }
    resolve_uds_peer_links(&descriptors, &observations)
}

fn pipe_proc_root(proc_dir: &Path) -> Option<(u32, &Path)> {
    let pid = proc_dir.file_name()?.to_str()?.parse::<u32>().ok()?;
    let proc_root = proc_dir.parent()?;
    (proc_root.file_name().and_then(|name| name.to_str()) == Some("proc"))
        .then_some((pid, proc_root))
}

fn read_pipe_endpoint_role(proc_dir: &Path, fd: u32) -> PipeEndpointRole {
    let path = proc_dir.join("fdinfo").join(fd.to_string());
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| parse_fd_open_flags(&text))
        .map_or(PipeEndpointRole::Unknown, pipe_endpoint_role_from_flags)
}

fn parse_fd_open_flags(text: &str) -> Option<u32> {
    text.lines().find_map(|line| {
        line.strip_prefix("flags:")
            .and_then(|value| u32::from_str_radix(value.trim(), 8).ok())
    })
}

fn collect_pipe_peer_links(
    proc_dir: &Path,
    pid: u32,
    proc_root: &Path,
    target_entries: &[OpenFileEntry],
) -> Vec<PipePeerLink> {
    let mut target_inodes = HashSet::new();
    let mut holders = Vec::new();
    for entry in target_entries {
        let Some(target) = entry.target.as_deref() else {
            continue;
        };
        let Some(inode) = pipe_descriptor_inode(target) else {
            continue;
        };
        target_inodes.insert(inode);
        holders.push(PipeDescriptor {
            pid,
            fd: entry.fd,
            inode,
            role: read_pipe_endpoint_role(proc_dir, entry.fd),
        });
    }
    if target_inodes.is_empty() {
        return Vec::new();
    }
    let Ok(processes) = std::fs::read_dir(proc_root) else {
        return resolve_pipe_peer_links(pid, &holders);
    };
    for process_entry in processes.flatten() {
        let Some(other_pid) = process_entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        if other_pid == pid {
            continue;
        }
        let other_dir = process_entry.path();
        let Ok(descriptors) = std::fs::read_dir(other_dir.join("fd")) else {
            continue;
        };
        for descriptor in descriptors.flatten() {
            let Some(fd) = descriptor
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
            else {
                continue;
            };
            let Ok(target) = std::fs::read_link(descriptor.path()) else {
                continue;
            };
            let Some(inode) = pipe_descriptor_inode(&target.to_string_lossy()) else {
                continue;
            };
            if !target_inodes.contains(&inode) {
                continue;
            }
            holders.push(PipeDescriptor {
                pid: other_pid,
                fd,
                inode,
                role: read_pipe_endpoint_role(&other_dir, fd),
            });
        }
    }
    resolve_pipe_peer_links(pid, &holders)
}

/// Identify which kernel asynchronous-notification primitive a verbatim
/// `/proc/<pid>/fd/<n>` target names, if any.
#[must_use]
pub fn kernel_notifier_kind(target: &str) -> Option<KernelNotifierKind> {
    if target == "anon_inode:[eventfd]" || target.starts_with("anon_inode:eventfd") {
        Some(KernelNotifierKind::Eventfd)
    } else if target == "anon_inode:[signalfd]" || target.starts_with("anon_inode:signalfd") {
        Some(KernelNotifierKind::Signalfd)
    } else if target == "anon_inode:[timerfd]" || target.starts_with("anon_inode:timerfd") {
        Some(KernelNotifierKind::Timerfd)
    } else {
        None
    }
}

/// Whether a verbatim `/proc/<pid>/fd/<n>` target names an epoll instance.
#[must_use]
pub fn is_epoll_target(target: &str) -> bool {
    target.starts_with("anon_inode:[eventpoll]") || target.starts_with("anon_inode:eventpoll")
}

/// Read every epoll(7) watch registered on one epoll descriptor from its
/// `fdinfo` block. A missing or unreadable file yields no subscriptions; a
/// present block with malformed watch lines yields the watches that parse
/// and skips the rest, never fabricating a watch the kernel did not emit.
fn read_epoll_subscriptions(path: &Path, epoll_fd: u32) -> Vec<EpollSubscription> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(_) => return Vec::new(),
    };
    let mut subscriptions = Vec::new();
    let mut watched_fd: Option<u32> = None;
    let mut events: Option<u32> = None;
    let mut data: Option<u64> = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("tfd:") {
            // A new watch starts; flush any partially-parsed watch first.
            if let Some(watched_fd) = watched_fd {
                push_watch(
                    &mut subscriptions,
                    epoll_fd,
                    watched_fd,
                    events.unwrap_or(0),
                    data,
                );
            }
            watched_fd = value.trim().parse::<u32>().ok();
            events = None;
            data = None;
        } else if let Some(value) = line.strip_prefix("events:") {
            let hex = value.trim().strip_prefix("0x").unwrap_or(value.trim());
            events = u32::from_str_radix(hex, 16).ok();
        } else if let Some(value) = line.strip_prefix("data:") {
            data = value.trim().parse::<u64>().ok();
        }
    }
    if let Some(watched_fd) = watched_fd {
        push_watch(
            &mut subscriptions,
            epoll_fd,
            watched_fd,
            events.unwrap_or(0),
            data,
        );
    }
    subscriptions
}

fn push_watch(
    subscriptions: &mut Vec<EpollSubscription>,
    epoll_fd: u32,
    watched_fd: u32,
    events: u32,
    data: Option<u64>,
) {
    subscriptions.push(EpollSubscription {
        epoll_fd,
        watched_fd,
        events,
        data,
    });
}

/// Read one notifier descriptor's `fdinfo` and fold its typed details.
/// An unreadable file still yields the typed notifier kind with every
/// counter absent, so the binding stays visible without fabricated values.
fn read_kernel_notifier(path: &Path, fd: u32, kind: KernelNotifierKind) -> KernelEventNotifier {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut notifier = KernelEventNotifier {
        fd,
        kind,
        eventfd_count: None,
        eventfd_semaphore: None,
        signal_mask: None,
        timer_clock_id: None,
    };
    match kind {
        KernelNotifierKind::Eventfd => {
            notifier.eventfd_count = parse_fdinfo_hex_u64(&text, "eventfd-count:");
            notifier.eventfd_semaphore = parse_fdinfo_bool(&text, "eventfd-semaphore:");
        }
        KernelNotifierKind::Signalfd => {
            notifier.signal_mask = parse_fdinfo_hex_u64(&text, "sigmask:");
        }
        KernelNotifierKind::Timerfd => {
            notifier.timer_clock_id = parse_fdinfo_i32(&text, "clockid:");
        }
    }
    notifier
}

/// Parse one decimal `key: value` line from `fdinfo`.
fn parse_fdinfo_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        line.strip_prefix(key)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
    })
}

fn parse_fdinfo_hex_u64(text: &str, key: &str) -> Option<u64> {
    let value = parse_fdinfo_value(text, key)?;
    let hex = value.strip_prefix("0x").unwrap_or(value);
    u64::from_str_radix(hex, 16).ok()
}

fn parse_fdinfo_bool(text: &str, key: &str) -> Option<bool> {
    match parse_fdinfo_value(text, key)? {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

fn parse_fdinfo_i32(text: &str, key: &str) -> Option<i32> {
    parse_fdinfo_value(text, key)?.parse().ok()
}

/// Read the `seals:` mask from one memfd descriptor's fdinfo.
/// Absent, unreadable, or malformed text yields `None`.
fn read_memfd_seals(fdinfo_path: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(fdinfo_path).ok()?;
    parse_memfd_seals(&text)
}

fn parse_memfd_seals(text: &str) -> Option<u32> {
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("seals:") {
            let value = value.trim();
            let hex = value.strip_prefix("0x").unwrap_or(value);
            return u32::from_str_radix(hex, 16).ok();
        }
    }
    None
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_open_files_tests.rs"]
mod tests;
