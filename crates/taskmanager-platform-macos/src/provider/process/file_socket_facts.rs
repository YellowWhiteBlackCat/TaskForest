//! Bounded, pure macOS process file/socket fixture parsers (PLAT-0904).
//!
//! This seam emulates read-only macOS sources from fixture strings so the
//! parsers and core model can be tested without spawning `lsof`, calling
//! `proc_pidinfo`, touching the filesystem, or reading a clock. Production
//! collection is intentionally outside this slice; every parser here is pure,
//! bounded by `MacosProcessFactsBounds`, and never performs I/O.
//!
//! Supported fixture shapes:
//!
//! - `lsof -nP -p <pid>` open-files rows with the standard
//!   `COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME` header.
//! - `lsof -nP -i` network rows whose `NAME` starts with `TCP`/`UDP` (or
//!   `unix`), with optional trailing `(STATE)`.
//! - `lsof` lock suffixes on the `FD` column (`LOCK`, `r`, `w`, `u`),
//!   optionally separated by `:` or following an access mode (`3u:r`,
//!   `3ur`, `3uLOCK`).
//! - `proc_pidinfo`-style records (`fd=3 vnode=REG path=/tmp/a`,
//!   `fd=7 socket inode=123 family=ipv4 transport=tcp local=127.0.0.1:8080
//!   remote=10.0.0.2:443 state=ESTABLISHED`).
//! - Typed permission/system-process failure fixtures (`ERROR
//!   permission_denied`, `ERROR system_process_restricted`, or `lsof:`
//!   diagnostic lines).
//!
//! Malformed lines, partial rows, permission denials, system-process
//! restrictions, unsupported answers, and observed-empty results stay typed
//! and distinct; an unreadable source never becomes an empty list.

// This vertical slice is mounted and exercised through tests; wiring it into
// runtime composition is a separate task, so non-test dead code is scoped here.
#![cfg_attr(not(test), allow(dead_code, unused_imports))]

mod common;
mod lsof;
mod records;

pub(crate) use lsof::{parse_lsof_locks, parse_lsof_network_connections, parse_lsof_open_files};
pub(crate) use records::{ParsedProcPidinfoFacts, parse_proc_pidinfo_records};

/// Fixture text for an `lsof` permission denial.
pub(crate) const LSOF_PERMISSION_DENIED_FIXTURE: &str = "lsof: Operation not permitted\n";
/// Fixture text for a restricted macOS system process.
pub(crate) const LSOF_SYSTEM_PROCESS_RESTRICTED_FIXTURE: &str = "lsof: system process restricted\n";
/// Fixture text for a typed `proc_pidinfo` permission denial.
pub(crate) const PROC_PIDINFO_PERMISSION_DENIED_FIXTURE: &str = "ERROR permission_denied\n";

#[cfg(test)]
#[path = "../../../tests/headless/macos_provider_process_file_socket_facts.rs"]
mod tests;
