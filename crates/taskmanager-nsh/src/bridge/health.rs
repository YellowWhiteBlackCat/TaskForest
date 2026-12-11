//! Containers and system-health surface projections for the bridge.
//!
//! Both bars fold the shared shell projection facts (container
//! rollup, filesystem health, sensor center) with the same row
//! formatters GPUI's containers/health pages use; typed absence
//! renders through the owner state lines, never fabricated rows.

use taskforest_core::core::metrics::{DiskMetrics, ScalarAvailability, SystemPressureSnapshot};
use taskforest_core::core::percent::{percent_text, precise_percent_text};
use taskforest_core::core::sensors::SensorCenterSnapshot;
use taskforest_core::core::storage_health::{
    FilesystemHealth, FilesystemHealthSnapshot, FilesystemHealthStatus,
};
use taskforest_core::core::units::bytes_percent;
use taskforest_core::core::{ContainerRollup, DeviceStatus, IsolationKind};
use taskmanager_application::i18n::{more_rows_label, t};
use taskmanager_shell::presentation::container_quota::{container_quota_view, quota_readout};
use taskmanager_shell::presentation::{missing_value, use_bottleneck_summary};

use super::MAX_ROWS;

fn runtime_label(kind: &IsolationKind) -> &'static str {
    match kind {
        IsolationKind::Docker => "Docker",
        IsolationKind::Podman => "Podman",
        IsolationKind::Kubernetes => "Kubernetes",
        IsolationKind::Lxc => "LXC",
        IsolationKind::SystemdNspawn => "nspawn",
        IsolationKind::Flatpak => "Flatpak",
        IsolationKind::Snap => "Snap",
        IsolationKind::Wsl => "WSL",
        IsolationKind::OtherContainer => "Container",
    }
}

fn filesystem_status_label(status: FilesystemHealthStatus) -> &'static str {
    match status {
        FilesystemHealthStatus::Healthy => "device.healthy",
        FilesystemHealthStatus::ReadOnly => "health.read_only",
        FilesystemHealthStatus::ErrorsReported => "health.errors_reported",
    }
}

fn filesystem_capacity(filesystem: &FilesystemHealth, disks: &[DiskMetrics]) -> Option<(f64, u64)> {
    let disk = disks.iter().find(|disk| {
        !disk.mount_point.is_empty()
            && std::path::Path::new(&disk.mount_point) == filesystem.mount_point
    })?;
    let total = disk.current_capacity_bytes()?;
    let available = disk.current_available_bytes()?;
    if total == 0 {
        return None;
    }
    let used = total.saturating_sub(available);
    Some((bytes_percent(used, total)?, available))
}

/// Containers surface text mirroring GPUI's containers page states
/// and row cells (typed absence stays a dash, never a zero).
pub(super) fn containers_text(
    rollup: Option<&ContainerRollup>,
    units: taskforest_core::core::units::UnitPreferences,
) -> String {
    use taskforest_core::core::units::QuantityFamily;

    let mut out = t("containers.title").to_owned();
    let Some(rollup) = rollup else {
        out.push_str(&format!("\n{}", t("status.waiting_for_snapshot")));
        return out;
    };
    match rollup.state.status {
        DeviceStatus::Unsupported => {
            out.push_str(&format!("\n{}", t("containers.unsupported")));
        }
        DeviceStatus::PermissionDenied => {
            out.push_str(&format!("\n{}", t("containers.permission_denied")));
        }
        DeviceStatus::Stale => {
            out.push_str(&format!("\n{}", t("containers.unavailable")));
        }
        DeviceStatus::Healthy | DeviceStatus::MissingTool => {
            if rollup.containers.is_empty() {
                out.push_str(&format!(
                    "\n{}\n{}",
                    t("containers.no_containers"),
                    t("containers.empty_hint")
                ));
            } else {
                let shown = rollup.containers.len().min(MAX_ROWS);
                for container in &rollup.containers[..shown] {
                    let cpu = match container.cpu_percentage.availability() {
                        ScalarAvailability::Available | ScalarAvailability::Partial(_) => container
                            .cpu_percentage
                            .current_value()
                            .copied()
                            .map_or_else(missing_value, precise_percent_text),
                        _ => missing_value(),
                    };
                    let memory = container
                        .memory_bytes
                        .current_value()
                        .map_or_else(missing_value, |bytes| {
                            units.format_quantity(*bytes, QuantityFamily::Memory, false)
                        });
                    let processes = if container.member_pids.is_empty() {
                        missing_value()
                    } else {
                        container.member_pids.len().to_string()
                    };
                    out.push_str(&format!(
                        "\n{} · {} · {} · {} · {} · {}",
                        container.name,
                        container
                            .runtime
                            .as_ref()
                            .map_or_else(missing_value, |kind| runtime_label(kind).to_owned()),
                        cpu,
                        memory,
                        processes,
                        quota_readout(&container_quota_view(container)),
                    ));
                }
                let hidden = rollup.containers.len() - shown;
                if hidden > 0 {
                    out.push_str(&format!("\n{}", more_rows_label(hidden)));
                }
            }
        }
    }
    out
}

/// System-health surface text: filesystem rows (capacity joined from
/// the matching disk metric like GPUI) plus sensor readings.
pub(super) fn health_text(
    filesystems: Option<&FilesystemHealthSnapshot>,
    sensors: Option<&SensorCenterSnapshot>,
    disks: &[DiskMetrics],
    pressure: Option<&SystemPressureSnapshot>,
    units: taskforest_core::core::units::UnitPreferences,
) -> String {
    use taskforest_core::core::units::QuantityFamily;

    let mut out = t("health.title").to_owned();
    match filesystems {
        None => out.push_str(&format!("\n{}", t("status.waiting_for_snapshot"))),
        Some(snapshot) if snapshot.filesystems.is_empty() => {
            out.push_str(&format!("\n{}", t("health.no_filesystems")));
        }
        Some(snapshot) => {
            for filesystem in &snapshot.filesystems {
                let capacity = filesystem_capacity(filesystem, disks).map_or_else(
                    missing_value,
                    |(used_pct, available)| {
                        format!(
                            "{} · {} {}",
                            percent_text(used_pct),
                            units.format_quantity(available, QuantityFamily::Memory, false),
                            t("health.free")
                        )
                    },
                );
                out.push_str(&format!(
                    "\n{} · {} · {} · {} · {}",
                    filesystem.mount_point.display(),
                    filesystem.fs_type,
                    taskmanager_shell::presentation::filesystem_backing_label(
                        filesystem.backing_kind,
                    ),
                    t(filesystem_status_label(filesystem.status)),
                    capacity,
                ));
            }
        }
    }
    match sensors {
        None => out.push_str(&format!("\n{}", t("status.waiting_for_snapshot"))),
        Some(center) if center.readings.is_empty() => {
            out.push_str(&format!("\n{}", t("health.no_readings")));
        }
        Some(center) => {
            for reading in center.readings.iter().take(MAX_ROWS) {
                let value = reading
                    .current_number()
                    .map_or_else(missing_value, |v| format!("{v:.0}"));
                out.push_str(&format!("\n{}: {value}", reading.label()));
            }
        }
    }
    if let Some(bottleneck) = pressure.and_then(use_bottleneck_summary) {
        out.push_str(&format!("\n{}: {}", t("system.use_bottleneck"), bottleneck));
    }
    out
}
