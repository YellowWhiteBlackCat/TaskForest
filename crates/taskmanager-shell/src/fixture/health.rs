//! Deterministic fixtures and English-only copy for capture/headless wiring.

use taskforest_core::core::ScalarObservation;
use taskforest_core::core::metrics::{DiskMetrics, DiskScalarObservations, SmartAvailability};
use taskforest_core::core::smart::{
    SmartSelfTestCapabilities, SmartSelfTestKind, SmartSelfTestPhase, SmartSelfTestReport,
    SmartSelfTestSupport,
};
use taskforest_core::core::storage_depletion::{
    StorageConsumptionSample, StorageDepletionObservation,
};
use taskforest_core::core::storage_health::FilesystemBackingKind;
use taskforest_core::core::storage_pool::{
    StoragePoolKind, StoragePoolMember, StoragePoolMemberStatus, StoragePoolTopology,
};
use taskforest_core::core::system_health::SmartSelfTestObservation;
use taskforest_core::core::{
    DeviceGeneration, DeviceId, DeviceState, DeviceStatus, FailureKind, FilesystemHealth,
    FilesystemHealthSnapshot, FilesystemHealthStatus, SensorCenterSnapshot, SensorDescriptor,
    SensorMagnitude, SensorMeasurementObservation, SensorReading, SensorScale,
};

use taskforest_contract::{CapabilityId, CompositeSourceSnapshot, EventSequence, RequestId};
use taskmanager_application::{
    CorrelatedEvent, PlatformEventBatch, PlatformEventContext, SmartEvent, SmartObservationBatch,
    StorageHealthEvent,
};

#[derive(Clone, Debug)]
pub struct HealthFixture {
    pub filesystems: FilesystemHealthSnapshot,
    pub sensors: SensorCenterSnapshot,
    pub selected_disk: DiskMetrics,
    pub smart_report: SmartSelfTestReport,
}

pub fn health_fixture() -> HealthFixture {
    let now = 1_700_000_000_000;
    let filesystem = |mount: &str,
                      source: &str,
                      fs_type: &str,
                      backing_kind,
                      read_only,
                      errors,
                      status|
     -> FilesystemHealth {
        FilesystemHealth {
            mount_point: mount.into(),
            source: Some(source.into()),
            fs_type: fs_type.into(),
            backing_kind,
            read_only,
            error_count: errors,
            inode_used: None,
            inode_total: None,
            inode_usage_percent: None,
            status,
            state: DeviceState::healthy(now),
            integrity_state: errors
                .map(|_| DeviceState::healthy(now))
                .unwrap_or_default(),
        }
    };
    let sensor = |id: &str,
                  label: &str,
                  descriptor: SensorDescriptor,
                  magnitude: Option<SensorMagnitude>,
                  state: DeviceState| {
        let observation = magnitude.map_or_else(
            || {
                SensorMeasurementObservation::unavailable(
                    descriptor.clone(),
                    state.status.failure().unwrap_or(FailureKind::ProviderFault),
                )
            },
            |magnitude| {
                SensorMeasurementObservation::available(descriptor.clone(), magnitude, now)
                    .unwrap_or_else(|_| {
                        SensorMeasurementObservation::unavailable(
                            descriptor.clone(),
                            FailureKind::ProviderFault,
                        )
                    })
            },
        );
        SensorReading::from_measurement_observation(
            DeviceId::new(format!("capture:{id}")),
            id.into(),
            label.into(),
            observation,
        )
        .with_device_generation(DeviceGeneration::new(1))
    };
    let mut filesystem_list = vec![
        filesystem(
            "/",
            "/dev/nvme0n1p2",
            "ext4",
            FilesystemBackingKind::PhysicalBlock,
            Some(false),
            Some(0),
            FilesystemHealthStatus::Healthy,
        ),
        filesystem(
            "/srv/archive",
            "/dev/sdb1",
            "xfs",
            FilesystemBackingKind::PhysicalBlock,
            Some(true),
            None,
            FilesystemHealthStatus::ReadOnly,
        ),
        filesystem(
            "/media/backup",
            "/dev/sdc1",
            "ext4",
            FilesystemBackingKind::PhysicalBlock,
            Some(false),
            Some(3),
            FilesystemHealthStatus::ErrorsReported,
        ),
        filesystem(
            "/dev/shm",
            "tmpfs",
            "tmpfs",
            FilesystemBackingKind::Tmpfs,
            Some(false),
            None,
            FilesystemHealthStatus::Healthy,
        ),
    ];
    if let Some(archive) = filesystem_list.get_mut(1) {
        archive.inode_used = Some(24_000);
        archive.inode_total = Some(100_000);
        archive.inode_usage_percent = Some(24.0);
    }
    HealthFixture {
        filesystems: FilesystemHealthSnapshot {
            state: DeviceState::healthy(now),
            filesystems: filesystem_list,
            pools: Vec::new(),
        },
        sensors: SensorCenterSnapshot {
            state: DeviceState::healthy(now),
            timestamp_ms: now,
            readings: vec![
                sensor(
                    "temp:package",
                    "CPU package",
                    SensorDescriptor::temperature(SensorScale::IDENTITY),
                    Some(SensorMagnitude::Decimal(67.5)),
                    DeviceState::healthy(now),
                ),
                sensor(
                    "fan:cpu",
                    "CPU fan",
                    SensorDescriptor::fan_speed(SensorScale::IDENTITY),
                    Some(SensorMagnitude::Unsigned(1_380)),
                    DeviceState::healthy(now),
                ),
                sensor(
                    "fan:chassis",
                    "Chassis fan",
                    SensorDescriptor::fan_speed(SensorScale::IDENTITY),
                    None,
                    DeviceState::default().transition(DeviceStatus::PermissionDenied, now),
                ),
                sensor(
                    "power:package",
                    "Package power",
                    SensorDescriptor::power(SensorScale::IDENTITY),
                    Some(SensorMagnitude::Decimal(42.75)),
                    DeviceState::healthy(now),
                ),
            ],
            thermal_control: Default::default(),
            device_lifecycles: Default::default(),
        },
        selected_disk: {
            let mut disk = DiskMetrics::new("nvme0n1");
            disk.device_id = "disk:wwid:capture-nvme".into();
            disk.device_generation = DeviceGeneration::INITIAL;
            disk.device_state = DeviceState::healthy(now);
            disk.disk_type = "NVMe SSD".into();
            disk.model = "Capture NVMe 2 TB".into();
            disk.mount_point = "/".into();
            disk.fs_type = "ext4".into();
            disk.smart_availability = SmartAvailability::Available;
            disk.smart_self_test_capabilities = SmartSelfTestCapabilities {
                short: SmartSelfTestSupport::Supported,
                extended: SmartSelfTestSupport::Supported,
                conveyance: SmartSelfTestSupport::Unsupported,
            };
            disk.smart_state = DeviceState::healthy(now);
            disk.smart_temperature_c = Some(39.0);
            disk.apply_scalar_observations(DiskScalarObservations {
                capacity_bytes: ScalarObservation::available(2_000_000_000_000, now),
                available_bytes: ScalarObservation::available(625_000_000_000, now),
                ..Default::default()
            });
            disk
        },
        smart_report: SmartSelfTestReport {
            state: DeviceState::healthy(now),
            phase: SmartSelfTestPhase::Completed,
            kind: Some(SmartSelfTestKind::Extended),
            progress_pct: Some(100.0),
            lifetime_hours: Some(12_876),
            first_error_lba: None,
            failure: None,
        },
    }
}

/// Deterministic storage-pool topology fixture used by the health capture.
pub fn storage_pool_fixture(now_ms: u64) -> Vec<StoragePoolTopology> {
    vec![
        StoragePoolTopology {
            id: "md0".into(),
            kind: StoragePoolKind::Raid,
            label: "md0".into(),
            level: Some("raid1".into()),
            members: vec![
                StoragePoolMember {
                    device: "sda1".into(),
                    status: StoragePoolMemberStatus::Online,
                },
                StoragePoolMember {
                    device: "sdb1".into(),
                    status: StoragePoolMemberStatus::Failed,
                },
            ],
            rebuild_percent: Some(42.5),
            degraded: Some(true),
            state: DeviceState::healthy(now_ms),
        },
        StoragePoolTopology {
            id: "btrfs-fixture".into(),
            kind: StoragePoolKind::Btrfs,
            label: "tank".into(),
            level: None,
            members: vec![
                StoragePoolMember {
                    device: "nvme0n1p1".into(),
                    status: StoragePoolMemberStatus::Online,
                },
                StoragePoolMember {
                    device: "nvme1n1p1".into(),
                    status: StoragePoolMemberStatus::Online,
                },
            ],
            rebuild_percent: None,
            degraded: Some(false),
            state: DeviceState::healthy(now_ms),
        },
    ]
}

/// Install the same non-destructive health observations through owned fixture
/// facts and the normal revisioned storage/SMART fold. No native command runs.
pub fn seed_shell_health(app: &mut crate::ShellApp) {
    seed_shell_health_with_pools(app, Vec::new());
}

/// Install health observations with the deterministic storage-pool topology
/// fixture, for the storage-pool capture and behavior tests.
pub fn seed_shell_storage_pools(app: &mut crate::ShellApp) {
    let now = health_fixture()
        .filesystems
        .state
        .last_success_ms
        .unwrap_or_default();
    seed_shell_health_with_pools(app, storage_pool_fixture(now));
}

fn seed_shell_health_with_pools(app: &mut crate::ShellApp, pools: Vec<StoragePoolTopology>) {
    use crate::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut fixture = health_fixture();
    fixture.filesystems.pools = pools;
    if let Some(mut snapshot) = app.projection().snapshot.clone() {
        snapshot.disks = vec![fixture.selected_disk.clone()];
        seed_projection_fact(app, ProjectionSeedFact::Snapshot(Box::new(Some(snapshot))));
    }
    seed_projection_fact(app, ProjectionSeedFact::Sensors(Some(fixture.sensors)));
    let now = fixture
        .filesystems
        .state
        .last_success_ms
        .unwrap_or_default();
    let observations = fixture.selected_disk.scalar_observations();
    let capacity = observations
        .capacity_bytes
        .current_value()
        .copied()
        .unwrap_or_default();
    let available = observations
        .available_bytes
        .current_value()
        .copied()
        .unwrap_or_default();
    let used = capacity.saturating_sub(available);
    let previous_at = now.saturating_sub(3_600_000);
    const SPACE_GROWTH_BYTES: u64 = 2 * 1024 * 1024 * 1024;
    app.seed_fixture_storage_depletion_observation(&StorageDepletionObservation {
        mount_point: "/".into(),
        space: (capacity > 0 && used >= SPACE_GROWTH_BYTES).then_some(StorageConsumptionSample {
            used: used - SPACE_GROWTH_BYTES,
            capacity,
            observed_at_ms: previous_at,
        }),
        inodes: None,
    });
    let previous_inodes = fixture
        .filesystems
        .filesystems
        .iter()
        .find(|filesystem| filesystem.mount_point == std::path::Path::new("/srv/archive"))
        .and_then(|filesystem| {
            let capacity = filesystem.inode_total?;
            let used = filesystem.inode_used?.saturating_sub(1_000);
            Some(StorageConsumptionSample {
                used,
                capacity,
                observed_at_ms: previous_at,
            })
        });
    app.seed_fixture_storage_depletion_observation(&StorageDepletionObservation {
        mount_point: "/srv/archive".into(),
        space: None,
        inodes: previous_inodes,
    });
    let mut batch = PlatformEventBatch::default();
    batch.storage_health_events.push(CorrelatedEvent::new(
        fixture_event_context(CapabilityId::STORAGE_HEALTH),
        StorageHealthEvent::Snapshot(CompositeSourceSnapshot::new(
            fixture.filesystems,
            Vec::new(),
        )),
    ));
    let (current, _) = app.projection().smart_projection();
    if let Some(revision) = current.revision().checked_next() {
        push_smart_observation_batch(
            &mut batch,
            SmartObservationBatch {
                revision,
                subject: None,
                observations: vec![SmartSelfTestObservation {
                    device_id: fixture.selected_disk.device_id.into(),
                    device_generation: fixture.selected_disk.device_generation,
                    device_key: fixture.selected_disk.name.into(),
                    display_name: fixture.selected_disk.model,
                    report: fixture.smart_report,
                }],
                issues: Vec::new(),
                ended: Vec::new(),
            },
        );
    }
    app.apply_platform_batch(batch);
}

/// Add explicit self-test support to synthetic disk rows for capture and
/// behavior fixtures. The ordinary demo snapshot keeps support unknown.
pub fn seed_smart_self_test_capabilities(app: &mut crate::ShellApp) {
    use crate::fixture::{ProjectionSeedFact, seed_projection_fact};

    let Some(mut snapshot) = app.projection().snapshot.clone() else {
        return;
    };
    for disk in &mut snapshot.disks {
        disk.smart_self_test_capabilities = SmartSelfTestCapabilities {
            short: SmartSelfTestSupport::Supported,
            extended: SmartSelfTestSupport::Supported,
            conveyance: SmartSelfTestSupport::Unsupported,
        };
    }
    seed_projection_fact(app, ProjectionSeedFact::Snapshot(Box::new(Some(snapshot))));
}

/// Seed the demo disk's SMART endurance past its rated life.
///
/// The critical-wear marker rides every surface that paints the endurance,
/// so the capture that proves the marker's paint face needs a disk whose
/// wear actually crossed the level. One seed, four frontends: the four
/// captures prove the same fact instead of four private fixtures.
pub fn seed_wear_critical_disk(snapshot: &mut taskforest_core::core::metrics::SystemSnapshot) {
    let now = snapshot.timestamp_ms;
    let Some(disk) = snapshot.disks.first_mut() else {
        return;
    };
    disk.smart_availability = SmartAvailability::Available;
    disk.smart_state = DeviceState::healthy(now);
    disk.smart_percent_used = Some(104.0);
}

/// Inject one typed SMART observation batch through the normal shell reducer.
///
/// This fixture seam deliberately shares the application's monotonic revision
/// gate with live provider events, so tests and captures cannot resurrect an
/// older report through a second projection path.
pub fn seed_smart_observation_batch(app: &mut crate::ShellApp, smart: SmartObservationBatch) {
    let mut batch = PlatformEventBatch::default();
    push_smart_observation_batch(&mut batch, smart);
    app.apply_platform_batch(batch);
}

fn push_smart_observation_batch(batch: &mut PlatformEventBatch, smart: SmartObservationBatch) {
    batch.smart_events.push(CorrelatedEvent::new(
        fixture_event_context(CapabilityId::SMART),
        SmartEvent::Batch(smart),
    ));
}

fn fixture_event_context(capability: CapabilityId) -> PlatformEventContext {
    PlatformEventContext {
        request_id: RequestId::MIN,
        capability,
        provider: None,
        sequence: EventSequence::new(1),
        observed_at_ms: 1_700_000_000_000,
    }
}

#[cfg(test)]
#[path = "../../tests/headless/fixture_health.rs"]
mod tests;
