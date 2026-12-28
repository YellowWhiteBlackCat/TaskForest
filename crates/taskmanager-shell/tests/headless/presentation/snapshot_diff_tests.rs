use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::core::snapshot_diff::{
    SnapshotMetricGroup, SnapshotObservationState, SnapshotProcessDelta, SnapshotProcessDeltaKind,
    SnapshotResourceDelta, SnapshotResourceMetric, SnapshotServiceDelta, SnapshotServiceDeltaKind,
    SystemSnapshotDiff,
};
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::{Language, t, with_language};

use super::{
    snapshot_diff_group_summary, snapshot_diff_process_rows, snapshot_diff_process_summary,
    snapshot_diff_resource_rows, snapshot_diff_service_rows, snapshot_diff_service_summary,
    snapshot_diff_timestamp_text,
};

fn diff() -> SystemSnapshotDiff {
    SystemSnapshotDiff {
        base_source: DiagnosticSourceIdentity::new("host-a", "taskforest"),
        target_source: DiagnosticSourceIdentity::new("host-a", "taskforest"),
        base_timestamp_ms: 1_000,
        target_timestamp_ms: 2_000,
        cross_host: false,
        added_processes: 1,
        removed_processes: 0,
        changed_processes: 1,
        identity_changed_processes: 0,
        process_rows: vec![
            SnapshotProcessDelta {
                kind: SnapshotProcessDeltaKind::Added,
                host: "host-a".into(),
                pid: 42,
                name: "worker".into(),
                previous_name: None,
                base_cpu_pct: None,
                target_cpu_pct: Some(12.5),
                base_memory_bytes: None,
                target_memory_bytes: Some(24 * 1024 * 1024),
            },
            SnapshotProcessDelta {
                kind: SnapshotProcessDeltaKind::Changed,
                host: "host-a".into(),
                pid: 7,
                name: "editor".into(),
                previous_name: None,
                base_cpu_pct: Some(1.0),
                target_cpu_pct: Some(4.0),
                base_memory_bytes: Some(10 * 1024 * 1024),
                target_memory_bytes: Some(12 * 1024 * 1024),
            },
        ],
        added_services: 1,
        removed_services: 0,
        changed_services: 1,
        service_rows: vec![
            SnapshotServiceDelta {
                kind: SnapshotServiceDeltaKind::Added,
                host: "host-a".into(),
                service_id: "svc-new".into(),
                name: "new-service".into(),
                base_status: None,
                target_status: Some("Active".into()),
            },
            SnapshotServiceDelta {
                kind: SnapshotServiceDeltaKind::Changed,
                host: "host-a".into(),
                service_id: "svc-a".into(),
                name: "nginx".into(),
                base_status: Some("Active".into()),
                target_status: Some("Failed".into()),
            },
        ],
        resources: vec![
            SnapshotResourceDelta {
                group: SnapshotMetricGroup::Cpu,
                metric: SnapshotResourceMetric::CpuUsagePct,
                subject: None,
                base: Some(10.0),
                target: Some(25.0),
                delta: Some(15.0),
            },
            SnapshotResourceDelta {
                group: SnapshotMetricGroup::Memory,
                metric: SnapshotResourceMetric::MemoryUsedBytes,
                subject: None,
                base: Some((100 * 1024 * 1024) as f64),
                target: Some((120 * 1024 * 1024) as f64),
                delta: Some((20 * 1024 * 1024) as f64),
            },
            SnapshotResourceDelta {
                group: SnapshotMetricGroup::Health,
                metric: SnapshotResourceMetric::HealthScore,
                subject: None,
                base: Some(90.0),
                target: None,
                delta: None,
            },
            SnapshotResourceDelta {
                group: SnapshotMetricGroup::Disk,
                metric: SnapshotResourceMetric::DiskReadBytesPerSec,
                subject: Some("nvme0n1".into()),
                base: Some(1_024.0),
                target: Some(2_048.0),
                delta: Some(1_024.0),
            },
            SnapshotResourceDelta {
                group: SnapshotMetricGroup::Gpu,
                metric: SnapshotResourceMetric::GpuTemperatureC,
                subject: Some("brand".into()),
                base: Some(40.0),
                target: Some(45.5),
                delta: Some(5.5),
            },
        ],
        groups: vec![
            taskforest_core::core::snapshot_diff::SnapshotGroupDelta {
                group: SnapshotMetricGroup::Cpu,
                base_state: SnapshotObservationState::Observed,
                target_state: SnapshotObservationState::Observed,
            },
            taskforest_core::core::snapshot_diff::SnapshotGroupDelta {
                group: SnapshotMetricGroup::Service,
                base_state: SnapshotObservationState::Observed,
                target_state: SnapshotObservationState::Observed,
            },
        ],
        truncated: false,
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
        assert_eq!(rows[3].label, "Disk read · nvme0n1");
        assert!(rows[3].transition.contains("/s"));
        assert!(rows[3].delta.starts_with('+'));
        assert_eq!(rows[4].label, "GPU temperature · brand");
        assert_eq!(rows[4].delta, "+5.5°C");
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
fn identity_change_and_cross_host_rows_keep_attribution_explicit() {
    with_language(Language::En, || {
        let mut diff = diff();
        diff.cross_host = true;
        diff.target_source = DiagnosticSourceIdentity::new("host-b", "taskforest");
        diff.identity_changed_processes = 1;
        diff.process_rows[0].kind = SnapshotProcessDeltaKind::IdentityChanged;
        diff.process_rows[0].previous_name = Some("old".into());
        let rows = snapshot_diff_process_rows(&diff, UnitPreferences::default());
        assert_eq!(rows[0].movement, t("snapshot_diff.identity_changed"));
        assert_eq!(rows[0].identity, "old → worker (42) @ host-a");
        let summary = snapshot_diff_process_summary(&diff);
        assert!(summary.contains(t("snapshot_diff.identity_changed")));
    });
}

#[test]
fn service_rows_render_status_transitions_and_summary() {
    with_language(Language::En, || {
        let rows = snapshot_diff_service_rows(&diff());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].movement, t("snapshot_diff.added"));
        assert_eq!(rows[0].identity, "new-service (svc-new)");
        assert_eq!(rows[0].detail, "Active");
        assert_eq!(rows[1].movement, t("snapshot_diff.changed"));
        assert_eq!(rows[1].detail, "Active → Failed");
        let summary = snapshot_diff_service_summary(&diff());
        assert!(summary.contains(t("snapshot_diff.services")));
        assert!(summary.contains("1"));
    });
}

#[test]
fn timestamp_label_is_relative_and_never_fabricates_local_time() {
    assert_eq!(snapshot_diff_timestamp_text(65_000, 5_000), "T+01:00");
    assert_eq!(snapshot_diff_timestamp_text(2_000, 5_000), "T+00:00");
}

#[test]
fn missing_service_and_group_states_stay_explicit_in_text() {
    with_language(Language::En, || {
        let mut diff = diff();
        diff.groups[1].base_state = SnapshotObservationState::Missing;
        let summary = snapshot_diff_service_summary(&diff);
        assert!(summary.contains(t("snapshot_diff.services")));
        assert!(summary.contains(t("snapshot_diff.state.missing")));
        let groups = snapshot_diff_group_summary(&diff);
        assert!(groups.contains(t("snapshot_diff.group.cpu")));
        assert!(groups.contains(t("snapshot_diff.state.missing")));
    });
}
