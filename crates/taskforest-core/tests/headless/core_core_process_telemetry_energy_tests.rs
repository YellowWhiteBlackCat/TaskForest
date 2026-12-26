use super::*;
use crate::core::process_telemetry::{
    ProcessGpuDevice, ProcessThreadInfo, ThreadState, process_wakeup_frequency,
};

fn thread(cpu_percent: Option<f32>) -> ProcessThreadInfo {
    ProcessThreadInfo {
        tid: 1,
        comm: "worker".into(),
        state: ThreadState::Running,
        cpu_time_secs: Some(1.0),
        cpu_percent,
        wchan: None,
        run_queue_wait_ns: None,
        wait_kind: None,
        voluntary_context_switches: None,
        involuntary_context_switches: None,
        nice: None,
        cpu_affinity: None,
        futex_wait: None,
    }
}

fn gpu_device(utilization_pct: Option<f32>) -> ProcessGpuDevice {
    ProcessGpuDevice {
        device_id: "gpu:pci:0000:03:00.0".into(),
        memory_bytes: Some(1024),
        utilization_pct,
        engine_time_ns: None,
    }
}

#[test]
fn energy_impact_score_weights_observed_components_and_bounds() {
    let balanced =
        energy_impact_score(Some(50.0), Some(50.0), Some(50.0)).expect("all components observed");
    assert!((balanced.score - 50.0).abs() < 0.01);
    assert_eq!(balanced.cpu_percent, Some(50.0));
    assert_eq!(balanced.gpu_percent, Some(50.0));
    assert_eq!(balanced.wakeups_per_second, Some(50.0));

    let saturated =
        energy_impact_score(Some(200.0), Some(250.0), Some(1000.0)).expect("observed components");
    assert!((saturated.score - 100.0).abs() < 0.01);
    assert_eq!(saturated.cpu_percent, Some(200.0));
    assert_eq!(saturated.gpu_percent, Some(250.0));
    assert_eq!(saturated.wakeups_per_second, Some(1000.0));
}

#[test]
fn energy_impact_score_keeps_absent_and_invalid_components_typed() {
    assert_eq!(energy_impact_score(None, None, None), None);
    assert_eq!(
        energy_impact_score(Some(f32::NAN), Some(-1.0), Some(f32::INFINITY)),
        None
    );

    let zero = energy_impact_score(Some(0.0), None, None).expect("measured zero is observed");
    assert_eq!(zero.score, 0.0);
    assert_eq!(zero.cpu_percent, Some(0.0));
    assert_eq!(zero.gpu_percent, None);
    assert_eq!(zero.wakeups_per_second, None);

    let filtered = energy_impact_score(Some(f32::NAN), Some(-2.0), Some(11.0))
        .expect("wakeups keep the fact observed");
    assert_eq!(filtered.cpu_percent, None);
    assert_eq!(filtered.gpu_percent, None);
    assert_eq!(filtered.wakeups_per_second, Some(11.0));
    assert!((filtered.score - 1.1).abs() < 0.01);

    let partial =
        energy_impact_score(Some(90.5), None, Some(11.0)).expect("partial observation scores");
    assert_eq!(partial.gpu_percent, None);
    assert!((partial.score - 55.4).abs() < 0.01);
}

#[test]
fn process_energy_impact_sums_thread_cpu_and_device_gpu() {
    let threads = ProcessThreads {
        threads: vec![
            thread(Some(18.5)),
            thread(Some(72.0)),
            thread(Some(0.0)),
            thread(None),
        ],
        wakeup_frequency: process_wakeup_frequency(&[3.5, 7.5, 0.0], Some(2)),
        ..ProcessThreads::default()
    };
    let gpu = ProcessGpuSnapshot {
        devices: vec![
            gpu_device(Some(37.5)),
            gpu_device(None),
            gpu_device(Some(f32::NAN)),
        ],
        ..ProcessGpuSnapshot::default()
    };
    let impact = process_energy_impact(&threads, Some(&gpu)).expect("observed components");
    assert_eq!(impact.cpu_percent, Some(90.5));
    assert_eq!(impact.gpu_percent, Some(37.5));
    assert_eq!(impact.wakeups_per_second, Some(11.0));
    assert!((impact.score - 66.65).abs() < 0.01);

    let json = serde_json::to_string(&impact).expect("serialize energy impact");
    let decoded: ProcessEnergyImpact = serde_json::from_str(&json).expect("deserialize impact");
    assert_eq!(decoded, impact);

    assert_eq!(
        process_energy_impact(&ProcessThreads::default(), None),
        None
    );
    let empty_gpu = ProcessGpuSnapshot::default();
    assert_eq!(
        process_energy_impact(&ProcessThreads::default(), Some(&empty_gpu)),
        None
    );
}
