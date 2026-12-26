//! Shared, typed filesystem-space fold for the selected Performance disk
//! and the matching System Health mount. A physical rollup is not a
//! measurement of any one of its children.

use std::path::Path;
use std::ptr;

use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::metrics::{DiskMetrics, DiskPartition, ScalarAvailability};
use taskforest_core::core::percent::percent_text;
use taskforest_core::core::storage_health::FilesystemHealth;
use taskforest_core::core::units::{QuantityFamily, UnitPreferences, bytes_percent};
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::storage_health::PartitionHealthFact;
use taskmanager_shell::presentation::{device_status_i18n_key, missing_value};

use crate::text::one_line;

#[derive(Clone, Copy)]
enum Space {
    Measured {
        used: u64,
        total: u64,
        free: u64,
        percent: f64,
        partial: Option<DeviceStatus>,
    },
    Missing(DeviceStatus),
}

#[derive(Clone, Copy)]
enum Readout {
    Partition,
    Filesystem,
}

const MAX_VISIBLE_MOUNTED_PARTITIONS: usize = 4;
const PARTITION_BAR_WIDTH: usize = 12;

fn usage_bar(percent: f64) -> String {
    let fraction = (percent / 100.0).clamp(0.0, 1.0);
    let filled = (fraction * PARTITION_BAR_WIDTH as f64).round() as usize;
    format!(
        "[{}{}]",
        "█".repeat(filled),
        "░".repeat(PARTITION_BAR_WIDTH - filled),
    )
}

impl Space {
    fn project(
        measurements: [Option<u64>; 3],
        availability: [ScalarAvailability; 3],
        state: DeviceStatus,
    ) -> Self {
        let [used, total, free] = measurements;
        if let (Some(used), Some(total), Some(free)) = (used, total, free)
            && let Some(percent) = bytes_percent(used.min(total), total)
        {
            return Self::Measured {
                used: used.min(total),
                total,
                free,
                percent,
                partial: availability
                    .into_iter()
                    .filter_map(ScalarAvailability::failure)
                    .map(DeviceStatus::from_failure)
                    .max_by_key(|status| status.severity()),
            };
        }
        let status = availability
            .into_iter()
            .filter_map(ScalarAvailability::failure)
            .map(DeviceStatus::from_failure)
            .chain([state])
            .max_by_key(|status| status.severity())
            .unwrap_or(state);
        Self::Missing(status)
    }

    fn partition(partition: &DiskPartition) -> Self {
        let observations = partition.scalar_observations();
        let measurements = if partition.mount_point.trim().is_empty() {
            [None; 3]
        } else {
            [
                partition.current_used_bytes(),
                partition.current_capacity_bytes(),
                partition.current_free_bytes(),
            ]
        };
        Self::project(
            measurements,
            [
                observations.used_bytes.availability(),
                observations.capacity_bytes.availability(),
                observations.free_bytes.availability(),
            ],
            partition.device_state.status,
        )
    }

    fn volume(disk: &DiskMetrics) -> Self {
        let total = disk.current_capacity_bytes();
        let free = disk.current_available_bytes();
        let observations = disk.scalar_observations();
        Self::project(
            [
                total
                    .zip(free)
                    .map(|(total, free)| total.saturating_sub(free)),
                total,
                free,
            ],
            [
                ScalarAvailability::Unknown,
                observations.capacity_bytes.availability(),
                observations.available_bytes.availability(),
            ],
            disk.device_state.status,
        )
    }

    fn text(self, units: UnitPreferences, readout: Readout) -> String {
        let (used, total, free, percent, partial) = match self {
            Self::Measured {
                used,
                total,
                free,
                percent,
                partial,
            } => (used, total, free, percent, partial),
            Self::Missing(status) => {
                return match (status, readout) {
                    (DeviceStatus::Healthy, Readout::Partition) => {
                        t("disk.usage_unavailable").to_owned()
                    }
                    (DeviceStatus::Healthy, Readout::Filesystem) => missing_value(),
                    (status, _) => t(device_status_i18n_key(status)).to_owned(),
                };
            }
        };
        let free = units.format_quantity(free, QuantityFamily::Drive, false);
        let bar = usage_bar(percent);
        let percent = percent_text(percent);
        let mut text = match readout {
            Readout::Partition => format!(
                "{} · {free} {} · {percent} · {bar}",
                units.format_quantity_pair(used, total, QuantityFamily::Drive, false),
                t("disk.free"),
            ),
            Readout::Filesystem => format!("{percent} · {free} {}", t("health.free")),
        };
        if let Some(status) = partial {
            use std::fmt::Write;
            let _ = write!(
                text,
                " · {} · {}",
                t("disk.usage_partial"),
                t(device_status_i18n_key(status)),
            );
        }
        text
    }
}

// A successful mount lookup with no match marks both usage slots
// Unsupported. An empty path with an unknown or failed lookup is not proof
// that the partition was unmounted.
fn confirmed_unmounted(partition: &DiskPartition) -> bool {
    let observations = partition.scalar_observations();
    let unsupported = ScalarAvailability::Unavailable(FailureKind::Unsupported);
    partition.mount_point.trim().is_empty()
        && observations.used_bytes.availability() == unsupported
        && observations.free_bytes.availability() == unsupported
}

fn label(partition: &DiskPartition) -> String {
    let raw_name = one_line(partition.name.trim());
    let mount = one_line(&partition.mount_point);
    let fs = one_line(partition.fs_type.trim());
    let name = raw_name.trim_start_matches("/dev/");
    let windows = cfg!(target_os = "windows")
        || name.contains(':')
        || name.starts_with('\\')
        || mount.contains(':')
        || mount.starts_with('\\');
    let same_name = if windows {
        raw_name.eq_ignore_ascii_case(&mount)
    } else {
        raw_name == mount
    };
    let prefix = if !windows && !name.starts_with('/') && !name.is_empty() {
        "/dev/"
    } else {
        ""
    };
    let mut fields = Vec::new();
    if !name.is_empty() && !same_name {
        fields.push(format!("{prefix}{name}"));
    }
    if !mount.trim().is_empty() {
        fields.push(mount.into_owned());
    }
    if !fs.is_empty() {
        fields.push(fs.into_owned());
    }
    if fields.is_empty() {
        missing_value()
    } else {
        fields.join(" · ")
    }
}

/// Keep the shared projection bounded like the 0.6.x GPUI panel: at most
/// four detailed mounted/unknown rows get a label, measured readout and
/// fill-bar text. Remaining detailed rows are counted, while proved
/// unmounted children stay in one compact summary. Unknown/denied rows with
/// no mount path are never reclassified as unmounted.
pub(in crate::bridge) fn partition_lines(
    disk: &DiskMetrics,
    units: UnitPreferences,
) -> Vec<String> {
    if disk.partitions.is_empty() {
        return vec![t("disk.no_partitions").to_owned()];
    }
    let mut lines = Vec::new();
    let mut unmounted = Vec::new();
    let mut detailed = 0;
    let mut omitted = 0;
    for partition in &disk.partitions {
        if confirmed_unmounted(partition) {
            let name = one_line(partition.name.trim_start_matches("/dev/"));
            if !name.is_empty() {
                unmounted.push(name);
            }
            continue;
        }
        if detailed >= MAX_VISIBLE_MOUNTED_PARTITIONS {
            omitted += 1;
            continue;
        }
        lines.push(label(partition));
        lines.push(Space::partition(partition).text(units, Readout::Partition));
        detailed += 1;
    }
    if omitted > 0 {
        lines.push(t("disk.partitions_more").replace("{count}", &omitted.to_string()));
    }
    if !unmounted.is_empty() {
        lines.push(t("disk.unmounted_summary").replace("{names}", &unmounted.join(" · ")));
    } else if lines.is_empty() {
        lines.push(t("disk.unmounted").to_owned());
    }
    lines
}

/// The shared storage-health association already resolved each partition's
/// canonical mount. If more than one child claims it, do not pick an
/// arbitrary size or fall back to a physical device total.
pub(in crate::bridge) fn filesystem_space_text(
    filesystem: &FilesystemHealth,
    facts: &[PartitionHealthFact<'_>],
    disks: &[DiskMetrics],
    units: UnitPreferences,
) -> String {
    let mut children = facts.iter().filter(|fact| {
        fact.filesystem
            .is_some_and(|matched| ptr::eq(matched, filesystem))
    });
    if let Some(first) = children.next() {
        return if children.next().is_none() {
            Space::partition(first.partition).text(units, Readout::Filesystem)
        } else {
            missing_value()
        };
    }
    // Some providers publish one mount-scoped disk row with no child
    // inventory. Never admit a disk with children to this fallback.
    let mut volumes = disks.iter().filter(|disk| {
        disk.partitions.is_empty()
            && !disk.mount_point.is_empty()
            && Path::new(&disk.mount_point) == filesystem.mount_point
    });
    match (volumes.next(), volumes.next()) {
        (Some(volume), None) => Space::volume(volume).text(units, Readout::Filesystem),
        _ => missing_value(),
    }
}
