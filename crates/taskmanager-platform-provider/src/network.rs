//! Network-domain provider SPI: the bounded system-wide socket inventory that
//! feeds the read-only port/connection browser (DIAG-0904), plus the
//! controlled TCP disconnect executor (ADR-071).

use taskforest_contract::ProviderFailure;
use taskforest_core::{PortBrowserSnapshot, SocketInventoryScanBounds, TcpDisconnectCommand};

/// Bounded read-only socket-inventory provider.
///
/// The provider enumerates host listeners and per-process socket ownership and
/// returns one typed [`PortBrowserSnapshot`]. It never disconnects a socket,
/// signals a process, or writes to the operating system. Hostile bounds are
/// clamped by the provider with [`SocketInventoryScanBounds::hardened`] before
/// any read.
pub trait SocketInventoryProvider: Send + 'static {
    fn scan(
        &mut self,
        bounds: &SocketInventoryScanBounds,
        observed_at_ms: u64,
    ) -> Result<PortBrowserSnapshot, ProviderFailure>;
}

/// Controlled TCP disconnect provider.
///
/// The provider executes one validated [`TcpDisconnectCommand`]. It
/// revalidates exact process identity and the four-tuple immediately before
/// the destructive operation and returns typed failures; it never launches a
/// shell, closes arbitrary handles, or performs bulk teardown.
pub trait SocketControlProvider: Send + 'static {
    fn disconnect_tcp(&mut self, command: &TcpDisconnectCommand) -> Result<(), ProviderFailure>;
}
