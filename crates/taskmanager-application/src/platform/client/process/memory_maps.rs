//! Submission helper for the independently scheduled MemoryMaps insight facet.

use taskforest_contract::{RequestId, SubmissionError};
use taskforest_core::core::process::FrozenProcessIdentity;

use crate::platform::{ProcessInsightFacet, ProcessMemoryMapsRequest};

use super::super::{PlatformClient, submit_request};

impl PlatformClient {
    pub(super) fn submit_process_memory_maps(
        &mut self,
        target: &FrozenProcessIdentity,
        revision: crate::ProcessInsightsRevision,
        submitted_at_ms: u64,
    ) -> Result<RequestId, SubmissionError> {
        let id = self.request_ids.next_id();
        let result = submit_request(
            id,
            self.handle.facets().process().memory_maps(),
            submitted_at_ms,
            ProcessMemoryMapsRequest {
                target: target.clone(),
                revision,
            },
        );
        self.finish_process_insight_submission(
            id,
            target,
            revision,
            ProcessInsightFacet::MemoryMaps,
            result,
        )
    }
}
