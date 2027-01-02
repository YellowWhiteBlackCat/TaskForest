//! File-occupation reverse-lookup capability ports and events (DIAG-0903).
//!
//! One user-initiated bounded scan returns a complete provider-neutral
//! [`FileOccupationSnapshot`]. The scan runs on its own observation lane and
//! never blocks the UI thread; the frontend applies the bounded query projection
//! over the snapshot. Unavailable or partially observed scans stay typed inside
//! the snapshot instead of collapsing into an empty table.

use taskforest_contract::{
    CapabilityId, CapabilityRequest, RequestPort, RequestTracking, RequestTrackingError,
};
use taskforest_core::core::file_occupation::{FileOccupationScanBounds, FileOccupationSnapshot};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileOccupationRequest {
    /// Run one bounded read-only scan with caller-supplied bounds. The
    /// provider clamps hostile values with [`FileOccupationScanBounds::hardened`].
    Scan { bounds: FileOccupationScanBounds },
}

impl CapabilityRequest for FileOccupationRequest {
    const CAPABILITY: CapabilityId = CapabilityId::FILESYSTEM_FILE_OCCUPATION;

    fn runtime_tracking(&self) -> Result<RequestTracking, RequestTrackingError> {
        Ok(RequestTracking::Capability)
    }
}

#[derive(Clone, Debug)]
pub enum FileOccupationEvent {
    Snapshot(FileOccupationSnapshot),
}

impl FileOccupationEvent {
    #[must_use]
    pub fn accepts_capability(&self, capability: &CapabilityId) -> bool {
        capability == &CapabilityId::FILESYSTEM_FILE_OCCUPATION
    }
}

pub type FileOccupationRequestPort = dyn RequestPort<Request = FileOccupationRequest>;
