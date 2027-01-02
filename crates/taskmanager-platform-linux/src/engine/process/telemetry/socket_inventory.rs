//! Linux bounded system-wide socket-inventory scanner (DIAG-0904).
//!
//! Builds the provider-neutral [`PortBrowserSnapshot`] from read-only procfs
//! reads: host socket tables, per-process socket fd ownership, and a bounded
//! fallback to a process's own network namespace tables when an owned inode is
//! absent from the host tables. The scanner never closes a socket, signals a
//! process, spawns an external command, or writes to the filesystem. Every
//! unreadable source, timeout, or bound truncation is carried as a typed
//! non-healthy state so queries never turn an incomplete scan into a confirmed
//! empty result.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::core::metrics::ListeningSocket;
use taskforest_core::{
    ConnectionAddressFamily, ConnectionState, ConnectionTransport, FailureKind,
    HostListenerInventory, PortBrowserSnapshot, ProcessConnection, ProcessIdentity,
    ProcessNetworkSnapshot, ProcessSocketInventory, SocketInventoryScanBounds,
};

use taskmanager_socket_control::parse_socket_inode_target;

use super::file_occupation::parse_proc_stat_comm_and_start_token;
use super::network::{parse_local_socket_table, parse_socket_table};
use super::{state_for_status, status_from_io_error};

const INET_TABLES: [(&str, ConnectionTransport, ConnectionAddressFamily); 4] = [
    (
        "tcp",
        ConnectionTransport::Tcp,
        ConnectionAddressFamily::Ipv4,
    ),
    (
        "tcp6",
        ConnectionTransport::Tcp,
        ConnectionAddressFamily::Ipv6,
    ),
    (
        "udp",
        ConnectionTransport::Udp,
        ConnectionAddressFamily::Ipv4,
    ),
    (
        "udp6",
        ConnectionTransport::Udp,
        ConnectionAddressFamily::Ipv6,
    ),
];

/// Read-only procfs seam so deterministic fixtures can supply fd targets
/// without depending on filesystem-specific symlink storage.
trait ProcFs {
    fn read_to_string(&self, path: &Path) -> io::Result<String>;
    fn read_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>>;
    fn read_link(&self, path: &Path) -> io::Result<PathBuf>;
}

struct RealProcFs;

impl ProcFs for RealProcFs {
    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        fs::read_to_string(path)
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        fs::read_dir(path)?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect()
    }

    fn read_link(&self, path: &Path) -> io::Result<PathBuf> {
        fs::read_link(path)
    }
}

struct TableRead {
    connections: HashMap<u64, ProcessConnection>,
    listeners: Vec<ProcessConnection>,
    inet_status: DeviceStatus,
    unix_status: DeviceStatus,
}

impl TableRead {
    fn status(&self) -> DeviceStatus {
        merge_status(self.inet_status, self.unix_status)
    }
}

fn merge_status(current: DeviceStatus, next: DeviceStatus) -> DeviceStatus {
    if next.severity() > current.severity() {
        next
    } else {
        current
    }
}

fn read_socket_tables(proc_fs: &dyn ProcFs, net_dir: &Path, collect_listeners: bool) -> TableRead {
    let mut connections = HashMap::new();
    let mut listeners = Vec::new();
    let mut readable_inet = 0_u8;
    let mut denied_inet = false;
    let mut unavailable_inet = false;
    for (file, transport, family) in INET_TABLES {
        match proc_fs.read_to_string(&net_dir.join(file)) {
            Ok(text) => {
                readable_inet = readable_inet.saturating_add(1);
                for connection in parse_socket_table(&text, transport, family) {
                    if collect_listeners && is_host_listener(&connection) {
                        listeners.push(connection.clone());
                    }
                    if let Some(inode) = connection
                        .provider_key
                        .as_ref()
                        .and_then(|key| key.as_numeric())
                    {
                        connections.insert(inode, connection);
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                denied_inet = true;
            }
            Err(_) => unavailable_inet = true,
        }
    }
    let inet_status = if denied_inet {
        DeviceStatus::PermissionDenied
    } else if unavailable_inet || readable_inet < INET_TABLES.len() as u8 {
        DeviceStatus::Stale
    } else {
        DeviceStatus::Healthy
    };
    let unix_status = match proc_fs.read_to_string(&net_dir.join("unix")) {
        Ok(text) => {
            for connection in parse_local_socket_table(&text) {
                if let Some(inode) = connection
                    .provider_key
                    .as_ref()
                    .and_then(|key| key.as_numeric())
                {
                    connections.insert(inode, connection);
                }
            }
            DeviceStatus::Healthy
        }
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            DeviceStatus::PermissionDenied
        }
        Err(_) => DeviceStatus::Stale,
    };
    TableRead {
        connections,
        listeners,
        inet_status,
        unix_status,
    }
}

fn is_host_listener(connection: &ProcessConnection) -> bool {
    match connection.transport {
        ConnectionTransport::Tcp => connection.state == ConnectionState::Listen,
        ConnectionTransport::Udp => {
            connection.state == ConnectionState::Unconnected
                && connection.remote.as_socket_addr().is_some_and(|address| {
                    address == SocketAddr::new(address.ip(), 0) && address.ip().is_unspecified()
                })
        }
        _ => false,
    }
}

/// Bounded socket-inventory scan over a procfs-shaped fixture or live root.
///
/// `proc_root` must contain a `net/` directory with the socket tables and
/// numeric process directories with `stat` and `fd` entries. The caller's
/// bounds are clamped with [`SocketInventoryScanBounds::hardened`] before any
/// read. Processes omitted by the process bound, socket rows dropped by the
/// socket bound, or work stopped by the wall-clock budget downgrade the host
/// listener source to a typed non-healthy state so the shared query projection
/// reports partial availability instead of a confirmed no-match.
#[must_use]
pub fn scan_socket_inventory_from_proc_root(
    proc_root: &Path,
    now_ms: u64,
    bounds: SocketInventoryScanBounds,
) -> PortBrowserSnapshot {
    scan_socket_inventory_with(&RealProcFs, proc_root, now_ms, bounds)
}

fn scan_socket_inventory_with(
    proc_fs: &dyn ProcFs,
    proc_root: &Path,
    now_ms: u64,
    bounds: SocketInventoryScanBounds,
) -> PortBrowserSnapshot {
    let bounds = bounds.hardened();
    let started = Instant::now();
    let timeout = Duration::from_millis(bounds.timeout_ms);
    let entries = match proc_fs.read_dir(proc_root) {
        Ok(entries) => entries,
        Err(error) => {
            return PortBrowserSnapshot {
                observed_at_ms: Some(now_ms),
                processes: Vec::new(),
                host_listeners: Some(HostListenerInventory {
                    state: state_for_status(status_from_io_error(&error), now_ms),
                    listeners: Vec::new(),
                }),
            };
        }
    };

    let host_tables = read_socket_tables(proc_fs, &proc_root.join("net"), true);
    let mut pids: Vec<u32> = entries
        .iter()
        .filter_map(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.parse::<u32>().ok())
        })
        .collect();
    pids.sort_unstable();
    pids.dedup();
    let total = pids.len();
    let keep = total.min(bounds.max_processes);
    let mut truncated = total > keep;

    let mut processes = Vec::with_capacity(keep);
    let mut owner_by_inode: HashMap<u64, (u32, Option<String>)> = HashMap::new();
    let mut retained_sockets = 0_usize;

    for (index, pid) in pids.iter().copied().take(keep).enumerate() {
        if timeout_reached(started, timeout) {
            truncated = true;
            break;
        }
        let proc_dir = proc_root.join(pid.to_string());
        let stat_result = proc_fs.read_to_string(&proc_dir.join("stat"));
        let (process_name, start_token, mut state) = match stat_result {
            Ok(text) => match parse_proc_stat_comm_and_start_token(&text) {
                Some((comm, start_token)) => (Some(comm), start_token, DeviceStatus::Healthy),
                None => (None, 0, DeviceStatus::Stale),
            },
            Err(error) => (None, 0, status_from_io_error(&error)),
        };
        let mut connections = Vec::new();
        if state == DeviceStatus::Healthy {
            match proc_fs.read_dir(&proc_dir.join("fd")) {
                Ok(entries) => {
                    let mut inodes = Vec::new();
                    for path in entries {
                        if timeout_reached(started, timeout) {
                            truncated = true;
                            state = merge_status(state, DeviceStatus::Stale);
                            break;
                        }
                        if let Ok(target) = proc_fs.read_link(&path)
                            && let Some(inode) =
                                parse_socket_inode_target(&target.to_string_lossy())
                        {
                            inodes.push(inode);
                        }
                    }
                    inodes.sort_unstable();
                    inodes.dedup();
                    if inodes.len() > bounds.max_sockets {
                        inodes.truncate(bounds.max_sockets);
                        truncated = true;
                        state = merge_status(state, DeviceStatus::Stale);
                    }
                    for inode in &inodes {
                        owner_by_inode
                            .entry(*inode)
                            .or_insert_with(|| (pid, process_name.clone()));
                    }
                    let mut unmatched = Vec::new();
                    for inode in &inodes {
                        if let Some(connection) = host_tables.connections.get(inode) {
                            connections.push(connection.clone());
                        } else {
                            unmatched.push(*inode);
                        }
                    }
                    if !unmatched.is_empty() {
                        let process_tables =
                            read_socket_tables(proc_fs, &proc_dir.join("net"), false);
                        state = merge_status(state, process_tables.status());
                        for inode in unmatched {
                            if let Some(connection) = process_tables.connections.get(&inode) {
                                connections.push(connection.clone());
                            } else {
                                state = merge_status(state, DeviceStatus::Stale);
                            }
                        }
                    }
                }
                Err(error) => state = merge_status(state, status_from_io_error(&error)),
            }
        }
        connections.sort_by_key(connection_sort_key);
        let remaining = bounds.max_sockets.saturating_sub(retained_sockets);
        if connections.len() > remaining {
            connections.truncate(remaining);
            truncated = true;
            state = merge_status(state, DeviceStatus::Stale);
        }
        retained_sockets = retained_sockets.saturating_add(connections.len());
        let network = ProcessNetworkSnapshot {
            state: state_for_status(state, now_ms),
            connections,
            rx_bytes_per_sec: None,
            tx_bytes_per_sec: None,
            traffic_state: state_for_status(DeviceStatus::Unsupported, now_ms),
            traffic_failure: Some(FailureKind::Unsupported),
            traffic_provider: None,
            connection_counters: None,
        };
        processes.push(ProcessSocketInventory {
            identity: ProcessIdentity { pid, start_token },
            process_name,
            service: None,
            container: None,
            network,
        });
        if timeout_reached(started, timeout) && index + 1 < keep {
            truncated = true;
            break;
        }
    }

    let mut host_status = host_tables.status();
    if truncated {
        host_status = merge_status(host_status, DeviceStatus::Stale);
    }
    let mut listeners: Vec<ListeningSocket> = host_tables
        .listeners
        .iter()
        .map(|connection| {
            let owner = connection
                .provider_key
                .as_ref()
                .and_then(|key| key.as_numeric())
                .and_then(|inode| owner_by_inode.get(&inode));
            ListeningSocket {
                transport: connection.transport.clone(),
                family: connection.family.clone(),
                local: connection.local.clone(),
                pid: owner.map(|(pid, _)| *pid),
                process_name: owner.and_then(|(_, name)| name.clone()),
            }
        })
        .collect();
    listeners.sort_by_key(listener_sort_key);
    let remaining = bounds.max_sockets.saturating_sub(retained_sockets);
    if listeners.len() > remaining {
        listeners.truncate(remaining);
        host_status = merge_status(host_status, DeviceStatus::Stale);
    }
    PortBrowserSnapshot {
        observed_at_ms: Some(now_ms),
        processes,
        host_listeners: Some(HostListenerInventory {
            state: state_for_status(host_status, now_ms),
            listeners,
        }),
    }
}

/// Scan the live Linux `/proc` root with the bounded read-only provider.
#[cfg(target_os = "linux")]
#[must_use]
pub fn scan_live_socket_inventory(
    now_ms: u64,
    bounds: SocketInventoryScanBounds,
) -> PortBrowserSnapshot {
    scan_socket_inventory_from_proc_root(Path::new("/proc"), now_ms, bounds)
}

fn timeout_reached(started: Instant, timeout: Duration) -> bool {
    started.elapsed() >= timeout
}

fn connection_sort_key(connection: &ProcessConnection) -> (u8, u8, u64) {
    let transport = match connection.transport {
        ConnectionTransport::Tcp => 0,
        ConnectionTransport::Udp => 1,
        ConnectionTransport::Sctp => 2,
        ConnectionTransport::Local => 3,
        ConnectionTransport::Other(_) => 4,
    };
    let family = match connection.family {
        ConnectionAddressFamily::Ipv4 => 0,
        ConnectionAddressFamily::Ipv6 => 1,
        ConnectionAddressFamily::Local => 2,
        ConnectionAddressFamily::Unspecified => 3,
        ConnectionAddressFamily::Other(_) => 4,
    };
    let inode = connection
        .provider_key
        .as_ref()
        .and_then(|key| key.as_numeric())
        .unwrap_or(0);
    (transport, family, inode)
}

fn listener_sort_key(socket: &ListeningSocket) -> (u8, u16, Option<u32>) {
    let transport = match socket.transport {
        ConnectionTransport::Tcp => 0,
        ConnectionTransport::Udp => 1,
        _ => 2,
    };
    let port = socket
        .local
        .as_socket_addr()
        .map_or(0, |address| address.port());
    (transport, port, socket.pid)
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_socket_inventory_tests.rs"]
mod tests;
