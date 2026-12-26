//! Filesystem metadata- and inode-lock contention delay evaluation.
//!
//! The provider reports per-disk response latency, service time, and average
//! queue depth. This module owns the deterministic derived estimates of
//! metadata and inode lock wait from those observed storage-pressure counters;
//! an unobserved or non-finite counter never fabricates a wait figure.

use serde::{Deserialize, Serialize};

use super::DiskMetrics;

/// Estimated lock contention wait at or above which a disk is flagged.
pub const FILESYSTEM_LOCK_WAIT_WARNING_MS: f32 = 10.0;

/// Maximum filesystem lock latency findings carried by one diagnosis.
pub const MAX_FILESYSTEM_LOCK_FINDINGS: usize = 16;

/// Derived filesystem lock contention estimates for one disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilesystemLockLatencyFinding {
    pub device: String,
    /// Estimated metadata-lock wait: observed queue-inclusive response time
    /// minus device service time, clamped at zero.
    pub metadata_lock_wait_ms: Option<f32>,
    /// Estimated inode-lock wait: observed average queue depth multiplied by
    /// device service time.
    pub inode_lock_wait_ms: Option<f32>,
}

impl FilesystemLockLatencyFinding {
    /// Whether either derived estimate reached the warning threshold.
    #[must_use]
    pub fn is_contended(&self) -> bool {
        self.metadata_lock_wait_ms
            .is_some_and(|wait| wait >= FILESYSTEM_LOCK_WAIT_WARNING_MS)
            || self
                .inode_lock_wait_ms
                .is_some_and(|wait| wait >= FILESYSTEM_LOCK_WAIT_WARNING_MS)
    }
}

fn observed(value: Option<f32>) -> Option<f32> {
    value.filter(|value| value.is_finite() && *value >= 0.0)
}

/// Diagnose filesystem lock contention from observed per-disk storage pressure
/// counters. Findings preserve the provider's disk order and are bounded to
/// [`MAX_FILESYSTEM_LOCK_FINDINGS`]; disks without observed wait estimates or
/// below the warning threshold produce no finding.
#[must_use]
pub fn diagnose_filesystem_lock_latency(
    disks: &[DiskMetrics],
) -> Vec<FilesystemLockLatencyFinding> {
    let mut findings = Vec::new();
    for disk in disks {
        let response = observed(disk.current_response_time_ms());
        let service = observed(disk.current_service_time_ms());
        let queue = observed(disk.current_average_queue_depth());
        let metadata_lock_wait_ms = response
            .zip(service)
            .map(|(response, service)| (response - service).max(0.0));
        let inode_lock_wait_ms = queue.zip(service).map(|(queue, service)| queue * service);
        let finding = FilesystemLockLatencyFinding {
            device: disk.name.clone(),
            metadata_lock_wait_ms,
            inode_lock_wait_ms,
        };
        if !finding.is_contended() {
            continue;
        }
        findings.push(finding);
        if findings.len() >= MAX_FILESYSTEM_LOCK_FINDINGS {
            break;
        }
    }
    findings
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_metrics_filesystem_lock_latency_tests.rs"]
mod tests;
