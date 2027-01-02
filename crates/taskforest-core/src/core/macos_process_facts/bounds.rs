//! Bounded row/input/path ceilings for macOS process-facts collection.
//!
//! All bounds are pure values; [`MacosProcessFactsBounds::hardened`] clamps
//! hostile values before any parser reads a fixture or retains a row.

use serde::{Deserialize, Serialize};

/// Default bound on fixture bytes accepted by a macOS fact parser.
pub const DEFAULT_MACOS_PROCESS_MAX_INPUT_BYTES: usize = 256 * 1024;
/// Hard ceiling on fixture bytes accepted by a macOS fact parser.
pub const MAX_MACOS_PROCESS_MAX_INPUT_BYTES: usize = 1024 * 1024;
/// Default bound on open-file rows retained per process observation.
pub const DEFAULT_MACOS_PROCESS_MAX_OPEN_FILES: usize = 1_024;
/// Hard ceiling on open-file rows retained per process observation.
pub const MAX_MACOS_PROCESS_MAX_OPEN_FILES: usize = 4_096;
/// Default bound on socket rows retained per process observation.
pub const DEFAULT_MACOS_PROCESS_MAX_SOCKETS: usize = 1_024;
/// Hard ceiling on socket rows retained per process observation.
pub const MAX_MACOS_PROCESS_MAX_SOCKETS: usize = 4_096;
/// Default bound on file-lock rows retained per process observation.
pub const DEFAULT_MACOS_PROCESS_MAX_LOCKS: usize = 1_024;
/// Hard ceiling on file-lock rows retained per process observation.
pub const MAX_MACOS_PROCESS_MAX_LOCKS: usize = 4_096;
/// Default bound on characters retained for one macOS path.
pub const DEFAULT_MACOS_PROCESS_MAX_PATH_CHARS: usize = 4_096;
/// Hard ceiling on characters retained for one macOS path.
pub const MAX_MACOS_PROCESS_MAX_PATH_CHARS: usize = 16_384;

/// Bounded parse/collection policy for macOS process facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacosProcessFactsBounds {
    /// Maximum fixture input bytes inspected.
    pub max_input_bytes: usize,
    /// Maximum open-file rows retained.
    pub max_open_files: usize,
    /// Maximum socket rows retained.
    pub max_sockets: usize,
    /// Maximum file-lock rows retained.
    pub max_locks: usize,
    /// Maximum characters retained for one path string.
    pub max_path_chars: usize,
}

impl Default for MacosProcessFactsBounds {
    fn default() -> Self {
        Self {
            max_input_bytes: DEFAULT_MACOS_PROCESS_MAX_INPUT_BYTES,
            max_open_files: DEFAULT_MACOS_PROCESS_MAX_OPEN_FILES,
            max_sockets: DEFAULT_MACOS_PROCESS_MAX_SOCKETS,
            max_locks: DEFAULT_MACOS_PROCESS_MAX_LOCKS,
            max_path_chars: DEFAULT_MACOS_PROCESS_MAX_PATH_CHARS,
        }
    }
}

impl MacosProcessFactsBounds {
    /// Clamp every field to the hard ceilings owned by core.
    #[must_use]
    pub fn hardened(self) -> Self {
        Self {
            max_input_bytes: self
                .max_input_bytes
                .clamp(1, MAX_MACOS_PROCESS_MAX_INPUT_BYTES),
            max_open_files: self
                .max_open_files
                .clamp(1, MAX_MACOS_PROCESS_MAX_OPEN_FILES),
            max_sockets: self.max_sockets.clamp(1, MAX_MACOS_PROCESS_MAX_SOCKETS),
            max_locks: self.max_locks.clamp(1, MAX_MACOS_PROCESS_MAX_LOCKS),
            max_path_chars: self
                .max_path_chars
                .clamp(1, MAX_MACOS_PROCESS_MAX_PATH_CHARS),
        }
    }
}
