use crate::core::metrics::{
    CpuMetrics, CpuPackageMetrics, MAX_NUMA_THRASHING_FINDINGS, NUMA_REMOTE_ACCESS_WARNING_PCT,
    NumaThrashingFinding, diagnose_numa_thrashing,
};

fn package(id: u32, nodes: &[u32], hit_ratio_pct: Option<f32>) -> CpuPackageMetrics {
    CpuPackageMetrics {
        package_id: id,
        numa_node_id: nodes.first().copied(),
        numa_node_ids: nodes.to_vec(),
        numa_hit_ratio_pct: hit_ratio_pct,
        ..CpuPackageMetrics::default()
    }
}

#[test]
fn warns_only_when_observed_remote_access_crosses_the_threshold() {
    let mut cpu = CpuMetrics::default();
    cpu.packages = vec![
        package(1, &[1], Some(100.0 - NUMA_REMOTE_ACCESS_WARNING_PCT)),
        package(0, &[0, 1], Some(82.5)),
        package(2, &[2], Some(99.8)),
        package(3, &[3], None),
    ];
    let findings = diagnose_numa_thrashing(&cpu);
    assert_eq!(
        findings,
        vec![
            NumaThrashingFinding {
                package_id: 0,
                numa_node_ids: vec![0, 1],
                hit_ratio_pct: 82.5,
                remote_access_pct: 17.5,
            },
            NumaThrashingFinding {
                package_id: 1,
                numa_node_ids: vec![1],
                hit_ratio_pct: 90.0,
                remote_access_pct: 10.0,
            },
        ]
    );
}

#[test]
fn invalid_or_absent_ratios_never_fabricate_a_warning() {
    let mut cpu = CpuMetrics::default();
    assert!(diagnose_numa_thrashing(&cpu).is_empty());
    cpu.packages = vec![
        package(0, &[0], None),
        package(1, &[1], Some(f32::NAN)),
        package(2, &[2], Some(f32::INFINITY)),
        package(3, &[3], Some(-1.0)),
        package(4, &[4], Some(100.1)),
    ];
    assert!(diagnose_numa_thrashing(&cpu).is_empty());
}

#[test]
fn findings_fall_back_to_primary_node_and_are_bounded() {
    let mut cpu = CpuMetrics::default();
    cpu.packages = (0..(MAX_NUMA_THRASHING_FINDINGS as u32 + 3))
        .map(|id| {
            let mut package = package(id, &[], Some(50.0));
            package.numa_node_id = Some(id);
            package
        })
        .collect();
    let findings = diagnose_numa_thrashing(&cpu);
    assert_eq!(findings.len(), MAX_NUMA_THRASHING_FINDINGS);
    assert_eq!(findings[0].package_id, 0);
    assert_eq!(findings[0].numa_node_ids, vec![0]);
}
