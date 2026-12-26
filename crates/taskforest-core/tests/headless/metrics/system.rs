use std::any::TypeId;
use std::collections::{BTreeMap, HashSet};

use super::*;
use crate::core::{
    DeviceId, DeviceLifecycle, DeviceStatus, DiskPartition, FailureKind, ProviderId,
    ScalarObservation, SourceOutcome,
};

fn source(provider: &'static str, outcome: SourceOutcome) -> SourceStatus {
    SourceStatus {
        provider: ProviderId::borrowed(provider),
        outcome,
        item_count: 1,
    }
}

fn host_facts(observed_at_ms: u64) -> HostRuntimeFacts {
    HostRuntimeFacts {
        uptime_secs: ScalarObservation::available(90, observed_at_ms),
        processes: ScalarObservation::available(4, observed_at_ms),
        threads: ScalarObservation::available(12, observed_at_ms),
        pressure: ScalarObservation::default(),
        load_average: ScalarObservation::default(),
        sleep_inhibitors: ScalarObservation::default(),
        usb_runtime_pm: ScalarObservation::default(),
        display_backlights: ScalarObservation::default(),
    }
}

fn current_domains() -> SystemTelemetryDomains {
    SystemTelemetryDomains {
        host: HostRuntimeObservation::current(host_facts(10), 10, Vec::new()),
        cpu: CpuTelemetryObservation::current(CpuMetrics::default(), 20, Vec::new()),
        memory: MemoryTelemetryObservation::current(MemoryMetrics::default(), 30, Vec::new()),
        storage: StorageTelemetryObservation::current(
            Vec::new(),
            40,
            Vec::new(),
            Vec::new(),
            BTreeMap::new(),
        ),
        network: NetworkTelemetryObservation::current(
            Vec::new(),
            50,
            Vec::new(),
            Vec::new(),
            BTreeMap::new(),
        ),
        gpu: GpuTelemetryObservation::current(
            Vec::new(),
            60,
            Vec::new(),
            Vec::new(),
            BTreeMap::new(),
        ),
    }
}

#[test]
fn six_domain_observation_types_are_distinct() {
    let types = HashSet::from([
        TypeId::of::<HostRuntimeObservation>(),
        TypeId::of::<CpuTelemetryObservation>(),
        TypeId::of::<MemoryTelemetryObservation>(),
        TypeId::of::<StorageTelemetryObservation>(),
        TypeId::of::<NetworkTelemetryObservation>(),
        TypeId::of::<GpuTelemetryObservation>(),
    ]);

    assert_eq!(types.len(), 6);
}

#[test]
fn partial_is_current_while_stale_is_last_known_only() {
    let partial = CpuTelemetryObservation::partial(
        CpuMetrics::default(),
        42,
        FailureKind::PermissionDenied,
        vec![
            source(
                "test.z",
                SourceOutcome::Unavailable(FailureKind::PermissionDenied),
            ),
            source("test.a", SourceOutcome::Available),
        ],
    );
    assert!(partial.current_value().is_some());
    assert_eq!(partial.state().observed_at_ms(), Some(42));
    assert_eq!(
        partial.state().failure(),
        Some(FailureKind::PermissionDenied)
    );
    assert_eq!(partial.sources()[0].provider.as_str(), "test.a");

    let stale = CpuTelemetryObservation::stale(
        CpuMetrics::default(),
        21,
        FailureKind::TemporarilyUnavailable,
        Vec::new(),
    );
    assert!(stale.current_value().is_none());
    assert!(stale.last_known_value().is_some());
    assert_eq!(stale.state().observed_at_ms(), None);
    assert_eq!(stale.state().last_success_ms(), Some(21));
}

#[test]
fn compatibility_projection_rejects_stale_or_unavailable_domains() {
    let mut domains = current_domains();
    domains.cpu = CpuTelemetryObservation::stale(
        CpuMetrics::default(),
        20,
        FailureKind::TemporarilyUnavailable,
        Vec::new(),
    );
    assert!(SystemSnapshot::from_current_domains(&domains).is_none());

    domains.cpu = CpuTelemetryObservation::unavailable(FailureKind::PermissionDenied, Vec::new());
    assert!(SystemSnapshot::from_current_domains(&domains).is_none());
}

#[test]
fn compatibility_projection_never_turns_unknown_host_counts_into_zero() {
    let mut domains = current_domains();
    let mut facts = host_facts(10);
    facts.processes = ScalarObservation::unavailable(FailureKind::PermissionDenied);
    domains.host =
        HostRuntimeObservation::partial(facts, 10, FailureKind::PermissionDenied, Vec::new());

    assert!(SystemSnapshot::from_current_domains(&domains).is_none());

    let zero_facts = HostRuntimeFacts {
        uptime_secs: ScalarObservation::available(0, 10),
        processes: ScalarObservation::available(0, 10),
        threads: ScalarObservation::available(0, 10),
        pressure: ScalarObservation::default(),
        load_average: ScalarObservation::default(),
        sleep_inhibitors: ScalarObservation::default(),
        usb_runtime_pm: ScalarObservation::default(),
        display_backlights: ScalarObservation::default(),
    };
    domains.host = HostRuntimeObservation::current(zero_facts, 10, Vec::new());
    let snapshot =
        SystemSnapshot::from_current_domains(&domains).expect("observed zeroes stay current");
    assert_eq!(snapshot.uptime_secs, 0);
    assert_eq!(snapshot.processes, 0);
    assert_eq!(snapshot.threads, Some(0));
}

#[test]
fn compatibility_timestamp_is_latest_domain_time_not_atomic_sample_proof() {
    let domains = current_domains();
    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("all domains are current");

    assert_eq!(domains.host.state().observed_at_ms(), Some(10));
    assert_eq!(domains.cpu.state().observed_at_ms(), Some(20));
    assert_eq!(domains.gpu.state().observed_at_ms(), Some(60));
    assert_eq!(snapshot.timestamp_ms, 60);
}

#[test]
fn compatibility_projection_rebases_partition_children_to_the_parent_generation() {
    let mut partition = DiskPartition::new("nvme0n1p1");
    partition.device_id = "partition:disk:wwid:old:nvme0n1p1".into();
    partition.parent_device_id = "disk:wwid:old".into();
    partition.device_generation = crate::core::DeviceGeneration::new(1);
    let mut disk = DiskMetrics::new("");
    disk.device_id = "disk:wwid:new".into();
    disk.device_generation = crate::core::DeviceGeneration::new(4);
    disk.partitions = vec![partition];
    let mut domains = current_domains();
    domains.storage = StorageTelemetryObservation::current(
        vec![disk],
        40,
        Vec::new(),
        Vec::new(),
        BTreeMap::new(),
    );

    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("all domains are current");
    let partition = &snapshot.disks[0].partitions[0];
    assert_eq!(partition.parent_device_id, "disk:wwid:new");
    assert_eq!(partition.device_id, "partition:disk:wwid:new:nvme0n1p1");
    assert_eq!(partition.device_generation.get(), 4);
}

#[test]
fn device_domains_keep_their_own_lifecycle_and_provider_state() {
    let lifecycle = DeviceLifecycle {
        state: crate::core::DeviceState {
            status: DeviceStatus::Healthy,
            last_success_ms: Some(40),
        },
        ..Default::default()
    };
    let provider_state = ProviderRuntimeState {
        provider: ProviderId::borrowed("test.storage"),
        status: DeviceStatus::Healthy,
        last_success_ms: Some(40),
    };
    let mut domains = current_domains();
    domains.storage = StorageTelemetryObservation::current(
        Vec::new(),
        40,
        Vec::new(),
        vec![provider_state],
        BTreeMap::from([(DeviceId::new("storage:test"), lifecycle)]),
    );

    assert!(domains.network.device_lifecycles().is_empty());
    assert!(domains.gpu.provider_states().is_empty());
    assert_eq!(
        domains.storage.device_lifecycles().get("storage:test"),
        Some(&lifecycle)
    );
    let snapshot =
        SystemSnapshot::from_current_domains(&domains).expect("domain identities are unique");
    assert_eq!(
        snapshot
            .provider_states
            .first()
            .map(|state| state.provider.as_str()),
        Some("test.storage")
    );
    assert_eq!(
        snapshot
            .device_lifecycles
            .get("storage:test")
            .map(|entry| entry.state.status),
        Some(DeviceStatus::Healthy)
    );
}

#[test]
fn sleep_inhibit_audit_survives_the_system_snapshot_assembly() {
    use crate::core::power::{
        SleepInhibitAudit, SleepInhibitor, SleepInhibitorMode, sleep_inhibit_audit,
    };
    let mut domains = current_domains();
    domains.host = HostRuntimeObservation::current(
        HostRuntimeFacts {
            sleep_inhibitors: ScalarObservation::available(
                sleep_inhibit_audit(vec![SleepInhibitor {
                    what: "sleep".into(),
                    who: "OpenCode".into(),
                    why: "session".into(),
                    mode: SleepInhibitorMode::Block,
                    uid: 1000,
                    pid: 7,
                }]),
                10,
            ),
            ..host_facts(10)
        },
        10,
        Vec::new(),
    );
    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("current domains");
    let audit = snapshot
        .sleep_inhibitors
        .as_ref()
        .expect("sleep inhibitors carried from host facts");
    assert_eq!(audit.blocking_count(), 1);
    assert_eq!(audit.inhibitors[0].who, "OpenCode");

    domains.host = HostRuntimeObservation::current(
        HostRuntimeFacts {
            sleep_inhibitors: ScalarObservation::available(SleepInhibitAudit::default(), 10),
            ..host_facts(10)
        },
        10,
        Vec::new(),
    );
    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("current domains");
    assert_eq!(
        snapshot.sleep_inhibitors,
        Some(SleepInhibitAudit::default())
    );

    domains.host = HostRuntimeObservation::current(
        HostRuntimeFacts {
            sleep_inhibitors: ScalarObservation::unavailable(FailureKind::Unsupported),
            ..host_facts(10)
        },
        10,
        Vec::new(),
    );
    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("current domains");
    assert_eq!(
        snapshot.sleep_inhibitors, None,
        "unavailable host source stays absent instead of a fabricated empty audit"
    );
    assert_eq!(
        snapshot.usb_runtime_pm, None,
        "an unrelated unavailable source stays absent as well"
    );
}

#[test]
fn usb_runtime_pm_audit_survives_the_system_snapshot_assembly() {
    use crate::core::power::{
        UsbRuntimePmAudit, UsbRuntimePmControl, UsbRuntimePmDevice, UsbRuntimePmStatus,
        usb_runtime_pm_audit,
    };
    let audit = usb_runtime_pm_audit(vec![UsbRuntimePmDevice {
        bus_id: "3-7".into(),
        vendor_id: Some("3151".into()),
        product_id: Some("5006".into()),
        product: Some("Wireless Keyboard".into()),
        manufacturer: None,
        control: UsbRuntimePmControl::On,
        runtime_status: UsbRuntimePmStatus::Active,
        autosuspend_delay_ms: Some(2000),
    }]);
    let mut domains = current_domains();
    domains.host = HostRuntimeObservation::current(
        HostRuntimeFacts {
            usb_runtime_pm: ScalarObservation::available(audit.clone(), 10),
            ..host_facts(10)
        },
        10,
        Vec::new(),
    );
    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("current domains");
    assert_eq!(snapshot.usb_runtime_pm, Some(audit));
    domains.host = HostRuntimeObservation::current(
        HostRuntimeFacts {
            usb_runtime_pm: ScalarObservation::available(UsbRuntimePmAudit::default(), 10),
            ..host_facts(10)
        },
        10,
        Vec::new(),
    );
    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("current domains");
    assert_eq!(snapshot.usb_runtime_pm, Some(UsbRuntimePmAudit::default()));
    domains.host = HostRuntimeObservation::current(
        HostRuntimeFacts {
            usb_runtime_pm: ScalarObservation::unavailable(FailureKind::Unsupported),
            ..host_facts(10)
        },
        10,
        Vec::new(),
    );
    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("current domains");
    assert_eq!(snapshot.usb_runtime_pm, None);
}

#[test]
fn memory_cross_audit_roundtrips_and_defaults_for_legacy_payloads() {
    use crate::core::metrics::{
        SharedMemoryCrossAudit, SharedMemoryCrossReference, SharedMemoryMappingKind,
    };

    let audit = SharedMemoryCrossAudit {
        segments: vec![SharedMemoryCrossReference {
            kind: SharedMemoryMappingKind::Memfd,
            name: "ring".into(),
            inode: 77,
            pids: vec![42, 43],
            mapping_count: 2,
            mapped_bytes: 8_192,
        }],
        truncated_count: 1,
    };
    let mut domains = current_domains();
    domains.memory = MemoryTelemetryObservation::current(MemoryMetrics::default(), 30, Vec::new())
        .with_shared_memory_cross_audit(audit.clone());
    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("all domains are current");
    assert_eq!(snapshot.shared_memory_cross_audit, audit);

    let mut value = serde_json::to_value(&domains.memory).expect("observation should serialize");
    assert!(
        value.get("shared_memory_cross_audit").is_some(),
        "the owner audit is part of the memory observation wire"
    );
    value
        .as_object_mut()
        .expect("observation object")
        .remove("shared_memory_cross_audit");
    let legacy: MemoryTelemetryObservation =
        serde_json::from_value(value).expect("legacy observation should decode");
    assert!(
        legacy.shared_memory_cross_audit().is_empty(),
        "a payload without the audit decodes as uncollected, never a fabricated segment"
    );
}

#[test]
fn unavailable_state_serializes_without_a_value_or_success_time() {
    let observation = MemoryTelemetryObservation::unavailable(FailureKind::Unsupported, Vec::new());
    let value = serde_json::to_value(&observation).expect("observation should serialize");

    assert_eq!(value["value"]["state"], "unavailable");
    assert_eq!(value["value"]["failure"], "unsupported");
    assert!(value["value"].get("value").is_none());
    assert_eq!(observation.state().last_success_ms(), None);
}

#[test]
fn display_backlight_audit_survives_the_system_snapshot_assembly() {
    use crate::core::power::{
        DisplayBacklightAudit, DisplayBacklightReading, display_backlight_audit,
    };
    let audit = display_backlight_audit(vec![DisplayBacklightReading {
        device: "intel_backlight".into(),
        connector: Some("eDP-1".into()),
        brightness: 171,
        actual_brightness: Some(171),
        max_brightness: 496,
        bl_power: Some(0),
        backlight_type: Some("raw".into()),
        scale: Some("unknown".into()),
    }]);
    let mut domains = current_domains();
    domains.host = HostRuntimeObservation::current(
        HostRuntimeFacts {
            display_backlights: ScalarObservation::available(audit.clone(), 10),
            ..host_facts(10)
        },
        10,
        Vec::new(),
    );
    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("current domains");
    assert_eq!(snapshot.display_backlights, Some(audit));
    domains.host = HostRuntimeObservation::current(
        HostRuntimeFacts {
            display_backlights: ScalarObservation::available(DisplayBacklightAudit::default(), 10),
            ..host_facts(10)
        },
        10,
        Vec::new(),
    );
    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("current domains");
    assert_eq!(
        snapshot.display_backlights,
        Some(DisplayBacklightAudit::default())
    );
    domains.host = HostRuntimeObservation::current(
        HostRuntimeFacts {
            display_backlights: ScalarObservation::unavailable(FailureKind::Unsupported),
            ..host_facts(10)
        },
        10,
        Vec::new(),
    );
    let snapshot = SystemSnapshot::from_current_domains(&domains).expect("current domains");
    assert_eq!(snapshot.display_backlights, None);
}
