//! test-intent: behavior
use super::Session;

#[test]
fn startup_boot_segments_carry_baseline_deltas_only_with_a_baseline() {
    use taskforest_core::core::startup::{
        BootTimeline, DEFAULT_BOOT_TIMELINE_MAX_SEGMENTS, DEFAULT_BOOT_TIMELINE_MAX_UNTIMED,
        StartupBootEvidenceSnapshot, StartupCriticalChainNode,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    let node = |unit: &str, offset: u64, duration: u64| StartupCriticalChainNode {
        unit: unit.to_owned(),
        activated_at_ms: Some(offset),
        duration_ms: Some(duration),
    };
    let seed_current = |session: &mut Session| {
        seed_projection_fact(
            &mut session.shell,
            ProjectionSeedFact::StartupBootEvidence(Some(StartupBootEvidenceSnapshot {
                critical_chain: vec![
                    node("slow.service", 0, 900),
                    node("fast.service", 100, 300),
                    node("same.service", 200, 500),
                    node("new.service", 300, 120),
                    node("unmeasured-legacy.service", 350, 200),
                    node("measured-zero.service", 460, 0),
                    StartupCriticalChainNode {
                        unit: "missing-now.service".to_owned(),
                        activated_at_ms: Some(475),
                        duration_ms: None,
                    },
                ],
                ..StartupBootEvidenceSnapshot::default()
            })),
        );
    };
    let mut session = Session::demo();
    seed_current(&mut session);
    let vm = session.view_model();
    assert_eq!(vm.startup_boot_segments.len(), 7);
    assert!(
        vm.startup_boot_segments
            .iter()
            .all(|segment| segment.comparison.is_none()),
        "no baseline: no fabricated deltas: {:?}",
        vm.startup_boot_segments
    );

    let previous = [
        node("slow.service", 0, 600),
        node("fast.service", 100, 450),
        node("same.service", 200, 500),
        node("unmeasured-legacy.service", 350, 0),
        node("measured-zero.service", 460, 70),
        node("missing-now.service", 475, 130),
    ];
    session.startup_boot_baseline = Some(BootTimeline::from_critical_chain(
        &previous,
        DEFAULT_BOOT_TIMELINE_MAX_SEGMENTS,
        DEFAULT_BOOT_TIMELINE_MAX_UNTIMED,
    ));
    let vm = session.view_model();
    let by_unit = |unit: &str| {
        vm.startup_boot_segments
            .iter()
            .find(|segment| segment.unit == unit)
            .unwrap_or_else(|| panic!("{unit} segment"))
            .comparison
            .map(|comparison| comparison.delta_ms)
    };
    assert_eq!(by_unit("slow.service"), Some(300), "slower boot: +300 ms");
    assert_eq!(by_unit("fast.service"), Some(-150), "faster boot: -150 ms");
    assert_eq!(by_unit("same.service"), Some(0), "unchanged unit: 0 ms");
    assert_eq!(
        by_unit("measured-zero.service"),
        Some(-70),
        "observed current zero is real"
    );
    assert_eq!(
        by_unit("missing-now.service"),
        None,
        "no invented current zero"
    );
    assert_eq!(
        by_unit("unmeasured-legacy.service"),
        None,
        "legacy baseline cannot tell missing vs zero"
    );
    assert_eq!(
        by_unit("new.service"),
        None,
        "a first-appearance unit has no honest comparison"
    );
}
