//! Containers and system-health surface projections for the bridge.
//!
//! Both bars fold the shared shell projection facts (container
//! rollup, filesystem health, sensor center) with the same row
//! formatters GPUI's containers/health pages use; typed absence
//! renders through the owner state lines, never fabricated rows.

use taskforest_core::core::metrics::{DiskMetrics, ScalarAvailability};
use taskforest_core::core::percent::{percent_text, precise_percent_text};
use taskforest_core::core::smart::{SmartSelfTestKind, SmartSelfTestPhase};
use taskforest_core::core::storage_depletion::StorageDepletionProjection;
use taskforest_core::core::storage_health::{FilesystemHealth, FilesystemHealthStatus};
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskforest_core::core::{ContainerRollup, DeviceStatus, IsolationKind};
use taskmanager_application::SmartObservationProjection;
use taskmanager_application::i18n::{more_rows_label, t};
use taskmanager_shell::presentation::container_quota::{container_quota_view, quota_readout};
use taskmanager_shell::presentation::{
    device_status_i18n_key, filesystem_backing_label, missing_value, use_bottleneck_summary,
};

use super::perf::filesystem_space_text;
use super::{MAX_ROWS, SmartLease, SystemGroup, SystemIntent, SystemRow, SystemTone};
use taskmanager_shell::ShellApp;
use taskmanager_shell::presentation::health_review::{sensor_groups, storage_groups};
use taskmanager_shell::presentation::smart::self_test_supported;
use taskmanager_shell::presentation::storage_depletion::depletion_rows;
use taskmanager_shell::presentation::storage_health::{
    PartitionHealthFact, partition_health_facts,
};
use taskmanager_shell::presentation::storage_pool::{storage_pool_rows, storage_pool_summary};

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

/// One container row: the typed facts a reader scans.
///
/// The containers panel used to flatten every container into one text
/// line with separators, so a reader had to know the field order to
/// read it. These rows carry the fields by name, and the panel renders
/// them as a mark, the container's identity and its measured facts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerRow {
    /// Stable rollup key (the cgroup-relative locator).
    pub key: String,
    /// The container's display label.
    pub name: String,
    /// The runtime family, when the platform recognized one.
    pub runtime: Option<String>,
    /// Aggregated CPU share, formatted; absent stays a typed dash.
    pub cpu: String,
    /// Resident memory, formatted; absent stays a typed dash.
    pub memory: String,
    /// The number of member processes, when membership was enumerable.
    pub processes: Option<u32>,
    /// The declared quota readout, when the container declares one.
    pub quota: String,
}

/// The containers surface's typed rows plus its own state line.
///
/// `None` means the rollup itself is unavailable; an empty `rows` with a
/// state means the host is healthy but holds no containers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerSurface {
    /// The owner's state line (waiting, unsupported, denied, empty, …).
    pub state: String,
    /// The container rows, in the owner's order.
    pub rows: Vec<ContainerRow>,
}

/// Project the containers rollup into typed rows.
pub(super) fn containers_surface(
    rollup: Option<&ContainerRollup>,
    units: UnitPreferences,
) -> ContainerSurface {
    let Some(rollup) = rollup else {
        return ContainerSurface {
            state: t("status.waiting_for_snapshot").to_owned(),
            rows: Vec::new(),
        };
    };
    match rollup.state.status {
        DeviceStatus::Unsupported => ContainerSurface {
            state: t("containers.unsupported").to_owned(),
            rows: Vec::new(),
        },
        DeviceStatus::PermissionDenied => ContainerSurface {
            state: t("containers.permission_denied").to_owned(),
            rows: Vec::new(),
        },
        DeviceStatus::Stale => ContainerSurface {
            state: t("containers.unavailable").to_owned(),
            rows: Vec::new(),
        },
        DeviceStatus::Healthy | DeviceStatus::MissingTool => {
            if rollup.containers.is_empty() {
                return ContainerSurface {
                    state: t("containers.no_containers").to_owned(),
                    rows: Vec::new(),
                };
            }
            let shown = rollup.containers.len().min(MAX_ROWS);
            let rows = rollup.containers[..shown]
                .iter()
                .map(|container| ContainerRow {
                    key: container.id.clone(),
                    name: container.name.clone(),
                    runtime: container
                        .runtime
                        .as_ref()
                        .map(|kind| runtime_label(kind).to_owned()),
                    cpu: match container.cpu_percentage.availability() {
                        ScalarAvailability::Available | ScalarAvailability::Partial(_) => container
                            .cpu_percentage
                            .current_value()
                            .copied()
                            .map_or_else(missing_value, precise_percent_text),
                        _ => missing_value(),
                    },
                    memory: container
                        .memory_bytes
                        .current_value()
                        .map_or_else(missing_value, |bytes| {
                            units.format_quantity(*bytes, QuantityFamily::Memory, false)
                        }),
                    processes: (!container.member_pids.is_empty())
                        .then_some(container.member_pids.len() as u32),
                    quota: quota_readout(&container_quota_view(container)),
                })
                .collect();
            ContainerSurface {
                state: String::new(),
                rows,
            }
        }
    }
}

/// Containers surface text mirroring GPUI's containers page states
/// and row cells (typed absence stays a dash, never a zero).
pub(super) fn containers_text(rollup: Option<&ContainerRollup>, units: UnitPreferences) -> String {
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

/// Same storage/sensor facts for the main System tab and the local
/// Health panel. Missing inventory, known empty inventory and stale
/// rows are different observations.
pub(super) fn health_groups(
    shell: &ShellApp,
    units: UnitPreferences,
    selected_device: Option<&str>,
) -> Vec<SystemGroup> {
    let store = shell.projection();
    let snapshot = store.snapshot.as_ref();
    let disks = snapshot.map_or(&[][..], |snap| snap.disks.as_slice());
    let waiting = || SystemRow::note(t("status.waiting_for_snapshot"), SystemTone::Quiet);
    let mut groups = Vec::new();
    if let Some((filesystems, _)) = store.storage_health_projection() {
        let mut status = vec![status_row(filesystems.state.status)];
        if filesystems.filesystems.is_empty() {
            status.push(SystemRow::note(
                t("health.no_filesystems"),
                SystemTone::Quiet,
            ));
        }
        groups.push(SystemGroup::report(t("health.storage"), status));
        if !filesystems.pools.is_empty() {
            groups.push(SystemGroup::report(
                t("health.storage_pools"),
                vec![status_row(filesystems.state.status)],
            ));
        }
        for pool in filesystems.pools.iter().take(MAX_ROWS) {
            let title = format!("{} · {}", pool.label, storage_pool_summary(pool));
            let rows = storage_pool_rows(pool)
                .into_iter()
                .map(|(label, value)| SystemRow::fact(label, value))
                .collect();
            groups.push(SystemGroup::report(title, rows));
        }
        let partitions = partition_health_facts(disks, Some(filesystems));
        groups.extend(filesystems.filesystems.iter().take(MAX_ROWS).map(|fs| {
            let depletion = store.storage_depletion_projection(&fs.mount_point);
            filesystem_group(fs, &partitions, disks, units, depletion)
        }));
    } else {
        groups.push(SystemGroup::report(t("health.storage"), vec![waiting()]));
    }
    let (smart, _) = store.smart_projection();
    if let Some(group) = smart_self_test_group(selected_device, smart, disks) {
        groups.push(group);
    }
    // The shared owner attaches SMART reports only to an exact current
    // generation. The first entry is the storage empty-state placeholder
    // for this report-only read, already painted above.
    groups.extend(
        storage_groups(None, disks, smart.observations())
            .into_iter()
            .skip(1)
            .map(|group| {
                SystemGroup::report(
                    group.title,
                    group
                        .rows
                        .into_iter()
                        .map(|row| SystemRow::fact(row.label, row.value))
                        .collect(),
                )
            }),
    );

    if let Some(sensors) = &store.sensors {
        groups.push(SystemGroup::report(
            t("health.sensors"),
            vec![status_row(sensors.state.status)],
        ));
        groups.extend(sensor_groups(Some(sensors)).into_iter().map(|group| {
            SystemGroup::report(
                group.title,
                group
                    .rows
                    .into_iter()
                    .take(MAX_ROWS)
                    .map(|row| SystemRow::fact(row.label, row.value))
                    .collect(),
            )
        }));
    } else {
        groups.push(SystemGroup::report(t("health.sensors"), vec![waiting()]));
    }
    if let Some(bottleneck) = snapshot
        .and_then(|snap| snap.pressure.as_ref())
        .and_then(use_bottleneck_summary)
    {
        groups.push(SystemGroup {
            rows: vec![SystemRow::Fact {
                label: t("system.use_bottleneck").to_owned(),
                value: bottleneck,
                tone: SystemTone::Warning,
            }],
            ..SystemGroup::default()
        });
    }
    groups
}

/// Offer SMART tests only when the selected disk carries explicit
/// support evidence. The lease freezes identity and generation; the owner
/// revalidates it before submitting the confirmed provider effect.
fn smart_self_test_group(
    selected_device: Option<&str>,
    smart: &SmartObservationProjection,
    disks: &[DiskMetrics],
) -> Option<SystemGroup> {
    let selected_id = selected_device.and_then(|key| key.strip_prefix("disk:"));
    let disk = selected_id
        .and_then(|id| disks.iter().find(|disk| disk.device_id == id))
        .or_else(|| disks.first())?;
    let lease = SmartLease::admit(disk)?;
    let running = smart.observations().iter().any(|observation| {
        observation.device_id.as_str() == disk.device_id
            && observation.device_generation == disk.device_generation
            && observation.report.phase == SmartSelfTestPhase::Running
    });
    let has_report = smart.observations().iter().any(|observation| {
        observation.device_id.as_str() == disk.device_id
            && observation.device_generation == disk.device_generation
    });
    let choices = [
        (
            SmartSelfTestKind::Short,
            "health-short-test",
            "health.short_test",
        ),
        (
            SmartSelfTestKind::Extended,
            "health-extended-test",
            "health.extended_test",
        ),
    ]
    .into_iter()
    .filter(|(kind, _, _)| self_test_supported(disk, *kind))
    .map(|(kind, id, label)| {
        let mut choice = super::SystemChoice::new(
            id,
            t(label),
            SystemIntent::SmartSelfTest {
                lease: lease.clone(),
                kind,
            },
        );
        choice.enabled = !running;
        choice.tone = if running {
            SystemTone::Quiet
        } else {
            SystemTone::Normal
        };
        choice
    })
    .collect::<Vec<_>>();
    if choices.is_empty() {
        return None;
    }
    let mut rows = Vec::with_capacity(usize::from(!has_report) + 2);
    if !has_report {
        rows.push(SystemRow::Fact {
            label: t("common.status").to_owned(),
            value: t("health.unavailable").to_owned(),
            tone: SystemTone::Quiet,
        });
    }
    rows.push(SystemRow::note(
        t("health.confirmation_required"),
        SystemTone::Quiet,
    ));
    rows.push(SystemRow::Choices(choices));
    Some(SystemGroup::report(t("health.smart_self_test"), rows))
}

fn status_row(status: DeviceStatus) -> SystemRow {
    let tone = match status {
        DeviceStatus::Healthy => SystemTone::Normal,
        DeviceStatus::Stale | DeviceStatus::MissingTool => SystemTone::Warning,
        DeviceStatus::PermissionDenied => SystemTone::Danger,
        DeviceStatus::Unsupported => SystemTone::Quiet,
    };
    SystemRow::Fact {
        label: t("common.status").to_owned(),
        value: t(device_status_i18n_key(status)).to_owned(),
        tone,
    }
}

fn filesystem_group(
    fs: &FilesystemHealth,
    partitions: &[PartitionHealthFact<'_>],
    disks: &[DiskMetrics],
    units: UnitPreferences,
    depletion: Option<StorageDepletionProjection>,
) -> SystemGroup {
    let title = format!(
        "{} · {} · {}",
        fs.mount_point.display(),
        fs.fs_type,
        filesystem_backing_label(fs.backing_kind)
    );
    let status = SystemRow::Fact {
        label: t("common.status").to_owned(),
        value: t(filesystem_status_label(fs.status)).to_owned(),
        tone: match fs.status {
            FilesystemHealthStatus::Healthy => SystemTone::Normal,
            FilesystemHealthStatus::ReadOnly => SystemTone::Warning,
            FilesystemHealthStatus::ErrorsReported => SystemTone::Danger,
        },
    };
    let space = filesystem_space_text(fs, partitions, disks, units);
    let inodes = fs
        .inode_usage_percent
        .filter(|v| v.is_finite())
        .map_or_else(missing_value, percent_text);
    let read_only = fs.read_only.map_or_else(missing_value, |v| {
        t(if v { "common.yes" } else { "common.no" }).to_owned()
    });
    let mut rows = vec![
        status,
        SystemRow::fact(
            t("health.source"),
            fs.source
                .as_ref()
                .map_or_else(missing_value, |path| path.display().to_string()),
        ),
        SystemRow::fact(t("health.space"), space),
        SystemRow::fact(t("health.inodes"), inodes),
        SystemRow::fact(t("health.read_only"), read_only),
        SystemRow::fact(
            t("health.errors"),
            fs.error_count.map_or_else(missing_value, |n| n.to_string()),
        ),
    ];
    if let Some(projection) = depletion {
        rows.extend(
            depletion_rows(&projection)
                .into_iter()
                .map(|(label, value)| SystemRow::fact(label, value)),
        );
    }
    if fs.state.status != DeviceStatus::Healthy {
        rows.insert(1, status_row(fs.state.status));
    }
    SystemGroup::report(title, rows)
}

pub(super) fn health_text(groups: &[SystemGroup]) -> String {
    let mut lines = vec![t("health.title").to_owned()];
    for group in groups {
        lines.extend(group.title.iter().cloned());
        lines.extend(group.rows.iter().map(SystemRow::text));
    }
    lines.join("\n")
}
