//! macOS process open-files, socket, and file-lock observation facts (PLAT-0904).
//!
//! The model is pure: it never reads libproc/procfs, spawns `lsof`, touches the
//! filesystem, or reads a clock. A platform adapter parses bounded read-only
//! fixtures into these types and projects them into the existing
//! [`crate::core::file_occupation`] reverse-lookup and
//! [`crate::core::port_browser`] browser shapes without a second truth source.
//!
//! Every process identity is bound to PID + provider start token; a missing,
//! zero, or mismatched token fails closed before any projection. Each source
//! carries its own typed outcome, so permission denials, system-process
//! restrictions, unsupported platforms, malformed input, and observed-empty
//! answers stay distinct and an unreadable source is never an empty list.

mod bounds;
mod model;
mod order;
mod snapshot;

pub use bounds::{
    DEFAULT_MACOS_PROCESS_MAX_INPUT_BYTES, DEFAULT_MACOS_PROCESS_MAX_LOCKS,
    DEFAULT_MACOS_PROCESS_MAX_OPEN_FILES, DEFAULT_MACOS_PROCESS_MAX_PATH_CHARS,
    DEFAULT_MACOS_PROCESS_MAX_SOCKETS, MAX_MACOS_PROCESS_MAX_INPUT_BYTES,
    MAX_MACOS_PROCESS_MAX_LOCKS, MAX_MACOS_PROCESS_MAX_OPEN_FILES,
    MAX_MACOS_PROCESS_MAX_PATH_CHARS, MAX_MACOS_PROCESS_MAX_SOCKETS, MacosProcessFactsBounds,
};
pub use model::{
    MacosFactSourceKind, MacosFileLockFact, MacosFileLockHolder, MacosFileLockKind, MacosFilePath,
    MacosOpenFileFact, MacosOpenFileKind, MacosProcessIdentity, MacosProcessIdentityError,
    MacosSocketFact, MacosSourceOutcome, MacosSourceSnapshot,
};
pub use order::{sort_file_lock_facts, sort_open_file_facts, sort_socket_facts};
pub use snapshot::{MacosProcessFactsAvailability, MacosProcessFactsSnapshot};

#[cfg(test)]
#[path = "../../tests/headless/core_core_macos_process_facts_tests.rs"]
mod tests;
