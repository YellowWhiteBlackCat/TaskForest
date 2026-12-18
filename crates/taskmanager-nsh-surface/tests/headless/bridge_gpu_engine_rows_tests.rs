use super::{action_for, append};
use taskforest_contract::{CapabilityStatus, RequestId};
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::identity::DeviceId;
use taskforest_core::core::metrics::{
    GpuEngineKind, GpuEngineMetric, GpuEngineRowsFailure, GpuEngineRowsSnapshot,
};
use taskmanager_application::i18n::t;
use taskmanager_application::{
    GpuEngineRowsFailed, GpuEngineRowsReady, GpuEngineRowsRequestFailure, GpuEngineRowsState,
    RequestCorrelation,
};
use taskmanager_shell::viewmodel::StatRow;

fn id(value: &str) -> DeviceId {
    DeviceId::new(value)
}

fn value<'a>(rows: &'a [StatRow], label: &str) -> Option<&'a str> {
    rows.iter()
        .find(|row| row.label() == label)
        .and_then(StatRow::value)
}

#[test]
fn request_rows_replace_snapshot_engine_values_and_keep_missing_empty_typed() {
    let device = id("gpu:test");
    let state = GpuEngineRowsState::Ready(GpuEngineRowsReady {
        request_id: RequestId::MIN,
        snapshot: GpuEngineRowsSnapshot::success(
            device.clone(),
            vec![GpuEngineMetric {
                name: "Render".to_owned(),
                kind: GpuEngineKind::Render,
                utilization_pct: 42.0,
            }],
        ),
    });
    let mut rows = vec![StatRow::text("Render", Some("1%".to_owned()))];
    append(
        &mut rows,
        &state,
        &device,
        Some(CapabilityStatus::Available),
    );
    assert_eq!(value(&rows, "Render"), Some("42%"));

    let empty = GpuEngineRowsState::Ready(GpuEngineRowsReady {
        request_id: RequestId::MIN,
        snapshot: GpuEngineRowsSnapshot::success(device.clone(), Vec::new()),
    });
    let mut rows = Vec::new();
    append(
        &mut rows,
        &empty,
        &device,
        Some(CapabilityStatus::Available),
    );
    assert_eq!(
        value(&rows, t("gpu.engines")),
        Some(t("gpu.engines_none_reported"))
    );
}

#[test]
fn engine_action_tracks_authorization_lifecycle_without_provider_access() {
    let device = id("gpu:test");
    let closed = GpuEngineRowsState::Closed;
    assert_eq!(
        action_for(&closed, &device, Some(CapabilityStatus::RequiresEscalation),),
        super::GpuEngineRowsAction::Enable
    );

    let ready = GpuEngineRowsState::Ready(GpuEngineRowsReady {
        request_id: RequestId::MIN,
        snapshot: GpuEngineRowsSnapshot::success(device.clone(), Vec::new()),
    });
    assert_eq!(
        action_for(&ready, &device, Some(CapabilityStatus::Available)),
        super::GpuEngineRowsAction::Disable
    );

    let denied = GpuEngineRowsState::Failed(GpuEngineRowsFailed {
        correlation: RequestCorrelation::Request(RequestId::MIN),
        device_id: device.clone(),
        failure: GpuEngineRowsRequestFailure::Provider(GpuEngineRowsFailure {
            kind: FailureKind::PermissionDenied,
            detail: "denied".to_owned(),
        }),
        last_good: None,
    });
    assert_eq!(
        action_for(&denied, &device, Some(CapabilityStatus::Available)),
        super::GpuEngineRowsAction::Reauthorize
    );

    assert_eq!(
        action_for(&closed, &device, Some(CapabilityStatus::Unsupported)),
        super::GpuEngineRowsAction::None
    );
}

#[test]
fn request_rows_keep_loading_failure_stale_and_capability_statuses_typed() {
    let device = id("gpu:test");
    let loading = GpuEngineRowsState::Loading {
        correlation: RequestCorrelation::Request(RequestId::MIN),
        device_id: device.clone(),
        last_good: None,
    };
    let mut rows = Vec::new();
    append(
        &mut rows,
        &loading,
        &device,
        Some(CapabilityStatus::Available),
    );
    assert_eq!(
        value(&rows, t("gpu.engines")),
        Some(t("gpu.engines_authenticating"))
    );

    let failed = GpuEngineRowsState::Failed(GpuEngineRowsFailed {
        correlation: RequestCorrelation::Request(RequestId::MIN),
        device_id: device.clone(),
        failure: GpuEngineRowsRequestFailure::Provider(GpuEngineRowsFailure {
            kind: FailureKind::PermissionDenied,
            detail: "denied".to_owned(),
        }),
        last_good: None,
    });
    let mut rows = Vec::new();
    append(
        &mut rows,
        &failed,
        &device,
        Some(CapabilityStatus::Available),
    );
    assert_eq!(
        value(&rows, t("gpu.engines")),
        Some(t("gpu.engines_permission_denied"))
    );

    let stale = GpuEngineRowsState::Ready(GpuEngineRowsReady {
        request_id: RequestId::MIN,
        snapshot: GpuEngineRowsSnapshot::success(id("gpu:other"), Vec::new()),
    });
    let mut rows = Vec::new();
    append(
        &mut rows,
        &stale,
        &device,
        Some(CapabilityStatus::MissingDependency),
    );
    assert_eq!(
        value(&rows, t("gpu.engines")),
        Some(t("gpu.engines_helper_unavailable"))
    );
}
