//! Per-process open file descriptors as a typed insight facet.
//!
//! Mirrors the connection/isolation facets: every field is a fact procfs can
//! prove, and absent information stays `None` rather than being fabricated.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::core::device_state::DeviceState;

use super::pipe_peers::PipePeerLink;
use super::uds_peers::UdsPeerLink;

/// Coarse classification of an open file-descriptor target.
///
/// Derived solely from the readlink of `/proc/<pid>/fd/<n>`; the raw target
/// string is preserved verbatim on [`OpenFileEntry::target`] so a caller never
/// loses information to the classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenFileKind {
    /// A path-like target (file, directory, ...) that is neither a
    /// kernel socket nor a pipe.
    File,
    /// A kernel socket identified by inode, e.g. `socket:[12345]`.
    Socket,
    /// An anonymous or named pipe identified by inode, e.g. `pipe:[12345]`.
    Pipe,
    /// A directory descriptor.
    Directory,
    /// A character or block device node, e.g. `/dev/dri/*`, `/dev/null`.
    Device,
    /// An epoll instance descriptor (`anon_inode:[eventpoll]`).
    Epoll,
    /// An eventfd notification primitive (`anon_inode:[eventfd]`).
    Eventfd,
    /// A signalfd descriptor (`anon_inode:[signalfd]`).
    Signalfd,
    /// A timerfd descriptor (`anon_inode:[timerfd]`).
    Timerfd,
    /// A pidfd process descriptor (`anon_inode:[pidfd]`).
    Pidfd,
    /// An anonymous memory file descriptor (`memfd:*`).
    Memfd,
    /// Any other, currently unclassifiable target.
    Other,
}

impl OpenFileKind {
    /// Returns a static string representation of this kind.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Socket => "socket",
            Self::Pipe => "pipe",
            Self::Directory => "directory",
            Self::Device => "device",
            Self::Epoll => "epoll",
            Self::Eventfd => "eventfd",
            Self::Signalfd => "signalfd",
            Self::Timerfd => "timerfd",
            Self::Pidfd => "pidfd",
            Self::Memfd => "memfd",
            Self::Other => "other",
        }
    }

    /// Returns `true` if this kind represents a socket.
    #[must_use]
    pub const fn is_socket(&self) -> bool {
        matches!(self, Self::Socket)
    }

    /// Returns `true` if this kind represents a pipe.
    #[must_use]
    pub const fn is_pipe(&self) -> bool {
        matches!(self, Self::Pipe)
    }

    /// Returns `true` if this kind represents an eventfd primitive.
    #[must_use]
    pub const fn is_eventfd(&self) -> bool {
        matches!(self, Self::Eventfd)
    }

    /// Returns `true` if this kind represents a regular file or path-like descriptor.
    #[must_use]
    pub const fn is_regular_file(&self) -> bool {
        matches!(self, Self::File)
    }

    /// Alias for [`Self::is_regular_file`].
    #[must_use]
    pub const fn is_file(&self) -> bool {
        self.is_regular_file()
    }

    /// Returns `true` if this kind represents a directory descriptor.
    #[must_use]
    pub const fn is_directory(&self) -> bool {
        matches!(self, Self::Directory)
    }

    /// Returns `true` if this kind represents a character or block device.
    #[must_use]
    pub const fn is_device(&self) -> bool {
        matches!(self, Self::Device)
    }

    /// Returns `true` if this kind represents an epoll instance.
    #[must_use]
    pub const fn is_epoll(&self) -> bool {
        matches!(self, Self::Epoll)
    }

    /// Returns `true` if this kind represents a signalfd descriptor.
    #[must_use]
    pub const fn is_signalfd(&self) -> bool {
        matches!(self, Self::Signalfd)
    }

    /// Returns `true` if this kind represents a timerfd descriptor.
    #[must_use]
    pub const fn is_timerfd(&self) -> bool {
        matches!(self, Self::Timerfd)
    }

    /// Returns `true` if this kind represents a pidfd process descriptor.
    #[must_use]
    pub const fn is_pidfd(&self) -> bool {
        matches!(self, Self::Pidfd)
    }

    /// Returns `true` if this kind represents an anonymous memory file (`memfd`).
    #[must_use]
    pub const fn is_memfd(&self) -> bool {
        matches!(self, Self::Memfd)
    }

    /// Returns `true` if this kind represents an unclassified target.
    #[must_use]
    pub const fn is_other(&self) -> bool {
        matches!(self, Self::Other)
    }
}

impl fmt::Display for OpenFileKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Coarse class of a character or block device node handle.
///
/// Derived from the verbatim device target path (`/dev/...`); the class is
/// only meaningful when the descriptor resolves to [`OpenFileKind::Device`].
/// An unknown device node stays [`Self::Other`], never a guessed class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceNodeClass {
    /// GPU primary/compute node (`/dev/dri/card*`, `/dev/nvidia*`, `/dev/kfd`).
    Gpu,
    /// Hardware acceleration render node (`/dev/dri/renderD*`, `/dev/accel/*`).
    Acceleration,
    /// Virtualization device (`/dev/kvm`, `/dev/vfio/*`, `/dev/vhost-*`).
    Virtualization,
    /// Input device (`/dev/input/*`, `/dev/uinput`).
    Input,
    /// Block storage device (`/dev/sd*`, `/dev/nvme*`, `/dev/dm-*`, ...).
    Storage,
    /// Terminal device (`/dev/tty*`, `/dev/pts/*`, `/dev/console`).
    Tty,
    /// Audio device (`/dev/snd/*`).
    Sound,
    /// Network device (`/dev/net/*`).
    Network,
    /// Any other device node (for example `/dev/null`).
    Other,
}

impl DeviceNodeClass {
    /// Stable machine name for the device class.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gpu => "gpu",
            Self::Acceleration => "acceleration",
            Self::Virtualization => "virtualization",
            Self::Input => "input",
            Self::Storage => "storage",
            Self::Tty => "tty",
            Self::Sound => "sound",
            Self::Network => "network",
            Self::Other => "other",
        }
    }

    /// Returns `true` for GPU nodes.
    #[must_use]
    pub const fn is_gpu(self) -> bool {
        matches!(self, Self::Gpu)
    }

    /// Returns `true` for hardware-acceleration nodes.
    #[must_use]
    pub const fn is_acceleration(self) -> bool {
        matches!(self, Self::Acceleration)
    }

    /// Returns `true` for virtualization nodes.
    #[must_use]
    pub const fn is_virtualization(self) -> bool {
        matches!(self, Self::Virtualization)
    }
}

impl fmt::Display for DeviceNodeClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Returns `true` when `target` names a Linux device node path.
///
/// Pseudo-filesystems mounted below `/dev` (`/dev/shm`, `/dev/mqueue`,
/// `/dev/hugepages`) hold regular files and IPC objects, not device nodes,
/// so they stay excluded. A trailing ` (deleted)` marker is ignored so a
/// removed-but-held node keeps its device classification.
#[must_use]
pub fn is_device_node_target(target: &str) -> bool {
    let target = target.strip_suffix(" (deleted)").unwrap_or(target);
    if !target.starts_with("/dev/") || target.len() == "/dev/".len() {
        return false;
    }
    let rest = &target["/dev/".len()..];
    !["shm/", "mqueue/", "hugepages/"]
        .iter()
        .any(|prefix| rest.starts_with(prefix))
}

/// Classify a device node path into its coarse [`DeviceNodeClass`].
///
/// Returns `None` when `target` is not a device node path. The caller decides
/// whether an `Other` class is worth rendering.
#[must_use]
pub fn classify_device_node_target(target: &str) -> Option<DeviceNodeClass> {
    if !is_device_node_target(target) {
        return None;
    }
    let target = target.strip_suffix(" (deleted)").unwrap_or(target);
    let class = if target.starts_with("/dev/dri/card")
        || target.starts_with("/dev/dri/by-path/") && target.ends_with("-card")
        || target.starts_with("/dev/nvidia")
        || target == "/dev/kfd"
    {
        DeviceNodeClass::Gpu
    } else if target.starts_with("/dev/dri/renderD")
        || target.starts_with("/dev/dri/by-path/") && target.ends_with("-render")
        || target.starts_with("/dev/accel/")
    {
        DeviceNodeClass::Acceleration
    } else if target == "/dev/kvm"
        || target.starts_with("/dev/vfio/")
        || target.starts_with("/dev/vhost-")
        || target.starts_with("/dev/xen/")
    {
        DeviceNodeClass::Virtualization
    } else if target.starts_with("/dev/input/") || target == "/dev/uinput" {
        DeviceNodeClass::Input
    } else if target.starts_with("/dev/snd/") {
        DeviceNodeClass::Sound
    } else if target.starts_with("/dev/net/") {
        DeviceNodeClass::Network
    } else if target.starts_with("/dev/tty")
        || target.starts_with("/dev/pts/")
        || target == "/dev/console"
        || target == "/dev/ptmx"
    {
        DeviceNodeClass::Tty
    } else if target.starts_with("/dev/sd")
        || target.starts_with("/dev/nvme")
        || target.starts_with("/dev/vd")
        || target.starts_with("/dev/loop")
        || target.starts_with("/dev/dm-")
        || target.starts_with("/dev/mapper/")
        || target.starts_with("/dev/md")
        || target.starts_with("/dev/mmcblk")
        || target.starts_with("/dev/sr")
        || target.starts_with("/dev/hd")
        || target.starts_with("/dev/xvd")
        || target.starts_with("/dev/disk/")
    {
        DeviceNodeClass::Storage
    } else {
        DeviceNodeClass::Other
    };
    Some(class)
}

/// One open file descriptor belonging to a process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenFileEntry {
    /// The file descriptor number (e.g. `0`, `1`, `2`, ...).
    pub fd: u32,
    /// Coarse target classification.
    pub kind: OpenFileKind,
    /// Verbatim readlink target (e.g. `/dev/null`, `socket:[12345]`).
    /// `None` only when the descriptor exists but its target could not be read
    /// (for example the link vanished between enumeration and readlink).
    pub target: Option<String>,
    /// Whether the file was unlinked from disk while held by this descriptor (`(deleted)`).
    #[serde(default)]
    pub deleted: bool,
    /// Active `F_SEAL_*` bitmask for anonymous memory files
    /// (`/memfd:*` targets), decoded from `fdinfo` seals. `None`
    /// when the descriptor is not a memfd or its seals could not
    /// be read — never a fabricated zero mask.
    #[serde(default)]
    pub seals: Option<u32>,
}

/// Convenience alias for [`OpenFileEntry`] consistent with `ProcessItem` / `ServiceItem` naming conventions.
pub type OpenFileItem = OpenFileEntry;

impl OpenFileEntry {
    /// Creates a new open file entry.
    #[must_use]
    pub const fn new(fd: u32, kind: OpenFileKind, target: Option<String>, deleted: bool) -> Self {
        Self {
            fd,
            kind,
            target,
            deleted,
            seals: None,
        }
    }

    /// Returns `true` if this descriptor represents a socket.
    ///
    /// Recognizes sockets by either their classified [`OpenFileKind::Socket`]
    /// or a verbatim target prefix matching `socket:[`.
    #[must_use]
    pub fn is_socket(&self) -> bool {
        self.kind.is_socket()
            || self
                .target
                .as_deref()
                .is_some_and(|t| t.starts_with("socket:"))
    }

    /// Returns `true` if this descriptor represents a pipe (FIFO or anonymous pipe).
    ///
    /// Recognizes pipes by either their classified [`OpenFileKind::Pipe`]
    /// or a verbatim target prefix matching `pipe:[` or `FIFO:`.
    #[must_use]
    pub fn is_pipe(&self) -> bool {
        self.kind.is_pipe()
            || self
                .target
                .as_deref()
                .is_some_and(|t| t.starts_with("pipe:") || t.starts_with("FIFO:"))
    }

    /// Returns `true` if this descriptor represents an eventfd notification primitive.
    ///
    /// Recognizes eventfds by either their classified [`OpenFileKind::Eventfd`]
    /// or an anonymous inode target matching `anon_inode:[eventfd]` or `anon_inode:eventfd`.
    #[must_use]
    pub fn is_eventfd(&self) -> bool {
        self.kind.is_eventfd()
            || self.target.as_deref().is_some_and(|t| {
                t == "anon_inode:[eventfd]"
                    || t == "anon_inode:eventfd"
                    || t.starts_with("anon_inode:[eventfd]")
                    || t.starts_with("anon_inode:eventfd")
            })
    }

    /// Returns `true` if this descriptor represents a regular file on disk.
    ///
    /// Returns `true` when [`OpenFileKind::File`] is present and the descriptor is
    /// neither a socket, pipe, eventfd, nor a device node path.
    #[must_use]
    pub fn is_regular_file(&self) -> bool {
        if self.is_socket() || self.is_pipe() || self.is_eventfd() || self.is_device_node() {
            return false;
        }
        self.kind.is_regular_file()
    }

    /// Alias for [`Self::is_regular_file`].
    #[must_use]
    pub fn is_file(&self) -> bool {
        self.is_regular_file()
    }

    /// Returns `true` if this descriptor represents a directory.
    #[must_use]
    pub fn is_directory(&self) -> bool {
        self.kind.is_directory()
    }

    /// Returns `true` if this descriptor represents a character or block device.
    #[must_use]
    pub fn is_device(&self) -> bool {
        self.kind.is_device() || self.is_device_node()
    }

    /// Returns `true` when the verbatim target names a device node path.
    #[must_use]
    pub fn is_device_node(&self) -> bool {
        self.target.as_deref().is_some_and(is_device_node_target)
    }

    /// Returns the coarse device class when this descriptor is a device node.
    ///
    /// A non-device descriptor (or an unreadable target) returns `None`; a
    /// device node with an unrecognized path returns [`DeviceNodeClass::Other`].
    #[must_use]
    pub fn device_class(&self) -> Option<DeviceNodeClass> {
        let target = self.target.as_deref()?;
        if !self.is_device() {
            return None;
        }
        classify_device_node_target(target)
    }

    /// Returns `true` if this descriptor represents an epoll instance.
    #[must_use]
    pub fn is_epoll(&self) -> bool {
        self.kind.is_epoll()
            || self.target.as_deref().is_some_and(|t| {
                t.starts_with("anon_inode:[eventpoll]") || t.starts_with("anon_inode:eventpoll")
            })
    }

    /// Returns `true` if this descriptor represents a signalfd descriptor.
    #[must_use]
    pub fn is_signalfd(&self) -> bool {
        self.kind.is_signalfd()
            || self.target.as_deref().is_some_and(|t| {
                t.starts_with("anon_inode:[signalfd]") || t.starts_with("anon_inode:signalfd")
            })
    }

    /// Returns `true` if this descriptor represents a timerfd descriptor.
    #[must_use]
    pub fn is_timerfd(&self) -> bool {
        self.kind.is_timerfd()
            || self.target.as_deref().is_some_and(|t| {
                t.starts_with("anon_inode:[timerfd]") || t.starts_with("anon_inode:timerfd")
            })
    }

    /// Returns `true` if this descriptor represents a pidfd process descriptor.
    #[must_use]
    pub fn is_pidfd(&self) -> bool {
        self.kind.is_pidfd()
            || self.target.as_deref().is_some_and(|t| {
                t.starts_with("anon_inode:[pidfd]") || t.starts_with("anon_inode:pidfd")
            })
    }

    /// Returns `true` if this descriptor represents an anonymous memory file (`memfd`).
    #[must_use]
    pub fn is_memfd(&self) -> bool {
        self.kind.is_memfd()
            || self
                .target
                .as_deref()
                .is_some_and(|t| t.starts_with("memfd:") || t.starts_with("anon_inode:memfd"))
    }

    /// Resolves the fine-grained [`OpenFileKind`], promoting anonymous kernel primitives
    /// (such as `anon_inode:[eventfd]`) that may have been coarsely collected as
    /// [`OpenFileKind::Other`].
    #[must_use]
    pub fn resolved_kind(&self) -> OpenFileKind {
        if self.is_socket() {
            OpenFileKind::Socket
        } else if self.is_pipe() {
            OpenFileKind::Pipe
        } else if self.is_eventfd() {
            OpenFileKind::Eventfd
        } else if self.is_epoll() {
            OpenFileKind::Epoll
        } else if self.is_signalfd() {
            OpenFileKind::Signalfd
        } else if self.is_timerfd() {
            OpenFileKind::Timerfd
        } else if self.is_pidfd() {
            OpenFileKind::Pidfd
        } else if self.is_memfd() {
            OpenFileKind::Memfd
        } else if self.is_device_node() {
            OpenFileKind::Device
        } else {
            self.kind
        }
    }

    /// Returns the target string or `fallback` if unreadable.
    #[must_use]
    pub fn target_or<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.target.as_deref().unwrap_or(fallback)
    }
}

/// The kind of kernel asynchronous-notification primitive one open
/// descriptor carries.
///
/// Only the three anonymous-inode notification primitives the unprivileged
/// procfs layer can observe are enumerated; anything else is an
/// [`OpenFileKind`] the caller classifies separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelNotifierKind {
    /// `anon_inode:[eventfd]` / `eventfd(2)`: a wait/set-one counter.
    Eventfd,
    /// `anon_inode:[signalfd]` / `signalfd(2)`: a signal delivery mask.
    Signalfd,
    /// `anon_inode:[timerfd]` / `timerfd_create(2)`: a timer clock.
    Timerfd,
}

impl KernelNotifierKind {
    /// Stable machine name for the notifier kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Eventfd => "eventfd",
            Self::Signalfd => "signalfd",
            Self::Timerfd => "timerfd",
        }
    }
}

/// The typed facts the kernel's `fdinfo` exposes for one open
/// asynchronous-notification descriptor.
///
/// Each counter is independently optional: a kernel or a restricted procfs
/// mount that hides a counter leaves it `None` rather than fabricating a
/// zero or a failed facet. `fd` is the descriptor that owns the notifier so
/// the projection can cross-reference the open-file inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelEventNotifier {
    /// The file descriptor the notifier is bound to.
    pub fd: u32,
    /// Which notification primitive this descriptor is.
    pub kind: KernelNotifierKind,
    /// `eventfd(2)` read/write counter (`eventfd-count` in `fdinfo`).
    #[serde(default)]
    pub eventfd_count: Option<u64>,
    /// Whether the `eventfd(2)` object was opened in semaphore mode
    /// (`eventfd-semaphore` in `fdinfo`).
    #[serde(default)]
    pub eventfd_semaphore: Option<bool>,
    /// `signalfd(2)` delivery mask (`sigmask` in `fdinfo`).
    #[serde(default)]
    pub signal_mask: Option<u64>,
    /// `timerfd(2)` clock identifier (`clockid` in `fdinfo`).
    #[serde(default)]
    pub timer_clock_id: Option<i32>,
}

/// One epoll(7) subscription observed from the kernel's `fdinfo` block of an
/// epoll instance.
///
/// Linux exposes each registered watch as a `tfd:` / `events:` / `data:`
/// triple followed by that watched file's `pos`/`ino`/`sdev` record. The
/// interest mask is a kernel `EPOLL_*` bitmask; it is carried verbatim rather
/// than reinterpreted, so the projection never invents a readiness the kernel
/// did not request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpollSubscription {
    /// The epoll instance descriptor this watch is registered on.
    pub epoll_fd: u32,
    /// The watched file descriptor (`tfd` in `fdinfo`).
    pub watched_fd: u32,
    /// The requested interest mask (`EPOLL_*` bits, `events` in `fdinfo`).
    pub events: u32,
    /// The userdata value stored with `epoll_ctl` (`data` in `fdinfo`).
    #[serde(default)]
    pub data: Option<u64>,
}

impl EpollSubscription {
    /// `EPOLLIN`: the kernel will report the watched file when it is
    /// readable. The mask is the kernel's own bit, read verbatim.
    const READ_INTEREST: u32 = 0x001;
    /// `EPOLLOUT`: the kernel will report the watched file when it is
    /// writable.
    const WRITE_INTEREST: u32 = 0x004;

    /// Whether this watch requests read-readiness notifications.
    #[must_use]
    pub const fn is_read_interested(&self) -> bool {
        self.events & Self::READ_INTEREST != 0
    }

    /// Whether this watch requests write-readiness notifications.
    #[must_use]
    pub const fn is_write_interested(&self) -> bool {
        self.events & Self::WRITE_INTEREST != 0
    }
}

/// The open-files facet: every readable descriptor plus a typed device state.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProcessOpenFiles {
    /// Aggregated collection state. `Healthy` when the fd directory was listed
    /// successfully, `PermissionDenied` when procfs refused access, `Stale`
    /// when the process vanished.
    pub state: DeviceState,
    /// All readable descriptors, ordered by ascending fd.
    pub entries: Vec<OpenFileEntry>,
    /// Number of descriptors that existed but whose target readlink failed.
    /// Each is also present in [`Self::entries`] with `target: None`; this
    /// scalar lets a caller surface "X unreadable" without re-scanning.
    pub unreadable_count: u32,
    /// The kernel asynchronous-notification primitives bound to this
    /// process's open descriptors, folded from the same `fdinfo` sources.
    /// Ordered by ascending fd so downstream diffing is stable; empty on
    /// platforms that expose no such primitive.
    #[serde(default)]
    pub notifiers: Vec<KernelEventNotifier>,
    /// The epoll(7) subscriptions observed from the epoll instances in this
    /// process's open-file inventory. Ordered by ascending watched fd for
    /// stable diffing; empty on platforms that expose no epoll `fdinfo`.
    #[serde(default)]
    pub epoll_subscriptions: Vec<EpollSubscription>,
    /// Cross-process anonymous pipe links resolved from shared kernel pipe
    /// inodes. Sorted by inode, local fd, and peer identity; empty when the
    /// platform cannot enumerate peer processes or no pipe is shared.
    #[serde(default)]
    pub pipe_peer_links: Vec<PipePeerLink>,
    /// Connected Unix-domain socket peer associations resolved from this
    /// process's socket descriptors and the observed socket-diag endpoints.
    /// Empty when no socket has an observed peer or the platform exposes no
    /// Unix socket diagnostics.
    #[serde(default)]
    pub uds_peer_links: Vec<UdsPeerLink>,
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_open_files_tests.rs"]
mod tests;
