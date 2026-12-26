//! Behavior tests for shared CPU presentation folds.

use crate::presentation::{cpu_softirq_rows, cpu_softirq_summary};
use taskforest_core::core::metrics::{
    CpuInterruptSnapshot, CpuMetrics, CpuSoftirqSnapshot, SoftirqVector,
};
use taskmanager_application::i18n::t;

#[test]
fn cpu_softirq_summary_reports_total_busiest_cpu_and_dominant_vector() {
    let mut cpu = CpuMetrics::default();
    assert_eq!(
        cpu_softirq_summary(&cpu),
        None,
        "unavailable softirq counters raise no summary"
    );
    cpu.softirqs = Some(CpuSoftirqSnapshot {
        per_kind: vec![SoftirqVector {
            kind: "NET_RX".into(),
            per_logical_cpu: vec![100, 100],
        }],
    });
    let summary = cpu_softirq_summary(&cpu).expect("balanced softirq counters render");
    assert_eq!(
        summary,
        format!(
            "{} 200 · CPU0 100 (50.0%) · NET_RX 100.0% · {}",
            t("cpu.softirq_total"),
            t("cpu.softirq_balanced"),
        ),
        "balanced shares are named without claiming a bottleneck"
    );
    cpu.softirqs = Some(CpuSoftirqSnapshot {
        per_kind: vec![
            SoftirqVector {
                kind: "NET_RX".into(),
                per_logical_cpu: vec![600, 100],
            },
            SoftirqVector {
                kind: "TIMER".into(),
                per_logical_cpu: vec![100, 200],
            },
        ],
    });
    let summary = cpu_softirq_summary(&cpu).expect("concentrated softirq counters render");
    assert_eq!(
        summary,
        format!(
            "{} 1000 · CPU0 700 (70.0%) · NET_RX 70.0% · {}",
            t("cpu.softirq_total"),
            t("cpu.softirq_concentrated"),
        ),
        "the busiest CPU and dominant vector carry their cumulative shares"
    );
    assert_eq!(
        cpu_softirq_rows(&cpu),
        vec![
            (
                t("cpu.softirqs").to_owned(),
                format!("{} 1000", t("cpu.softirq_total"))
            ),
            (
                t("cpu.softirq_busiest").to_owned(),
                "CPU0 700 (70.0%)".to_owned()
            ),
            (
                t("cpu.softirq_top_vector").to_owned(),
                format!("NET_RX 70.0% · {}", t("cpu.softirq_concentrated"))
            ),
        ],
        "detail rows split total, busiest CPU, and top vector into readable values"
    );
    cpu.softirqs = Some(CpuSoftirqSnapshot {
        per_kind: vec![SoftirqVector {
            kind: "NET_RX".into(),
            per_logical_cpu: vec![0, 0],
        }],
    });
    assert_eq!(
        cpu_softirq_summary(&cpu),
        None,
        "zero observed events never fabricate a bottleneck"
    );
}

#[test]
fn cpu_interrupt_summary_still_reports_cumulative_total_and_busiest_cpu() {
    use crate::presentation::cpu_interrupt_summary;

    let mut cpu = CpuMetrics::default();
    cpu.interrupts = Some(CpuInterruptSnapshot {
        total: Some(1_000),
        per_logical_cpu: vec![200, 800],
    });
    let summary = cpu_interrupt_summary(&cpu).expect("interrupt distribution renders");
    assert!(
        summary.contains("CPU1 800 (80%)"),
        "busiest logical CPU keeps its cumulative count and share: {summary}"
    );
}

#[test]
fn numa_thrashing_summary_and_rows_render_observed_remote_access() {
    use crate::presentation::{numa_thrashing_rows, numa_thrashing_summary};
    use taskforest_core::core::metrics::CpuPackageMetrics;
    use taskforest_core::core::percent::percent_text;

    let mut cpu = CpuMetrics::default();
    assert_eq!(numa_thrashing_summary(&cpu), None);
    assert!(numa_thrashing_rows(&cpu).is_empty());

    cpu.packages = vec![
        CpuPackageMetrics {
            package_id: 0,
            numa_node_id: Some(0),
            numa_node_ids: vec![0, 1],
            numa_hit_ratio_pct: Some(82.5),
            ..CpuPackageMetrics::default()
        },
        CpuPackageMetrics {
            package_id: 1,
            numa_node_id: Some(1),
            numa_node_ids: vec![1],
            numa_hit_ratio_pct: Some(99.8),
            ..CpuPackageMetrics::default()
        },
    ];
    assert_eq!(
        numa_thrashing_summary(&cpu),
        Some(format!(
            "1 {} · S0 {} {}",
            t("cpu.numa_thrashing_package"),
            t("cpu.numa_remote_access"),
            percent_text(17.5),
        ))
    );
    assert_eq!(
        numa_thrashing_rows(&cpu),
        vec![(
            "S0 · N0,1".to_owned(),
            format!(
                "{} {} · {} {}",
                t("cpu.numa_remote_access"),
                percent_text(17.5),
                t("cpu.numa_local_hit"),
                percent_text(82.5),
            ),
        )]
    );
}
