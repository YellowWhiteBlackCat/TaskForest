use taskforest_core::core::snapshot_diff::{
    SnapshotProcessDelta, SnapshotProcessDeltaKind, SnapshotResourceDelta, SnapshotResourceMetric,
    SystemSnapshotDiff,
};
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::{Language, t, with_language};

use super::{
    snapshot_diff_process_rows, snapshot_diff_process_summary, snapshot_diff_resource_rows,
    snapshot_diff_timestamp_text,
};

fn diff() -> SystemSnapshotDiff {
    SystemSnapshotDiff {
        base_timestamp_ms: 1_000,
        target_timestamp_ms: 2_000,
        added_processes: 1,
        removed_processes: 0,
        changed_processes: 1,
        process_rows: vec![
            SnapshotProcessDelta {
                kind: SnapshotProcessDeltaKind::Added,
                pid: 42,
                name: "worker".into(),
                base_cpu_pct: None,
                target_cpu_pct: Some(12.5),
                base_memory_bytes: None,
                target_memory_bytes: Some(24 * 1024 * 1024),
            },
            SnapshotProcessDelta {
                kind: SnapshotProcessDeltaKind::Changed,
                pid: 7,
                name: "editor".into(),
                base_cpu_pct: Some(1.0),
                target_cpu_pct: Some(4.0),
                base_memory_bytes: Some(10 * 1024 * 1024),
                target_memory_bytes: Some(12 * 1024 * 1024),
            },
        ],
        resources: vec![
            SnapshotResourceDelta {
                metric: SnapshotResourceMetric::CpuUsagePct,
                base: Some(10.0),
                target: Some(25.0),
                delta: Some(15.0),
            },
            SnapshotResourceDelta {
                metric: SnapshotResourceMetric::MemoryUsedBytes,
                base: Some((100 * 1024 * 1024) as f64),
                target: Some((120 * 1024 * 1024) as f64),
                delta: Some((20 * 1024 * 1024) as f64),
            },
            SnapshotResourceDelta {
                metric: SnapshotResourceMetric::HealthScore,
                base: Some(90.0),
                target: None,
                delta: None,
            },
        ],
    }
}

#[test]
fn resource_rows_use_owner_units_and_honest_missing_deltas() {
    with_language(Language::En, || {
        let rows = snapshot_diff_resource_rows(&diff(), UnitPreferences::default());
        assert_eq!(rows[0].label, t("snapshot_diff.cpu"));
        assert!(rows[0].transition.contains("10.0%") && rows[0].transition.contains("25.0%"));
        assert_eq!(rows[0].delta, "+15.0%");
        assert!(rows[1].delta.contains("+") && rows[1].delta.contains("MiB"));
        assert_eq!(rows[2].label, t("snapshot_diff.health"));
        assert_eq!(rows[2].delta, "—");
        assert!(rows[2].transition.ends_with("—"), "{}", rows[2].transition);
    });
}

#[test]
fn process_rows_and_summary_keep_kind_identity_and_resource_facts() {
    with_language(Language::En, || {
        let rows = snapshot_diff_process_rows(&diff(), UnitPreferences::default());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].movement, t("snapshot_diff.added"));
        assert_eq!(rows[0].kind, SnapshotProcessDeltaKind::Added);
        assert_eq!(rows[0].identity, "worker (42)");
        assert!(rows[0].detail.contains("12.5%"));
        assert_eq!(rows[1].movement, t("snapshot_diff.changed"));
        assert!(rows[1].detail.contains("1.0%") && rows[1].detail.contains("4.0%"));
        let summary = snapshot_diff_process_summary(&diff());
        assert!(summary.contains("1") && summary.contains(t("snapshot_diff.changed")));
    });
}

#[test]
fn timestamp_label_is_relative_and_never_fabricates_local_time() {
    assert_eq!(snapshot_diff_timestamp_text(65_000, 5_000), "T+01:00");
    assert_eq!(snapshot_diff_timestamp_text(2_000, 5_000), "T+00:00");
}
