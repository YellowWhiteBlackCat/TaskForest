//! test-intent: behavior
//!
//! The shared demo builders must produce the same typed projection and a
//! useful bounded history window for every frontend that consumes them.

use super::*;
use taskforest_contract::{CapabilityId, CapabilityStatus};
use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::core::identity::DeviceId;
use taskmanager_application::i18n;

use crate::presentation::{msr_thermal_status_segments, msr_thermal_status_summary};
use taskmanager_telemetry_store::live_graph::{LiveGraphHistory, MetricSeries};

/// The demo/capture bootstrap seeds the real-time thermal-status readout
/// through the real request-session path, so the new row is visible in every
/// frontend's evidence frame. The seed is explicitly synthetic (demo mode
/// never invokes the privileged lane) and carries BOTH states in one frame:
/// CPU 0 asserted and CPU 1 unreadable (the honest dash). Both shell tracks
/// must fold to the identical summary and the identical per-node segments.
#[test]
fn demo_seeds_the_synthetic_thermal_status_readout() {
    i18n::set_language(i18n::Language::En);
    let expected = Some("CPU 0 Asserted | CPU 1 —");
    let expected_segments = vec!["CPU 0 Asserted", "CPU 1 —"];
    assert_eq!(
        msr_thermal_status_summary(demo_app().msr_readout_state()).as_deref(),
        expected,
        "the composed demo track must seed the asserted + unreadable readout"
    );
    assert_eq!(
        msr_thermal_status_segments(demo_app().msr_readout_state()),
        expected_segments,
        "the composed demo track must expose one paintable segment per node"
    );
    assert_eq!(
        msr_thermal_status_summary(demo_direct_track().msr_readout_state()).as_deref(),
        expected,
        "the direct demo track must fold the identical synthetic readout"
    );
    assert_eq!(
        msr_thermal_status_segments(demo_direct_track().msr_readout_state()),
        expected_segments,
        "the direct demo track must expose the identical per-node segments"
    );
}

#[test]
fn demo_notice_uses_the_shared_locale_in_both_shell_tracks() {
    for (language, expected) in [
        (i18n::Language::En, "Demo snapshot · no host actions"),
        (i18n::Language::Zh, "演示快照 · 无主机操作"),
    ] {
        i18n::set_language(language);
        let composed = demo_app();
        assert_eq!(
            composed.feedback_notice().map(|notice| notice.text()),
            Some(expected),
            "composed demo feedback must use the active shared locale"
        );

        let direct = demo_direct_track();
        assert_eq!(
            direct.feedback_notice().map(|notice| notice.text()),
            Some(expected),
            "direct-track demo feedback must use the same active locale"
        );
    }
    i18n::set_language(i18n::Language::En);
}

#[test]
fn direct_demo_contains_the_shared_product_projection() {
    let track = demo_direct_track();
    let projection = track.projection();

    assert!(projection.snapshot.is_some());
    assert!(projection.hardware.is_some());
    assert!(
        projection
            .processes
            .as_ref()
            .is_some_and(|rows| !rows.is_empty())
    );
    assert!(
        projection
            .services
            .as_ref()
            .is_some_and(|rows| !rows.is_empty())
    );
    assert!(
        projection
            .startup_entries
            .as_ref()
            .is_some_and(|rows| !rows.is_empty())
    );
    assert!(
        projection
            .sessions
            .as_ref()
            .is_some_and(|rows| !rows.is_empty())
    );
    assert!(track.visible_processes().len() >= 2);
    assert_eq!(
        projection.capability_status(&CapabilityId::TELEMETRY_GPU_ENGINES),
        Some(CapabilityStatus::RequiresEscalation)
    );

    let gpu = projection
        .snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.gpu.first())
        .expect("demo GPU snapshot");
    assert_eq!(
        gpu.device_state.status,
        DeviceStatus::Healthy,
        "available demo GPU metrics carry a healthy device-source state"
    );
    assert!(
        gpu.current_utilization_pct().is_some(),
        "the demo GPU status matches its measured utilization"
    );
}

#[test]
fn demo_telemetry_contains_measured_chart_windows() {
    let (store, _ingestor) = demo_telemetry();

    assert!(store.system_history.cpu_usage().samples().len() >= 2);
    assert!(store.system_history.memory_usage().samples().len() >= 2);
    assert!(store.system_history.storage_rate_total().samples().len() >= 2);
    assert!(store.system_history.network_rate_total().samples().len() >= 2);

    let disk = DeviceId::new("disk:demo:nvme0");
    assert!(
        store
            .system_history
            .storage_rate(&disk)
            .is_some_and(|history| history.samples().len() >= 2)
    );
}

/// GPUI's standalone demo store and the composed track's shell history must
/// expose the same accepted waveform. Different frontends may use different
/// read adapters, but a different sample sequence is a second demo data
/// regime and would make sparkline/headline capture comparisons meaningless.
#[test]
fn both_demo_tracks_read_the_same_history_sequence() {
    let composed = demo_app();
    let (store, _ingestor) = demo_telemetry();
    for series in [
        MetricSeries::CpuUsagePercent,
        MetricSeries::MemoryUsagePercent,
        MetricSeries::DiskBytesPerSec,
        MetricSeries::NetworkBytesPerSec,
        MetricSeries::GpuUsagePercent,
    ] {
        let shell_window = composed.history.series(series);
        let standalone = LiveGraphHistory::from_store(std::sync::Arc::clone(&store), 600);
        let store_window = standalone.series(series);
        assert_eq!(
            shell_window.len(),
            25,
            "{series:?}: the shared demo history owns one seed frame and 24 adjacent frames"
        );
        assert_eq!(
            shell_window, store_window,
            "{series:?}: GPUI and Bevy must read identical accepted demo samples"
        );
    }
    let cpu = composed
        .history
        .series(MetricSeries::CpuUsagePercent)
        .into_iter()
        .map(|value| value.round() as i32)
        .collect::<Vec<_>>();
    assert_ne!(
        cpu.first().copied(),
        cpu.get(1).copied(),
        "the shared sequence is a real waveform, not repeated flat frames"
    );
    assert_eq!(
        cpu.last().copied(),
        Some(37),
        "the waveform tail returns to the current CPU fact"
    );
}

/// The demo device list is a long-tail topology: two disks, two adapters,
/// one battery and one fan channel, all under the owner's `family:identity`
/// key prefix so the single `DeviceFamily` icon mapping covers them.
#[test]
fn demo_devices_cover_the_long_tail_family_keys() {
    let app = demo_app();
    let projection = app.projection();
    let snapshot = projection.snapshot.as_ref().expect("demo snapshot");
    let disk_ids: Vec<&str> = snapshot
        .disks
        .iter()
        .map(|disk| disk.device_id.as_str())
        .collect();
    assert_eq!(
        disk_ids,
        ["disk:demo:nvme0", "disk:demo:sata"],
        "two distinct demo disks with the owner's family prefix"
    );
    let net_ids: Vec<&str> = snapshot
        .networks
        .iter()
        .map(|net| &*net.device_id)
        .collect();
    assert_eq!(
        net_ids,
        ["network:demo:wlan0", "network:demo:eth0"],
        "wireless and wired adapters with the owner's family prefix"
    );
    let batteries = &projection
        .power_supplies
        .as_ref()
        .expect("demo battery")
        .batteries;
    assert_eq!(batteries.len(), 1);
    assert_eq!(batteries[0].id, "BAT0");
    assert_eq!(batteries[0].current_capacity_pct(), Some(78));
    let readings = &projection.sensors.as_ref().expect("demo sensors").readings;
    let fan = readings
        .iter()
        .find(|reading| reading.id() == "cpu_fan")
        .expect("demo fan channel");
    assert_eq!(readings.len(), 2, "fan plus its companion temperature");
    assert_eq!(
        fan.device_id().as_str(),
        readings
            .iter()
            .find(|reading| reading.id() == "package_temp")
            .expect("companion temperature")
            .device_id()
            .as_str(),
        "the fan's temperature lane shares its device identity"
    );
    // These are synthetic demo facts, never a live provider read.
    assert!(
        i18n::t("status.demo_snapshot").contains('·'),
        "demo snapshot copy keeps its separator"
    );
}

/// Every long-tail device and dynamic channel owns a deterministic history
/// waveform, so the sidebar thumbnails and detail pages have real curves.
#[test]
fn demo_history_covers_every_long_tail_device_and_dynamic_channel() {
    let app = demo_app();
    let history = &app.history.store().system_history;
    for id in [
        "disk:demo:nvme0",
        "disk:demo:sata",
        "network:demo:wlan0",
        "network:demo:eth0",
    ] {
        let device = DeviceId::new(id.to_owned());
        assert!(
            history
                .storage_rate(&device)
                .or_else(|| history.network_rate(&device))
                .is_some_and(|series| series.samples().len() >= 2),
            "{id} owns a deterministic history window"
        );
    }
    // The power-supply and sensor channels live in the dynamic history
    // domains: they are runtime-device channels, not part of the correlated
    // per-domain series.
    let dynamic = history.dynamic_history();
    let battery = DeviceId::new("BAT0".to_owned());
    assert!(
        dynamic
            .battery_capacity_pct(&battery)
            .is_some_and(|series| series.samples().len() >= 2)
    );
    assert!(
        dynamic
            .battery_power_w(&battery)
            .is_some_and(|series| series.samples().len() >= 2)
    );
    for channel in ["cpu_fan", "package_temp"] {
        let id = DeviceId::new(channel.to_owned());
        assert!(
            dynamic
                .fan_rpm(&id)
                .or_else(|| dynamic.fan_temperature_c(&id))
                .is_some_and(|series| series.samples().len() >= 2),
            "{channel} owns a deterministic history window"
        );
    }
}

/// Per-core history is a set of independent deterministic waveforms, not
/// copies of the global curve shifted by a constant index.
#[test]
fn demo_per_core_history_carries_real_variance() {
    let app = demo_app();
    let cores = app.history.store().system_history.cpu_core_usage();
    assert_eq!(cores.len(), 22, "the demo topology has 22 logical cores");
    for (index, core) in cores.iter().enumerate() {
        let values: Vec<f32> = core
            .samples()
            .into_iter()
            .filter_map(|sample| sample.value.filter(|value| value.is_finite()))
            .collect();
        assert_eq!(values.len(), 25, "core {index} spans the whole demo window");
        let distinct = values
            .iter()
            .map(|value| value.round() as i32)
            .collect::<std::collections::BTreeSet<_>>();
        assert!(
            distinct.len() >= 4,
            "core {index} has a real waveform, not a constant: {values:?}"
        );
    }
    let first: Vec<i32> = cores[0]
        .samples()
        .into_iter()
        .filter_map(|sample| sample.value.map(|value| value.round() as i32))
        .collect();
    let second: Vec<i32> = cores[1]
        .samples()
        .into_iter()
        .filter_map(|sample| sample.value.map(|value| value.round() as i32))
        .collect();
    let deltas: Vec<i32> = first.iter().zip(&second).map(|(a, b)| a - b).collect();
    assert!(
        deltas.iter().max().copied().unwrap_or(0) - deltas.iter().min().copied().unwrap_or(0) >= 5,
        "neighbouring cores do not move in lockstep: {deltas:?}"
    );
}
