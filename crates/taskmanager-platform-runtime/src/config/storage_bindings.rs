//! Optional storage-scan binding attach points for
//! [`super::StorageProviderBindings`].

use taskmanager_application::{DirectoryUsageRequest, FileOccupationRequest};

use super::StorageProviderBindings;

impl StorageProviderBindings {
    /// Attach the optional directory-usage scan provider. Native adapters
    /// without this facet leave it absent: no catalog descriptor, request
    /// port, or execution lane is created (mirrors `with_open_files`), and
    /// the UI reports the capability as honestly unavailable.
    #[must_use]
    pub fn with_directory_usage<P>(
        mut self,
        directory_usage: &crate::ProviderRegistration<DirectoryUsageRequest, P>,
    ) -> Self {
        self.directory_usage = directory_usage.binding();
        self
    }

    /// Attach the optional bounded file-occupation scan provider. Native
    /// adapters without this facet leave it absent: no catalog descriptor,
    /// request port, or execution lane is created, and the UI reports the
    /// capability as honestly unavailable.
    #[must_use]
    pub fn with_file_occupation<P>(
        mut self,
        file_occupation: &crate::ProviderRegistration<FileOccupationRequest, P>,
    ) -> Self {
        self.file_occupation = file_occupation.binding();
        self
    }
}
