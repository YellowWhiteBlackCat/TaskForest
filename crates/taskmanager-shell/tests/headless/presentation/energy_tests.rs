use super::*;
use taskforest_core::core::process_telemetry::{
    ProcessGpuDevice, ProcessGpuSnapshot, ProcessThreadInfo, ProcessThreads, ThreadState,
    energy_impact_score, process_wakeup_frequency,
};
use taskmanager_application::i18n::{Language, t, with_language};

fn thread(cpu_percent: Option<f32>) -> ProcessThreadInfo {
    ProcessThreadInfo {
        tid: 7,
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
fn process_energy_summary_renders_score_and_components() {
    with_language(Language::En, || {
        let threads = ProcessThreads {
            threads: vec![thread(Some(18.5)), thread(Some(72.0)), thread(Some(0.0))],
            wakeup_frequency: process_wakeup_frequency(&[3.5, 7.5, 0.0], Some(2)),
            ..ProcessThreads::default()
        };
        let gpu = ProcessGpuSnapshot {
            devices: vec![gpu_device(Some(37.5))],
            ..ProcessGpuSnapshot::default()
        };
        assert_eq!(
            process_energy_impact_summary(&threads, Some(&gpu)).as_deref(),
            Some("Energy impact: 66.7 / 100 · CPU 90.5% · GPU 38% · Wakeups 11.0/s")
        );
    });
}

#[test]
fn process_energy_summary_keeps_unobserved_components_typed() {
    with_language(Language::En, || {
        let cpu_only = ProcessThreads {
            threads: vec![thread(Some(0.0))],
            ..ProcessThreads::default()
        };
        let expected = format!(
            "{}: 0.0 / 100 · CPU 0.0% · GPU {} · {} {}",
            t("proc_insights.energy_impact"),
            missing_value(),
            t("proc_insights.wakeups"),
            missing_value()
        );
        assert_eq!(
            process_energy_impact_summary(&cpu_only, None).as_deref(),
            Some(expected.as_str())
        );

        let gpu_only = ProcessGpuSnapshot {
            devices: vec![gpu_device(Some(25.0))],
            ..ProcessGpuSnapshot::default()
        };
        let partial = format!(
            "{}: 7.5 / 100 · CPU {} · GPU 25% · {} {}",
            t("proc_insights.energy_impact"),
            missing_value(),
            t("proc_insights.wakeups"),
            missing_value()
        );
        assert_eq!(
            process_energy_impact_summary(&ProcessThreads::default(), Some(&gpu_only)).as_deref(),
            Some(partial.as_str())
        );

        assert_eq!(
            process_energy_impact_summary(&ProcessThreads::default(), None),
            None
        );
    });
}

#[test]
fn process_energy_fold_rejects_invalid_component_values() {
    assert_eq!(energy_impact_score(None, None, None), None);
    let filtered = energy_impact_score(Some(-1.0), Some(f32::NAN), Some(10.0))
        .expect("wakeups keep the score observed");
    assert_eq!(filtered.cpu_percent, None);
    assert_eq!(filtered.gpu_percent, None);
    assert!((filtered.score - 1.0).abs() < 0.01);
    let saturated =
        energy_impact_score(Some(200.0), Some(200.0), Some(500.0)).expect("observed components");
    assert_eq!(saturated.score, 100.0);
}
