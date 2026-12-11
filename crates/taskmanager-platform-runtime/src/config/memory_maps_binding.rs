//! Optional MemoryMaps insight binding for [`super::ProcessProviderBindings`].

use taskmanager_application::ProcessMemoryMapsRequest;

use super::ProcessProviderBindings;

impl ProcessProviderBindings {
    /// Attach the optional MemoryMaps insight provider. Native adapters
    /// without this facet leave it absent: no catalog descriptor, request
    /// port, or execution lane is created (mirrors `with_environment`).
    #[must_use]
    pub fn with_memory_maps<P>(
        mut self,
        memory_maps: &crate::ProviderRegistration<ProcessMemoryMapsRequest, P>,
    ) -> Self {
        self.memory_maps = memory_maps.binding();
        self
    }
}
