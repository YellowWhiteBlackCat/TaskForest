//! Optional network-scan binding attach points for
//! [`super::SystemProviderBindings`].

use taskmanager_application::{SocketControlRequest, SocketInventoryRequest};

use super::SystemProviderBindings;

impl SystemProviderBindings {
    /// Attach the optional bounded system-wide socket-inventory provider.
    /// Native adapters without this facet leave it absent: no catalog
    /// descriptor, request port, or execution lane is created, and the UI
    /// reports the capability as honestly unavailable.
    #[must_use]
    pub fn with_socket_inventory<P>(
        mut self,
        socket_inventory: &crate::ProviderRegistration<SocketInventoryRequest, P>,
    ) -> Self {
        self.socket_inventory = socket_inventory.binding();
        self
    }

    /// Attach the optional controlled TCP disconnect provider (ADR-071).
    /// Adapters without a native implementation leave it absent: the
    /// capability stays honestly unavailable and no control lane is created.
    #[must_use]
    pub fn with_socket_control<P>(
        mut self,
        socket_control: &crate::ProviderRegistration<SocketControlRequest, P>,
    ) -> Self {
        self.socket_control = socket_control.binding();
        self
    }
}
