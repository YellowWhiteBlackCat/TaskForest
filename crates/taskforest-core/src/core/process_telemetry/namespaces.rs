//! Linux namespace inode comparison as a typed process-isolation fact.

use serde::{Deserialize, Serialize};

use crate::core::device_state::DeviceState;
use crate::core::failure::FailureKind;

/// Namespace classes exposed by the Linux procfs namespace directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinuxNamespaceKind {
    Pid,
    Mount,
    Network,
    Ipc,
    Uts,
    User,
    Cgroup,
}

impl LinuxNamespaceKind {
    /// The `/proc/<pid>/ns` entry name.
    #[must_use]
    pub const fn proc_name(self) -> &'static str {
        match self {
            Self::Pid => "pid",
            Self::Mount => "mnt",
            Self::Network => "net",
            Self::Ipc => "ipc",
            Self::Uts => "uts",
            Self::User => "user",
            Self::Cgroup => "cgroup",
        }
    }

    /// Stable display label independent of the native filename abbreviation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pid => "PID",
            Self::Mount => "Mount",
            Self::Network => "Net",
            Self::Ipc => "IPC",
            Self::Uts => "UTS",
            Self::User => "User",
            Self::Cgroup => "Cgroup",
        }
    }

    /// All seven namespace classes in stable UI order.
    pub const ALL: [Self; 7] = [
        Self::Pid,
        Self::Mount,
        Self::Network,
        Self::Ipc,
        Self::Uts,
        Self::User,
        Self::Cgroup,
    ];
}

/// Result of comparing one process namespace inode with the host PID 1 inode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NamespaceAuditStatus {
    Host { inode: u64 },
    Isolated { inode: u64, host_inode: u64 },
    Unavailable(FailureKind),
}

impl NamespaceAuditStatus {
    /// Whether the process is in a namespace different from PID 1.
    #[must_use]
    pub const fn is_isolated(&self) -> bool {
        matches!(self, Self::Isolated { .. })
    }

    /// The process-side inode when it was read successfully.
    #[must_use]
    pub const fn inode(&self) -> Option<u64> {
        match self {
            Self::Host { inode } | Self::Isolated { inode, .. } => Some(*inode),
            Self::Unavailable(_) => None,
        }
    }
}

/// One namespace comparison row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamespaceAuditEntry {
    pub kind: LinuxNamespaceKind,
    pub status: NamespaceAuditStatus,
}

/// Complete seven-class namespace audit for one process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LinuxNamespaceAudit {
    pub state: DeviceState,
    pub entries: Vec<NamespaceAuditEntry>,
}

impl LinuxNamespaceAudit {
    /// Construct an audit from provider-owned comparison rows.
    #[must_use]
    pub fn from_entries(state: DeviceState, mut entries: Vec<NamespaceAuditEntry>) -> Self {
        entries.sort_by_key(|entry| entry.kind);
        Self { state, entries }
    }

    /// Count namespace classes whose inode differs from PID 1.
    #[must_use]
    pub fn isolated_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.status.is_isolated())
            .count()
    }

    /// Whether at least one namespace proves a container-like isolation.
    #[must_use]
    pub fn is_container_like(&self) -> bool {
        self.isolated_count() > 0
    }

    /// Return one entry by its semantic namespace class.
    #[must_use]
    pub fn entry(&self, kind: LinuxNamespaceKind) -> Option<&NamespaceAuditEntry> {
        self.entries.iter().find(|entry| entry.kind == kind)
    }
}

/// The root (`/`) mount boundary of a Linux mount namespace, parsed from the
/// `/` entry of `/proc/<pid>/mountinfo`.
///
/// `fs_root` is the subtree of the mounted filesystem that is exposed as `/`
/// (the fourth mountinfo field), which lets a container root be contrasted
/// with the host's own root mount. All four fields are the kernel's verbatim
/// tokens; nothing is inferred.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountRootEntry {
    /// Filesystem type from the post-`-` field (`overlay`, `btrfs`, ...).
    pub fs_type: String,
    /// Mount source from the post-`-` field (`/dev/nvme0n1p6`, `overlay`, ...).
    pub source: String,
    /// The subtree of the filesystem exposed as `/` (the mountinfo root field).
    pub fs_root: String,
}

/// One process's mount-namespace root boundary resolved from procfs.
///
/// `root_path` is the `/proc/<pid>/root` symlink target; `namespace_inode` is
/// the `/proc/<pid>/ns/mnt` inode compared against host PID 1's inode; the
/// root mount entries are the `/` records of both processes' `mountinfo`.
/// Every observation is independently optional: permission-denied or absent
/// procfs files stay `None` rather than being fabricated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MountNamespaceRoot {
    pub state: DeviceState,
    /// Symlink target of `/proc/<pid>/root` when procfs permitted the read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_path: Option<String>,
    /// Mount namespace inode from `/proc/<pid>/ns/mnt`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace_inode: Option<u64>,
    /// Host PID 1 mount namespace inode, used as the comparison baseline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_namespace_inode: Option<u64>,
    /// The process's root (`/`) mount entry from `/proc/<pid>/mountinfo`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_mount: Option<MountRootEntry>,
    /// Host PID 1's root (`/`) mount entry from `/proc/1/mountinfo`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_root_mount: Option<MountRootEntry>,
}

impl MountNamespaceRoot {
    /// Whether both mount-namespace inodes were observed and differ.
    #[must_use]
    pub const fn is_namespace_isolated(&self) -> Option<bool> {
        match (self.namespace_inode, self.host_namespace_inode) {
            (Some(process), Some(host)) => Some(process != host),
            _ => None,
        }
    }

    /// Whether the process root mount was observed to differ from host PID 1's
    /// root mount. The comparison uses the verbatim filesystem type, source,
    /// and exposed subtree; `None` when either side is missing.
    #[must_use]
    pub fn root_mount_diverges(&self) -> Option<bool> {
        let process = self.root_mount.as_ref()?;
        let host = self.host_root_mount.as_ref()?;
        Some(
            process.fs_type != host.fs_type
                || process.source != host.source
                || process.fs_root != host.fs_root,
        )
    }

    /// Whether the process root is containerized relative to the host: either
    /// the mount namespace inode differs or the root mount diverges. Returns
    /// `None` when neither comparison has an observed answer.
    #[must_use]
    pub fn diverges_from_host(&self) -> Option<bool> {
        match (self.is_namespace_isolated(), self.root_mount_diverges()) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            (Some(false), None) | (None, Some(false)) => Some(false),
            (None, None) => None,
        }
    }
}

/// Parse the root (`/`) mount entry from a Linux `mountinfo` document.
///
/// Mountinfo lines are `<id> <parent> <major:minor> <root> <mount point>
/// <options> [optional fields...] - <fs-type> <source> <super options>`.
/// The line whose mount point is exactly `/` is the process root mount; a
/// document without one yields `None`.
#[must_use]
pub fn parse_mountinfo_root(text: &str) -> Option<MountRootEntry> {
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 10 || fields[4] != "/" {
            continue;
        }
        let separator = fields.iter().position(|field| *field == "-")?;
        let fs_type = fields.get(separator + 1)?;
        let source = fields.get(separator + 2)?;
        return Some(MountRootEntry {
            fs_type: (*fs_type).to_owned(),
            source: (*source).to_owned(),
            fs_root: fields[3].to_owned(),
        });
    }
    None
}

/// Parse the inode number from a Linux namespace symlink target such as
/// `net:[4026531993]`.
#[must_use]
pub fn parse_namespace_inode(target: &str) -> Option<u64> {
    let open = target.rfind('[')?;
    let close = target.get(open + 1..)?.find(']')? + open + 1;
    let value = target.get(open + 1..close)?;
    (!value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| value.parse::<u64>().ok())
        .flatten()
}
