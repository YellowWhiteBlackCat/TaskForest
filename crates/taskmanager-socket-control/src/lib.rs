//! `taskmanager-socket-control` — ONE authority for exact Linux controlled
//! TCP teardown (ADR-071 / DIAG-0904).
//!
//! Both controlled-disconnect consumers in TaskForest execute through this
//! crate: the unprivileged Linux adapter's direct attempt and the
//! pkexec-escalated `taskmanager-socket-control-helper` (ADR-023, Boundary 2
//! of `docs/PERMISSION_MODEL.md`). One implementation owns procfs identity
//! parsing, the kernel `sock_diag` exact lookup, cookie pinning, and the
//! netlink `SOCK_DESTROY` request so the two paths can never drift apart.
//!
//! Revalidation is fail-closed and happens immediately before the destructive
//! syscall:
//!
//! 1. `/proc/<pid>/stat` must still carry the confirmed provider start token
//!    (a recycled PID fails as `IdentityChanged`).
//! 2. `/proc/<pid>/fd` must still own the socket inode the kernel reports for
//!    the exact four-tuple (the socket is not merely in the same netns).
//! 3. The kernel `sock_diag` dump must contain exactly one socket matching the
//!    exact local/remote four-tuple, with the confirmed connection state.
//! 4. `SOCK_DESTROY` reuses the kernel-reported socket id verbatim — including
//!    the kernel cookie — so a tuple rebound by another socket between lookup
//!    and teardown fails as `IdentityChanged` rather than hitting a stranger.
//!
//! No shell, no external command, no arbitrary fd close, and no bulk action:
//! one validated command tears down one exact socket.

#![forbid(unsafe_code)]

#[cfg(target_os = "linux")]
mod linux;
mod procfs;

pub use procfs::{parse_proc_stat_start_token, parse_socket_inode_target};

#[cfg(target_os = "linux")]
pub use linux::disconnect_tcp;

/// Non-Linux platforms have no approved native teardown implementation in
/// this authority, so the call fails closed as typed `Unsupported`.
#[cfg(not(target_os = "linux"))]
pub fn disconnect_tcp(
    _command: &taskforest_core::TcpDisconnectCommand,
) -> Result<(), taskforest_core::FailureKind> {
    Err(taskforest_core::FailureKind::Unsupported)
}
