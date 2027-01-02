//! Linux system-wide socket-inventory provider (DIAG-0904).
//!
//! Wraps the bounded read-only procfs scanner. The scanner never closes a
//! socket, signals a process, spawns an external command, or writes to the
//! filesystem; every unreadable source or bound truncation stays a typed
//! non-healthy state inside the returned snapshot.

use taskforest_contract::ProviderFailure;
use taskforest_core::{PortBrowserSnapshot, SocketInventoryScanBounds};
use taskmanager_platform_provider::SocketInventoryProvider;

pub(super) struct NativeSocketInventoryProvider;

impl SocketInventoryProvider for NativeSocketInventoryProvider {
    fn scan(
        &mut self,
        bounds: &SocketInventoryScanBounds,
        observed_at_ms: u64,
    ) -> Result<PortBrowserSnapshot, ProviderFailure> {
        #[cfg(target_os = "linux")]
        {
            Ok(
                crate::engine::process::telemetry::socket_inventory::scan_live_socket_inventory(
                    observed_at_ms,
                    bounds.hardened(),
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
