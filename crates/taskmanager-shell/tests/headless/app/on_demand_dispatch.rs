//! Dispatch coverage for the nine typed on-demand effect lanes (G-03/G-19):
//! each new `PlatformEffect` variant must reach exactly the matching
//! `PlatformClient` submit method with its payload intact — the same
//! recording-port pattern the twelve original arms use
//! (`tests/service_control.rs`).
use super::super::*;
use std::sync::{Arc, Mutex};
use taskforest_contract::SubmissionErrorKind;
use taskforest_contract::{
    CapabilityCatalog, CapabilityRequest, CapabilitySnapshot, EventEnvelope, EventPort,
    EventPortError, RequestEnvelope, RequestPort, SubmissionError,
};
use taskforest_core::SocketInventoryScanBounds;
use taskforest_core::core::directory_usage::{
    DirectoryScanBounds, DirectoryScanId, DirectoryScanSpec,
};
use taskforest_core::core::file_occupation::FileOccupationScanBounds;
use taskforest_core::core::identity::DeviceId;
use taskforest_core::core::process::FrozenProcessIdentity;
use taskforest_core::core::process_telemetry::ResourceGroupLimitRequest;
use taskforest_core::core::setup::SetupScriptAction;
use taskforest_core::core::storage::StorageDeviceTarget;
use taskforest_core::core::target::ServiceId;
use taskmanager_application::ProcessInsightUnavailable;
use taskmanager_application::{
    AppPage, CommandLaunchRequest, DirectoryUsageRequest, FileOccupationRequest,
    GpuEngineRowsRequest, IntegrationFacets, MsrReadoutRequest, PlatformClient, PlatformEvent,
    PlatformFacets, PlatformHandle, ProcessAffinityControlRequest, ProcessAffinityRequest,
    ProcessFacets, ProcessNetworkEscalationRequest, ProcessResourceControlRequest,
    RaplPowerRequest, ServiceDependenciesRequest, ServiceFacets, ServiceLogSnapshotRequest,
    SetupScriptRequest, SmartControlRequest, SmbiosMemoryRequest, SocketInventoryRequest,
    StorageFacets, SystemFacets,
};
use taskmanager_application::{
    GpuEngineRowsState, MsrReadoutState, NetworkEscalationState, ProcessAffinityState,
    RaplPowerState, RequestCorrelation, ShellUiActionIntent, ShellUiActionState, SmbiosMemoryState,
};

#[derive(Default)]
struct EmptyCapabilities;

impl CapabilityCatalog for EmptyCapabilities {
    fn snapshot(&self) -> CapabilitySnapshot {
        CapabilitySnapshot::default()
    }
}

#[derive(Default)]
struct EmptyEvents;

impl EventPort for EmptyEvents {
    type Event = PlatformEvent;

    fn try_recv(&self) -> Result<Option<EventEnvelope<Self::Event>>, EventPortError> {
        Ok(None)
    }
}

/// Records every accepted payload on one typed lane.
struct RecordingRequests<T> {
    submitted: Mutex<Vec<T>>,
}

impl<T> Default for RecordingRequests<T> {
    fn default() -> Self {
        Self {
            submitted: Mutex::new(Vec::new()),
        }
    }
}

impl<T: CapabilityRequest> RequestPort for RecordingRequests<T> {
    type Request = T;

    fn try_submit(&self, request: RequestEnvelope<T>) -> Result<(), SubmissionError> {
        self.submitted
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.payload);
        Ok(())
    }
}

fn recorded<T: Clone>(recorder: &RecordingRequests<T>) -> Vec<T> {
    recorder
        .submitted
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// Every unavailable independent domain is published immediately, without waiting for events.
#[test]
fn process_insights_publish_all_submission_outcomes_before_any_provider_reply() {
    let mut client = client_with(PlatformFacets::default());
    let mut app = crate::demo_app();
    app.application.active_page = AppPage::Applications;
    let target = selected_demo_identity(&mut app);
    queue_effect(
        &mut app,
        &mut client,
        PlatformEffect::ProcessInsights(target.clone()),
    );
    let projection = app
        .projection()
        .process_insights
        .as_ref()
        .expect("submission is visible");
    assert_eq!(projection.target, target);
    let unsupported =
        ProcessInsightUnavailable::Submission(SubmissionErrorKind::UnsupportedCapability);
    use taskmanager_application::ProcessInsightFacetState;
    assert_eq!(
        projection.network,
        ProcessInsightFacetState::Unavailable(unsupported)
    );
    assert_eq!(
        projection.gpu,
        ProcessInsightFacetState::Unavailable(unsupported)
    );
    assert_eq!(
        projection.resources,
        ProcessInsightFacetState::Unavailable(unsupported)
    );
    assert_eq!(
        projection.isolation,
        ProcessInsightFacetState::Unavailable(unsupported)
    );
    assert_eq!(
        projection.threads,
        ProcessInsightFacetState::Unavailable(unsupported)
    );
    assert_eq!(
        projection.open_files,
        ProcessInsightFacetState::Unavailable(unsupported)
    );
    assert_eq!(
        projection.environment,
        ProcessInsightFacetState::Unavailable(unsupported)
    );
    assert!(app.feedback_text().contains("process.insights.environment"));
}

fn client_with(facets: PlatformFacets) -> PlatformClient {
    PlatformClient::new(PlatformHandle::new(
        Arc::new(EmptyCapabilities),
        Arc::new(EmptyEvents),
        facets,
    ))
}

#[test]
fn directory_usage_effect_submits_the_scan_lifecycle_request() {
    let recorder = Arc::new(RecordingRequests::<DirectoryUsageRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_storage(StorageFacets::default().with_directory_usage(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let request = DirectoryUsageRequest::StartScan(DirectoryScanSpec {
        root: "/var".to_owned(),
        bounds: DirectoryScanBounds::default(),
    });

    queue_effect(
        &mut app,
        &mut client,
        ShellApp::request_directory_usage(request.clone()),
    );

    assert_eq!(recorded(&recorder), vec![request]);
    assert!(
        app.feedback_text()
            .contains("Directory usage scan queued for /var"),
        "queued status must name the scan root: {}",
        app.feedback_text()
    );
}

#[test]
fn file_occupation_effect_submits_the_bounded_scan_request() {
    let recorder = Arc::new(RecordingRequests::<FileOccupationRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_storage(StorageFacets::default().with_file_occupation(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let request = FileOccupationRequest::Scan {
        bounds: FileOccupationScanBounds::default(),
    };

    queue_effect(
        &mut app,
        &mut client,
        ShellApp::request_file_occupation(request.clone()),
    );

    assert_eq!(recorded(&recorder), vec![request]);
    assert!(
        app.feedback_text().contains("File occupation scan queued"),
        "queued status must name the file-occupation lane: {}",
        app.feedback_text()
    );
}

#[test]
fn socket_inventory_effect_submits_the_bounded_scan_request() {
    let recorder = Arc::new(RecordingRequests::<SocketInventoryRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_system(SystemFacets::default().with_socket_inventory(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let request = SocketInventoryRequest::Scan {
        bounds: SocketInventoryScanBounds::default(),
    };

    queue_effect(
        &mut app,
        &mut client,
        ShellApp::request_socket_inventory(request.clone()),
    );

    assert_eq!(recorded(&recorder), vec![request]);
    assert!(
        app.feedback_text().contains("Socket inventory scan queued"),
        "queued status must name the socket-inventory lane: {}",
        app.feedback_text()
    );
}

#[test]
fn gpu_engine_rows_effect_begins_the_typed_request_session() {
    let recorder = Arc::new(RecordingRequests::<GpuEngineRowsRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_system(SystemFacets::default().with_gpu_engine_rows(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let device_id = DeviceId::new("gpu:fixture");

    queue_effect(
        &mut app,
        &mut client,
        ShellApp::request_gpu_engine_rows(device_id.clone()),
    );

    assert_eq!(
        recorded(&recorder),
        vec![GpuEngineRowsRequest {
            device_id: device_id.clone()
        }]
    );
    assert!(matches!(
        app.gpu_engine_rows_state(),
        GpuEngineRowsState::Loading {
            device_id: pending,
            ..
        } if pending == &device_id
    ));
}

#[test]
fn smbios_memory_effect_begins_the_typed_request_session() {
    let recorder = Arc::new(RecordingRequests::<SmbiosMemoryRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_system(SystemFacets::default().with_smbios_memory(recorder.clone())),
    );
    let mut app = crate::demo_app();

    queue_effect(&mut app, &mut client, ShellApp::request_smbios_memory());

    assert_eq!(recorded(&recorder), vec![SmbiosMemoryRequest::Refresh]);
    assert!(matches!(
        app.smbios_memory_state(),
        SmbiosMemoryState::Loading { .. }
    ));
}

#[test]
fn rapl_power_effect_begins_the_typed_request_session() {
    let recorder = Arc::new(RecordingRequests::<RaplPowerRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_system(SystemFacets::default().with_rapl_power(recorder.clone())),
    );
    let mut app = crate::demo_app();

    queue_effect(&mut app, &mut client, ShellApp::request_rapl_power());

    assert_eq!(recorded(&recorder), vec![RaplPowerRequest::Refresh]);
    assert!(matches!(
        app.rapl_power_state(),
        RaplPowerState::Loading { .. }
    ));
}

#[test]
fn msr_readout_effect_begins_the_typed_request_session() {
    let recorder = Arc::new(RecordingRequests::<MsrReadoutRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_system(SystemFacets::default().with_msr_readout(recorder.clone())),
    );
    let mut app = crate::demo_app();

    queue_effect(&mut app, &mut client, ShellApp::request_msr_readouts());

    assert_eq!(recorded(&recorder), vec![MsrReadoutRequest::Refresh]);
    assert!(matches!(
        app.msr_readout_state(),
        MsrReadoutState::Loading { .. }
    ));
}

#[test]
fn network_escalation_effect_begins_the_typed_request_session() {
    let recorder = Arc::new(RecordingRequests::<ProcessNetworkEscalationRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_process(ProcessFacets::default().with_network_escalation(recorder.clone())),
    );
    let mut app = crate::demo_app();

    queue_effect(
        &mut app,
        &mut client,
        PlatformEffect::ProcessNetworkEscalation,
    );

    assert_eq!(recorded(&recorder), vec![ProcessNetworkEscalationRequest]);
    assert!(matches!(
        app.network_escalation_state(),
        NetworkEscalationState::Loading(RequestCorrelation::Request(_))
    ));
}

#[test]
fn smart_control_effect_submits_the_typed_control_request() {
    let recorder = Arc::new(RecordingRequests::<SmartControlRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_storage(StorageFacets::default().with_smart_control(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let request = SmartControlRequest::StopTracking(StorageDeviceTarget::default());

    queue_effect(
        &mut app,
        &mut client,
        ShellApp::request_smart_control(request.clone()),
    );

    assert_eq!(recorded(&recorder), vec![request]);
    assert!(
        app.feedback_text().contains("SMART tracking stop queued"),
        "{}",
        app.feedback_text()
    );
}

#[test]
fn service_dependencies_effect_submits_the_service_scoped_request() {
    let recorder = Arc::new(RecordingRequests::<ServiceDependenciesRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_service(ServiceFacets::default().with_dependencies(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let service_id = ServiceId::new("fixture.service:NetworkManager.service");

    queue_effect(
        &mut app,
        &mut client,
        ShellApp::request_service_dependencies(service_id.clone()),
    );

    assert_eq!(
        recorded(&recorder),
        vec![ServiceDependenciesRequest {
            service_id: service_id.clone()
        }]
    );
    assert!(
        app.feedback_text()
            .contains("Service dependencies queued for")
            && app.feedback_text().contains(service_id.as_str()),
        "{}",
        app.feedback_text()
    );
}

#[test]
fn service_log_snapshot_effect_submits_the_service_scoped_request() {
    let recorder = Arc::new(RecordingRequests::<ServiceLogSnapshotRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_service(ServiceFacets::default().with_log_snapshot(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let service_id = ServiceId::new("fixture.service:NetworkManager.service");

    queue_effect(
        &mut app,
        &mut client,
        ShellApp::request_service_log_snapshot(service_id.clone()),
    );

    assert_eq!(
        recorded(&recorder),
        vec![ServiceLogSnapshotRequest {
            service_id: service_id.clone()
        }]
    );
    assert!(
        app.feedback_text()
            .contains("Service log snapshot queued for")
            && app.feedback_text().contains(service_id.as_str()),
        "{}",
        app.feedback_text()
    );
}

fn selected_demo_identity(app: &mut ShellApp) -> FrozenProcessIdentity {
    app.application.active_page = AppPage::Applications;
    app.selected = 1;
    app.selected_process_identity()
        .expect("demo process selection has an authoritative identity")
}

#[test]
fn process_affinity_effect_submits_the_read_and_begins_correlation() {
    let recorder = Arc::new(RecordingRequests::<ProcessAffinityRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_process(ProcessFacets::default().with_affinity(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let target = selected_demo_identity(&mut app);

    let effect = app
        .request_process_affinity()
        .expect("selected identity produces an affinity read");
    queue_effect(&mut app, &mut client, effect);

    assert_eq!(
        recorded(&recorder),
        vec![ProcessAffinityRequest {
            target: target.clone()
        }]
    );
    assert!(
        app.feedback_text().contains("Process affinity read queued"),
        "{}",
        app.feedback_text()
    );
    // The read is pending correlation so a later snapshot can land (the
    // fail-closed acceptance is covered in tests/process_control.rs).
    assert!(matches!(
        app.process_affinity_state(),
        ProcessAffinityState::Loading { target: pending, .. }
            if pending == &target
    ));
}

#[test]
fn process_affinity_control_effect_submits_the_write() {
    let recorder = Arc::new(RecordingRequests::<ProcessAffinityControlRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_process(ProcessFacets::default().with_affinity_control(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let target = selected_demo_identity(&mut app);

    let effect = app
        .request_process_affinity_control(vec![0, 2])
        .expect("selected identity produces an affinity control request");
    queue_effect(&mut app, &mut client, effect);

    assert_eq!(
        recorded(&recorder),
        vec![ProcessAffinityControlRequest {
            target: target.clone(),
            cpus: vec![0, 2],
        }]
    );
    assert!(
        app.feedback_text().contains("Process affinity set queued"),
        "{}",
        app.feedback_text()
    );
}

#[test]
fn command_launch_effect_submits_through_the_integration_port() {
    let recorder = Arc::new(RecordingRequests::<CommandLaunchRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_integration(IntegrationFacets::default().with_command_launch(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let request = CommandLaunchRequest {
        command: "xdg-open /usr/share/doc".to_owned(),
    };

    queue_effect(
        &mut app,
        &mut client,
        PlatformEffect::CommandLaunch(request.clone()),
    );

    assert_eq!(recorded(&recorder), vec![request]);
    assert!(matches!(
        app.shell_ui_action_state(),
        ShellUiActionState::Loading {
            intent: ShellUiActionIntent::Command(_),
            ..
        }
    ));
    assert!(
        app.feedback_text().contains("Command launch queued"),
        "{}",
        app.feedback_text()
    );
}

#[test]
fn setup_script_effect_submits_the_typed_action() {
    let recorder = Arc::new(RecordingRequests::<SetupScriptRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_integration(IntegrationFacets::default().with_setup_script(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let request = SetupScriptRequest {
        action: SetupScriptAction::Revert,
    };

    queue_effect(&mut app, &mut client, PlatformEffect::SetupScript(request));

    assert_eq!(
        recorded(&recorder),
        vec![SetupScriptRequest {
            action: SetupScriptAction::Revert
        }]
    );
    assert!(
        app.feedback_text().contains("Setup script Revert queued"),
        "{}",
        app.feedback_text()
    );
}

#[test]
fn resource_group_control_effect_submits_the_limit_writes() {
    let recorder = Arc::new(RecordingRequests::<ProcessResourceControlRequest>::default());
    let mut client = client_with(
        PlatformFacets::default()
            .with_process(ProcessFacets::default().with_resource_control(recorder.clone())),
    );
    let mut app = crate::demo_app();
    let target = selected_demo_identity(&mut app);
    let request = ProcessResourceControlRequest {
        target: target.clone(),
        limits: ResourceGroupLimitRequest::default(),
    };

    queue_effect(
        &mut app,
        &mut client,
        PlatformEffect::ResourceGroupControl(request),
    );

    assert_eq!(
        recorded(&recorder),
        vec![ProcessResourceControlRequest {
            target,
            limits: ResourceGroupLimitRequest::default(),
        }]
    );
    assert!(
        app.feedback_text()
            .contains("Process resource limits queued"),
        "{}",
        app.feedback_text()
    );
}

#[test]
fn request_process_resource_limits_freezes_the_selected_identity() {
    let mut app = crate::demo_app();
    let target = selected_demo_identity(&mut app);
    let limits = ResourceGroupLimitRequest {
        memory_high: Some(taskforest_core::LimitValue::Unlimited),
        ..ResourceGroupLimitRequest::default()
    };
    let Some(PlatformEffect::ResourceGroupControl(request)) =
        app.request_process_resource_limits(limits)
    else {
        panic!("selected process queues one resource control effect");
    };
    assert_eq!(request.target, target);
    assert_eq!(request.limits, limits);
    let Some(PlatformEffect::ResourceGroupControl(exact)) =
        app.request_process_resource_limits_for(target, limits)
    else {
        panic!("frozen target queues the exact same effect");
    };
    assert_eq!(exact.limits, limits);
}

#[test]
fn on_demand_submission_failure_reports_the_typed_capability() {
    // No facets at all: the client must return the typed
    // UnsupportedCapability error and queue_effect must surface it instead of
    // claiming success.
    let mut client = client_with(PlatformFacets::default());
    let mut app = crate::demo_app();

    queue_effect(
        &mut app,
        &mut client,
        ShellApp::request_directory_usage(DirectoryUsageRequest::Cancel(DirectoryScanId::new(4))),
    );

    assert!(
        !app.feedback_text().contains("queued"),
        "a rejected submission must not report queued: {}",
        app.feedback_text()
    );
    assert!(
        app.feedback_text().contains("filesystem.directory.usage"),
        "the typed capability must surface: {}",
        app.feedback_text()
    );
}
