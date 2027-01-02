//! Linux file-occupation reverse-lookup provider (DIAG-0903).
//!
//! Wraps the bounded read-only procfs scanner. The scanner never closes a
//! handle, signals a process, spawns an external command, or writes to the
//! filesystem; every read failure is carried as a typed evidence state inside
//! the returned snapshot.

use taskforest_contract::ProviderFailure;
use taskforest_core::core::file_occupation::{FileOccupationScanBounds, FileOccupationSnapshot};
use taskmanager_platform_provider::FileOccupationProvider;

pub(super) struct NativeFileOccupationProvider;

impl FileOccupationProvider for NativeFileOccupationProvider {
    fn scan(
        &mut self,
        bounds: &FileOccupationScanBounds,
        observed_at_ms: u64,
    ) -> Result<FileOccupationSnapshot, ProviderFailure> {
        #[cfg(target_os = "linux")]
        {
            let cancel = taskforest_core::core::file_occupation::FileOccupationCancelToken::new();
            Ok(
                crate::engine::process::telemetry::file_occupation::scan_live_file_occupation(
                    observed_at_ms,
                    bounds.hardened(),
                    &cancel,
                ),
            )
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (bounds, observed_at_ms);
            Err(ProviderFailure::from_kind(
                taskforest_core::core::failure::FailureKind::Unsupported,
            ))
        }
    }
}
