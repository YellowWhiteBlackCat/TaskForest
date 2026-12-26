//! Storage presentation labels shared by all frontends.

use taskforest_core::core::metrics::{
    DiskMetrics, StorageIoStallKind, SystemPressureSnapshot, diagnose_filesystem_lock_latency,
    diagnose_storage_io_stalls,
};
use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::storage_health::FilesystemBackingKind;
use taskmanager_application::i18n;

/// Stable localized label for filesystem topology class. The label is only a
/// presentation spelling; the backing classification itself remains core
/// truth and is never inferred by a frontend.
#[must_use]
pub fn filesystem_backing_label(kind: FilesystemBackingKind) -> &'static str {
    match kind {
        FilesystemBackingKind::PhysicalBlock => i18n::t("disk.backing_physical"),
        FilesystemBackingKind::BtrfsSubvolume => i18n::t("disk.backing_btrfs"),
        FilesystemBackingKind::ZfsDataset => i18n::t("disk.backing_zfs"),
        FilesystemBackingKind::Overlay => i18n::t("disk.backing_overlay"),
        FilesystemBackingKind::Tmpfs => i18n::t("disk.backing_tmpfs"),
        FilesystemBackingKind::Network => i18n::t("disk.backing_network"),
        FilesystemBackingKind::Unknown => i18n::t("disk.backing_unknown"),
    }
}

fn storage_io_stall_label(kind: StorageIoStallKind) -> &'static str {
    i18n::t(match kind {
        StorageIoStallKind::FullIoPressure => "disk.stall_full_pressure",
        StorageIoStallKind::QueueBacklog => "disk.stall_queue_backlog",
        StorageIoStallKind::ResponseLatencySpike => "disk.stall_response_latency",
        StorageIoStallKind::ServiceLatencySpike => "disk.stall_service_latency",
        StorageIoStallKind::DeviceSaturation => "disk.stall_saturated",
    })
}

fn storage_io_stall_readout(kind: StorageIoStallKind, observed: f32) -> String {
    match kind {
        StorageIoStallKind::QueueBacklog => format!("{observed:.2}"),
        StorageIoStallKind::ResponseLatencySpike | StorageIoStallKind::ServiceLatencySpike => {
            format!("{observed:.1} ms")
        }
        StorageIoStallKind::FullIoPressure | StorageIoStallKind::DeviceSaturation => {
            precise_percent_text(observed)
        }
    }
}

/// One labeled detail row per diagnosed storage stall signal for the disk
/// detail page: the kind label paired with the observed reading and source
/// device (or host for PSI pressure). A clean disk yields no rows.
#[must_use]
pub fn storage_io_stall_rows(
    disk: &DiskMetrics,
    pressure: &SystemPressureSnapshot,
) -> Vec<(String, String)> {
    diagnose_storage_io_stalls(std::slice::from_ref(disk), pressure)
        .into_iter()
        .map(|finding| {
            let source = finding
                .device
                .unwrap_or_else(|| i18n::t("disk.host_storage").to_owned());
            (
                storage_io_stall_label(finding.kind).to_owned(),
                format!(
                    "{source} {}",
                    storage_io_stall_readout(finding.kind, finding.observed)
                ),
            )
        })
        .collect()
}

/// Compact findings from the typed storage I/O stall diagnosis over one disk
/// and the host PSI pressure snapshot. Returns `None` when no counter crosses
/// its threshold, so a clean or unmeasured disk raises no warning line.
#[must_use]
pub fn storage_io_stall_summary(
    disk: &DiskMetrics,
    pressure: &SystemPressureSnapshot,
) -> Option<String> {
    let findings = diagnose_storage_io_stalls(std::slice::from_ref(disk), pressure);
    if findings.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    let mut last_device: Option<&str> = None;
    for finding in &findings {
        let label = storage_io_stall_label(finding.kind);
        let readout = storage_io_stall_readout(finding.kind, finding.observed);
        let text = match finding.device.as_deref() {
            Some(device) if last_device != Some(device) => {
                format!("{device} {label} {readout}")
            }
            Some(_) => format!("{label} {readout}"),
            None => format!("{} {label} {readout}", i18n::t("disk.host_storage")),
        };
        parts.push(text);
        last_device = finding.device.as_deref();
    }
    Some(parts.join(" · "))
}

/// Compact filesystem metadata/inode lock latency summary for one disk.
/// Returns `None` when the observed storage-pressure counters do not cross
/// the lock-contention warning threshold.
#[must_use]
pub fn filesystem_lock_latency_summary(disk: &DiskMetrics) -> Option<String> {
    let finding = diagnose_filesystem_lock_latency(std::slice::from_ref(disk))
        .into_iter()
        .next()?;
    let mut parts = Vec::new();
    if let Some(wait) = finding.metadata_lock_wait_ms {
        parts.push(format!(
            "{} {wait:.1} ms",
            i18n::t("disk.metadata_lock_wait")
        ));
    }
    if let Some(wait) = finding.inode_lock_wait_ms {
        parts.push(format!("{} {wait:.1} ms", i18n::t("disk.inode_lock_wait")));
    }
    (!parts.is_empty()).then(|| format!("{} {}", finding.device, parts.join(" · ")))
}

/// One labeled detail row per observed lock-latency estimate for the disk
/// detail page. A clean or unmeasured disk yields no rows.
#[must_use]
pub fn filesystem_lock_latency_rows(disk: &DiskMetrics) -> Vec<(String, String)> {
    let Some(finding) = diagnose_filesystem_lock_latency(std::slice::from_ref(disk))
        .into_iter()
        .next()
    else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    if let Some(wait) = finding.metadata_lock_wait_ms {
        rows.push((
            i18n::t("disk.metadata_lock_wait").to_owned(),
            format!("{wait:.1} ms"),
        ));
    }
    if let Some(wait) = finding.inode_lock_wait_ms {
        rows.push((
            i18n::t("disk.inode_lock_wait").to_owned(),
            format!("{wait:.1} ms"),
        ));
    }
    rows
}
