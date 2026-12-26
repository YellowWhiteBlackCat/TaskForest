//! Deterministic synthetic battery and fan channels for the demo snapshot.
//!
//! These are FIXTURE facts, not a live power or sensor read: demo mode never
//! invokes a platform provider. Keys use the owner's `family:identity` form so
//! the frontend's `DeviceFamily` mapping resolves them without a second table.

use taskforest_core::core::ScalarObservation;
use taskforest_core::core::device_state::DeviceState;
use taskforest_core::core::identity::{DeviceGeneration, DeviceId};
use taskforest_core::core::metrics::{
    DiskMetrics, DiskScalarObservations, NetworkAdapterType, NetworkMetrics,
    NetworkScalarObservations, NetworkWirelessObservations, OptionalObservation,
};
use taskforest_core::core::power::{BatteryInfo, BatteryScalarObservations, PowerSupplySnapshot};
use taskforest_core::core::sensors::{
    SensorCenterSnapshot, SensorDescriptor, SensorMagnitude, SensorMeasurementObservation,
    SensorReading, SensorScale,
};

const DEMO_TS: u64 = 1_785_292_800_000;
const GIB: u64 = 1024 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;
const THERMAL_DEVICE: &str = "demo:thermal:package";

/// Two synthetic storage devices, both carrying the owner's `disk:` key
/// prefix and generation-scoped identity.
pub(super) fn disks() -> Vec<DiskMetrics> {
    let mut primary = DiskMetrics::new("nvme0n1");
    primary.device_id = "disk:demo:nvme0".into();
    primary.disk_type = "NVMe SSD".into();
    primary.model = "TiPro9000 2TB".into();
    primary.mount_point = "/".into();
    primary.device_generation = DeviceGeneration::new(1);
    primary.apply_scalar_observations(DiskScalarObservations {
        capacity_bytes: ScalarObservation::available(2_000 * GIB, DEMO_TS),
        available_bytes: ScalarObservation::available(1_240 * GIB, DEMO_TS),
        read_bytes_per_sec: ScalarObservation::available(84 * MIB, DEMO_TS),
        write_bytes_per_sec: ScalarObservation::available(31 * MIB, DEMO_TS),
        active_time_pct: ScalarObservation::available(12.7, DEMO_TS),
        response_time_ms: ScalarObservation::available(240.0, DEMO_TS),
        average_queue_depth: ScalarObservation::available(3.25, DEMO_TS),
        service_time_ms: ScalarObservation::available(1.8, DEMO_TS),
        ..Default::default()
    });

    let mut secondary = DiskMetrics::new("sda1");
    secondary.device_id = "disk:demo:sata".into();
    secondary.disk_type = "SATA SSD".into();
    secondary.model = "870 EVO 1TB".into();
    secondary.mount_point = "/data".into();
    secondary.device_generation = DeviceGeneration::new(1);
    secondary.apply_scalar_observations(DiskScalarObservations {
        capacity_bytes: ScalarObservation::available(1_000 * GIB, DEMO_TS),
        available_bytes: ScalarObservation::available(640 * GIB, DEMO_TS),
        read_bytes_per_sec: ScalarObservation::available(18 * MIB, DEMO_TS),
        write_bytes_per_sec: ScalarObservation::available(7 * MIB, DEMO_TS),
        active_time_pct: ScalarObservation::available(4.2, DEMO_TS),
        response_time_ms: ScalarObservation::available(860.0, DEMO_TS),
        average_queue_depth: ScalarObservation::available(1.1, DEMO_TS),
        service_time_ms: ScalarObservation::available(3.4, DEMO_TS),
        ..Default::default()
    });
    vec![primary, secondary]
}

/// Two synthetic network adapters: wireless and wired, both with the owner's
/// `network:` key prefix and generation-scoped identity.
pub(super) fn networks() -> Vec<NetworkMetrics> {
    let mut wifi = NetworkMetrics::new("wlan0");
    wifi.device_id = "network:demo:wlan0".into();
    wifi.ipv4_addr = Some("192.168.1.42".into());
    wifi.device_generation = DeviceGeneration::new(1);
    wifi.apply_observations(
        NetworkAdapterType::WiFi,
        NetworkScalarObservations {
            rx_bytes_per_sec: ScalarObservation::available(12 * MIB, DEMO_TS),
            tx_bytes_per_sec: ScalarObservation::available(2 * MIB, DEMO_TS),
            link_up: ScalarObservation::available(true, DEMO_TS),
            ..Default::default()
        },
        NetworkWirelessObservations {
            association: OptionalObservation::present(true, DEMO_TS),
            ssid: OptionalObservation::present("TaskForest Lab".into(), DEMO_TS),
            ..Default::default()
        },
    );

    let mut wired = NetworkMetrics::new("eth0");
    wired.device_id = "network:demo:eth0".into();
    wired.ipv4_addr = Some("10.0.0.24".into());
    wired.device_generation = DeviceGeneration::new(1);
    wired.apply_observations(
        NetworkAdapterType::Ethernet,
        NetworkScalarObservations {
            rx_bytes_per_sec: ScalarObservation::available(28 * MIB, DEMO_TS),
            tx_bytes_per_sec: ScalarObservation::available(9 * MIB, DEMO_TS),
            link_up: ScalarObservation::available(true, DEMO_TS),
            link_speed_mbps: ScalarObservation::available(2_500, DEMO_TS),
            ..Default::default()
        },
        NetworkWirelessObservations::default(),
    );
    vec![wifi, wired]
}

/// One synthetic battery: `battery:BAT0` is the sidebar key.
pub(super) fn power_supplies() -> PowerSupplySnapshot {
    let mut battery = BatteryInfo::new("BAT0", DeviceState::healthy(DEMO_TS));
    battery.display_name = "Demo Battery".into();
    battery.model_name = "LNV-4ICP5/57/80".into();
    battery.manufacturer = "fixture".into();
    battery.technology = "Li-ion".into();
    battery.status = "Discharging".into();
    battery.device_generation = DeviceGeneration::new(1);
    battery.apply_scalar_observations(BatteryScalarObservations {
        capacity_pct: ScalarObservation::available(78, DEMO_TS),
        voltage_uv: ScalarObservation::available(15_420_000, DEMO_TS),
        power_w: ScalarObservation::available(11.4, DEMO_TS),
        cycle_count: ScalarObservation::available(142, DEMO_TS),
        energy_full_uwh: ScalarObservation::available(64_000_000.0, DEMO_TS),
        energy_full_design_uwh: ScalarObservation::available(68_000_000.0, DEMO_TS),
        time_to_empty_secs: ScalarObservation::available(12_600.0, DEMO_TS),
        ..Default::default()
    });
    PowerSupplySnapshot {
        state: DeviceState::healthy(DEMO_TS),
        timestamp_ms: DEMO_TS,
        batteries: vec![battery],
        device_lifecycles: Default::default(),
    }
}

/// One synthetic fan channel (`fan:cpu_fan`) plus its companion package
/// temperature on the same device identity, so both dynamic lanes project.
pub(super) fn sensors() -> SensorCenterSnapshot {
    let reading =
        |id: &str, label: &str, descriptor: SensorDescriptor, magnitude: SensorMagnitude| {
            SensorReading::from_measurement_observation(
                DeviceId::new(THERMAL_DEVICE),
                id.into(),
                label.into(),
                SensorMeasurementObservation::available(descriptor, magnitude, DEMO_TS)
                    .expect("deterministic demo sensor observation"),
            )
            .with_device_generation(DeviceGeneration::new(1))
        };
    SensorCenterSnapshot {
        state: DeviceState::healthy(DEMO_TS),
        timestamp_ms: DEMO_TS,
        readings: vec![
            reading(
                "cpu_fan",
                "CPU fan",
                SensorDescriptor::fan_speed(SensorScale::IDENTITY),
                SensorMagnitude::Unsigned(1_850),
            ),
            reading(
                "package_temp",
                "CPU package",
                SensorDescriptor::temperature(SensorScale::IDENTITY),
                SensorMagnitude::Decimal(58.5),
            ),
        ],
        thermal_control: Default::default(),
        device_lifecycles: Default::default(),
    }
}
