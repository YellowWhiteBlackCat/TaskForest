use taskforest_core::core::FilesystemHealthSnapshot;
use taskforest_core::core::PowerSupplySnapshot;
use taskforest_core::core::SensorCenterSnapshot;
use taskforest_core::core::SensorQuantity;
use taskmanager_application::ProcessDetailsSection;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_shell::fixture::setup::setup_script_info;
use taskmanager_shell::presentation::gpu_chart_metric::gpu_chart_metric_history;
use taskmanager_telemetry_store::{HistoryRetention, TelemetryStore};
use taskmanager_test_support::ProcessItemFixtureBuilder;
use taskmanager_test_support::fixture_start_token;
#[path = "tests/dashboard.rs"]
mod dashboard;
#[path = "tests/live.rs"]
mod live;
#[path = "tests/scenario_fixtures.rs"]
mod scenario_fixtures;

/// Fixture accepted-snapshot timestamp for `on_processes_update` calls. The
/// capture path forwards it into typed aggregate stamping; the value itself
/// never decides an assertion.
const PROCESSES_OBSERVED_AT_MS: u64 = 1_700_000_000_000;

use super::{
    CaptureEvidence, CaptureMode, CaptureProcessAction, CaptureScenario, DashboardState,
    ProcessBatchAction, ProcessItem, ServiceId, SystemHealthCaptureOutcome, SystemSnapshot,
    TopPage,
};
use super::{WindowCaptureChain, WindowCaptureSchedule};
use taskforest_core::core::process::ProcessLiveKey;
use taskforest_core::core::process::{ProcessApplicationIdentity, ProcessMetadataObservation};
use taskforest_core::core::startup::{StartupImpactEvidence, StartupImpactUnknownReason};
use taskforest_core::core::{ScalarObservation, SmartAvailability};
use taskmanager_application::i18n;
use taskmanager_shell::DirectTrackState;
use taskmanager_shell::presentation::msr_thermal_status_segments;

impl CaptureEvidence {
    pub(super) fn for_test(scenario: Option<CaptureScenario>) -> Self {
        Self {
            mode: CaptureMode::Enabled,
            scenario,
            ..Self::default()
        }
    }

    pub(super) fn for_window_capture_test() -> Self {
        Self {
            mode: CaptureMode::Enabled,
            window_capture_schedule: WindowCaptureSchedule::AwaitingFrame,
            window_capture_chain: WindowCaptureChain::Active,
            ..Self::default()
        }
    }

    pub(crate) fn mark_test_ui_data_ready(&mut self) {
        self.mark_ui_data_ready();
    }

    pub(crate) fn mark_test_telemetry_ready(&mut self) {
        self.mark_telemetry_ready();
    }
}

#[test]
fn scenario_tokens_parse_strictly() {
    assert_eq!(
        CaptureScenario::parse("smart-missing-tool"),
        Some(CaptureScenario::SmartMissingTool)
    );
    assert_eq!(
        CaptureScenario::parse("process-force-kill"),
        Some(CaptureScenario::ProcessForceKill)
    );
    assert_eq!(
        CaptureScenario::parse("process-selection"),
        Some(CaptureScenario::ProcessSelection)
    );
    assert_eq!(
        CaptureScenario::parse("process-context-menu"),
        Some(CaptureScenario::ProcessContextMenu)
    );
    assert_eq!(
        CaptureScenario::parse("process-memory-pss-swap"),
        Some(CaptureScenario::ProcessMemoryPssSwap)
    );
    assert_eq!(
        CaptureScenario::parse("history-60m"),
        Some(CaptureScenario::HistorySixtyMinutes)
    );
    for (token, scenario) in [
        (
            "process-batch-confirm",
            CaptureScenario::ProcessBatchConfirm,
        ),
        (
            "users-session-confirmation",
            CaptureScenario::UsersSessionConfirmation,
        ),
        ("process-context-menu", CaptureScenario::ProcessContextMenu),
        ("startup-impact", CaptureScenario::StartupImpact),
        (
            "startup-failure-evidence",
            CaptureScenario::StartupFailureEvidence,
        ),
        ("gpu-engine-inventory", CaptureScenario::GpuEngineInventory),
        ("system-hardware", CaptureScenario::SystemHardware),
        ("system-npu", CaptureScenario::SystemNpu),
        ("diagnostic-preview", CaptureScenario::DiagnosticPreview),
        ("diagnostic-failure", CaptureScenario::DiagnosticFailure),
        (
            "process-network-details",
            CaptureScenario::ProcessNetworkDetails,
        ),
        ("process-gpu-details", CaptureScenario::ProcessGpuDetails),
        (
            "process-resource-limits",
            CaptureScenario::ProcessResourceLimits,
        ),
        ("process-isolation", CaptureScenario::ProcessIsolation),
        ("storage-health", CaptureScenario::StorageHealth),
        (
            "smart-self-test-confirm",
            CaptureScenario::SmartSelfTestConfirm,
        ),
        ("sensor-center", CaptureScenario::SensorCenter),
        (
            "battery-fan-performance",
            CaptureScenario::BatteryFanPerformance,
        ),
        (
            "battery-live-performance",
            CaptureScenario::BatteryLivePerformance,
        ),
        ("partition-disk-usage", CaptureScenario::PartitionDiskUsage),
        ("partition-live-usage", CaptureScenario::PartitionLiveUsage),
        (
            "process-memory-pss-swap",
            CaptureScenario::ProcessMemoryPssSwap,
        ),
        ("keyboard-focus", CaptureScenario::KeyboardFocus),
        (
            "settings-switch-focus",
            CaptureScenario::SettingsSwitchFocus,
        ),
        ("settings-zero-gray", CaptureScenario::SettingsZeroGray),
        (
            "settings-permission-center",
            CaptureScenario::SettingsPermissionCenter,
        ),
        (
            "apps-search-highlight",
            CaptureScenario::AppsSearchHighlight,
        ),
        (
            "services-search-highlight",
            CaptureScenario::ServicesSearchHighlight,
        ),
        ("apps-zero-gray", CaptureScenario::AppsZeroGray),
        ("apps-group-expanded", CaptureScenario::AppsGroupExpanded),
        ("apps-container-group", CaptureScenario::AppsContainerGroup),
        (
            "performance-chart-detached",
            CaptureScenario::PerformanceChartDetached,
        ),
        ("apps-identity-matrix", CaptureScenario::AppsIdentityMatrix),
        ("sidebar-hidden", CaptureScenario::SidebarHidden),
        ("sidebar-edit", CaptureScenario::SidebarEdit),
        ("telemetry-paused", CaptureScenario::TelemetryPaused),
        ("system-about", CaptureScenario::SystemAbout),
        ("about", CaptureScenario::About),
        ("first-run", CaptureScenario::FirstRun),
        (
            "application-history-replay",
            CaptureScenario::ApplicationHistoryReplay,
        ),
    ] {
        assert_eq!(CaptureScenario::parse(token), Some(scenario));
        assert_eq!(scenario.token(), token);
    }
    assert_eq!(CaptureScenario::parse(""), None);
    assert_eq!(CaptureScenario::parse("force-kill"), None);
    assert_eq!(CaptureScenario::parse("process-batch-confirmation"), None);
}

#[test]
fn session_control_capture_waits_for_data_and_an_armed_confirmation() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::UsersSessionConfirmation));
    assert!(!evidence.session_control_confirmation_requested());
    evidence.mark_test_telemetry_ready();
    evidence.mark_test_ui_data_ready();
    assert!(evidence.session_control_confirmation_requested());
    evidence.mark_session_control_confirmation_ready(false);
    assert!(!evidence.scenario_ready());
    evidence.mark_session_control_confirmation_ready(true);
    assert!(evidence.scenario_ready());
    assert_eq!(
        CaptureScenario::UsersSessionConfirmation.token(),
        "users-session-confirmation"
    );
}

#[test]
fn process_selection_capture_targets_the_visible_application_aggregate() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::ProcessSelection));
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let identity =
        ProcessApplicationIdentity::new("io.example.CaptureTarget", "Capture Target", None)
            .expect("valid capture application identity");
    let mut processes = vec![
        ProcessItemFixtureBuilder::new()
            .pid(42_424)
            .name("capture-host".into())
            .application_identity_observation(ProcessMetadataObservation::available(
                identity.clone(),
                1,
            ))
            .build(),
        ProcessItemFixtureBuilder::new()
            .pid(42_425)
            .parent_pid(Some(42_424))
            .name("taskmanager".into())
            .application_identity_observation(ProcessMetadataObservation::available(identity, 1))
            .build(),
    ];

    assert_eq!(
        evidence.on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes),
        Some(CaptureProcessAction::ApplicationSelection(
            ProcessLiveKey::from_parts(42_424, fixture_start_token(42_424),)
                .expect("fixture identity"),
        ))
    );
    assert!(evidence.scenario_ready());
}

#[test]
fn process_context_menu_capture_requires_the_real_host_to_open_and_present() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::ProcessContextMenu));
    assert!(!evidence.process_context_menu_requested());
    evidence.mark_test_telemetry_ready();
    evidence.mark_test_ui_data_ready();
    assert!(evidence.process_context_menu_requested());
    assert!(evidence.begin_process_context_menu_capture());
    assert!(evidence.process_context_menu_pointer_requested());
    assert!(evidence.arm_context_menu_pointer(gpui::point(gpui::px(200.0), gpui::px(120.0))));
    assert!(evidence.note_context_menu_open());
    assert!(evidence.note_context_menu_presentation_armed());
    evidence.mark_context_menu_presented(true);
    assert!(evidence.scenario_ready());
    evidence.note_context_menu_closed();
    assert!(!evidence.process_context_menu_is_open());
}

#[test]
fn keyboard_capture_waits_for_live_data_and_observed_input_focus() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::KeyboardFocus));
    assert!(!evidence.keyboard_focus_requested());
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.keyboard_focus_requested());
    evidence.mark_keyboard_focus_ready();
    assert!(evidence.scenario_ready());
}

#[test]
fn settings_switch_capture_waits_for_data_and_marks_only_after_focus() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::SettingsSwitchFocus));
    assert!(!evidence.settings_switch_focus_requested());
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.settings_switch_focus_requested());
    evidence.mark_settings_switch_focus_ready();
    assert!(evidence.scenario_ready());
    assert!(!evidence.settings_switch_focus_requested());
}

#[test]
fn settings_zero_gray_capture_waits_for_data_and_marks_only_after_focus() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::SettingsZeroGray));
    assert!(!evidence.settings_zero_gray_requested());
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.settings_zero_gray_requested());
    evidence.mark_settings_zero_gray_ready();
    assert!(evidence.scenario_ready());
    evidence.mark_settings_zero_gray_ready();
    assert!(evidence.scenario_ready());
    assert!(!evidence.settings_zero_gray_requested());
}

#[test]
fn settings_permission_center_capture_waits_for_data_and_marks_after_layout() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::SettingsPermissionCenter));
    assert!(!evidence.settings_permission_center_requested());
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.settings_permission_center_requested());
    evidence.mark_settings_permission_center_ready(false);
    assert!(!evidence.scenario_ready());
    evidence.mark_settings_permission_center_ready(true);
    assert!(evidence.scenario_ready());
    assert!(!evidence.settings_permission_center_requested());
}

#[test]
fn window_capture_capture_waits_for_native_completion_before_marking_ready() {
    let mut evidence = CaptureEvidence::for_window_capture_test();
    assert!(!evidence.window_capture_requested());

    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.window_capture_requested());

    assert!(evidence.schedule_window_capture_frame());
    assert!(!evidence.window_capture_requested());
    assert!(evidence.schedule_window_capture_submission());
    assert!(!evidence.window_capture_submission_requested());
    assert!(evidence.window_capture_settling());
    evidence.mark_window_capture_settled();
    assert!(evidence.window_capture_submission_requested());
    evidence.mark_window_capture_submitted();
    assert!(!evidence.scenario_ready());
    evidence.mark_window_capture_ready();
    assert!(evidence.scenario_ready());
}

#[test]
fn window_capture_failure_is_terminal_and_never_retries() {
    let mut evidence = CaptureEvidence::for_window_capture_test();
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    evidence.on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes);

    assert!(evidence.schedule_window_capture_frame());
    assert!(evidence.schedule_window_capture_submission());
    evidence.mark_window_capture_settled();
    assert!(evidence.window_capture_submission_requested());

    evidence.mark_window_capture_failed();
    assert!(!evidence.window_capture_requested());
    assert!(!evidence.window_capture_submission_requested());
    assert!(!evidence.window_capture_settling());
    assert!(!evidence.scenario_ready());

    evidence.mark_window_capture_failed();
    evidence.mark_window_capture_ready();
    assert!(!evidence.window_capture_requested());
    assert!(!evidence.window_capture_submission_requested());
    assert!(!evidence.scenario_ready());
}

#[test]
fn window_capture_native_failure_after_submission_is_terminal() {
    let mut evidence = CaptureEvidence::for_window_capture_test();
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    evidence.on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes);

    assert!(evidence.schedule_window_capture_frame());
    assert!(evidence.schedule_window_capture_submission());
    evidence.mark_window_capture_settled();
    assert!(evidence.window_capture_submission_requested());
    evidence.mark_window_capture_submitted();
    assert!(!evidence.window_capture_submission_requested());

    evidence.mark_window_capture_failed();
    assert!(!evidence.window_capture_requested());
    assert!(!evidence.window_capture_submission_requested());
    assert!(!evidence.window_capture_settling());
    evidence.mark_window_capture_ready();
    assert!(!evidence.scenario_ready());
}

#[test]
fn sidebar_hidden_capture_waits_for_live_data_and_requires_hidden_projection() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::SidebarHidden));
    assert!(!evidence.sidebar_hidden_requested());

    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.sidebar_hidden_requested());

    evidence.mark_sidebar_hidden_ready(false);
    assert!(!evidence.scenario_ready());
    evidence.mark_sidebar_hidden_ready(true);
    assert!(evidence.scenario_ready());
    assert!(!evidence.sidebar_hidden_requested());
}

#[test]
fn sidebar_edit_capture_waits_for_live_data_and_requires_edit_projection() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::SidebarEdit));
    assert!(!evidence.sidebar_edit_requested());

    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.sidebar_edit_requested());

    evidence.mark_sidebar_edit_ready(false);
    assert!(!evidence.scenario_ready());
    evidence.mark_sidebar_edit_ready(true);
    assert!(evidence.scenario_ready());
    assert!(!evidence.sidebar_edit_requested());
}

#[test]
fn telemetry_paused_capture_waits_for_live_data_and_requires_paused_projection() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::TelemetryPaused));
    assert!(!evidence.telemetry_paused_requested());

    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.telemetry_paused_requested());

    evidence.mark_telemetry_paused_ready(false);
    assert!(!evidence.scenario_ready());
    evidence.mark_telemetry_paused_ready(true);
    assert!(evidence.scenario_ready());
    assert!(!evidence.telemetry_paused_requested());
}

#[test]
fn system_about_capture_waits_for_live_data_and_requires_open_projection() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::SystemAbout));
    assert!(!evidence.system_about_requested());
    assert!(!evidence.schedule_system_about_presentation());
    assert!(!evidence.mark_system_about_presented(true));

    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.system_about_requested());

    evidence.mark_system_about_ready(false);
    assert!(!evidence.scenario_ready());
    evidence.mark_system_about_ready(true);
    assert!(evidence.scenario_ready());
    assert!(!evidence.system_about_requested());
    assert!(evidence.schedule_system_about_presentation());
    assert!(!evidence.schedule_system_about_presentation());
    assert!(!evidence.mark_system_about_presented(false));
    assert!(evidence.mark_system_about_presented(true));
    assert!(!evidence.mark_system_about_presented(true));
}

#[test]
fn mc07_capture_readiness_case_about_capture_waits_for_live_data_and_requires_open_projection() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::About));
    assert!(!evidence.about_requested());

    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.about_requested());

    evidence.mark_about_ready(false);
    assert!(!evidence.scenario_ready());
    evidence.mark_about_ready(true);
    assert!(evidence.scenario_ready());
    assert!(!evidence.about_requested());
}

#[test]
fn first_run_capture_waits_for_live_data_and_uses_fixed_fixture_values() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::FirstRun));
    assert!(!evidence.first_run_requested());

    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = vec![ProcessItem::default()];
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.first_run_requested());

    let info = setup_script_info();
    assert_eq!(
        info.path,
        std::path::Path::new("/usr/share/taskforest/setup/99-taskforest.rules")
    );
    assert_eq!(
        info.run_command,
        "pkexec /usr/libexec/taskforest-setup-helper install"
    );
    assert_eq!(
        info.revert_command,
        "pkexec /usr/libexec/taskforest-setup-helper revert"
    );

    evidence.mark_first_run_ready(false);
    assert!(!evidence.scenario_ready());
    evidence.mark_first_run_ready(true);
    assert!(evidence.scenario_ready());
    assert!(!evidence.first_run_requested());
}

#[test]
fn apps_zero_gray_capture_keeps_zero_values_measured_and_fixture_bounded() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::AppsZeroGray));
    assert!(evidence.apps_zero_gray_enabled());
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = Vec::new();

    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.scenario_ready());
    assert_eq!(processes.len(), 2);
    assert!(processes.iter().all(|process| {
        process.current_cpu_percentage() == Some(0.0)
            && process.current_memory_pss_bytes() == Some(0)
            && process.current_swap_bytes() == Some(0)
            && process.current_disk_read_bytes_per_sec() == Some(0)
            && process.current_disk_write_bytes_per_sec() == Some(0)
    }));

    let before = processes.len();
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert_eq!(processes.len(), before, "fixture refresh must stay bounded");
}

#[test]
fn apps_group_capture_keeps_a_bounded_expanded_fixture_after_refresh() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::AppsGroupExpanded));
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = Vec::new();

    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.apps_group_expanded_requested());
    assert_eq!(processes.len(), 3);
    assert!(
        processes
            .iter()
            .all(|process| process.name == "capture-browser")
    );
    assert!(processes.iter().all(|process| {
        process
            .current_application_identity()
            .is_some_and(|identity| identity.has_icon_asset())
    }));

    evidence.mark_apps_group_expanded_ready(false);
    assert!(!evidence.scenario_ready());
    evidence.mark_apps_group_expanded_ready(true);
    assert!(evidence.scenario_ready());
    assert!(!evidence.apps_group_expanded_requested());

    let before = processes.len();
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert_eq!(processes.len(), before, "fixture refresh must stay bounded");
}

#[test]
fn apps_container_capture_keeps_two_typed_buckets_and_a_host_row() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::AppsContainerGroup));
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = Vec::new();

    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.apps_container_group_requested());
    assert_eq!(processes.len(), 5);
    let mut runtimes = processes
        .iter()
        .filter_map(|process| {
            process
                .current_container_metadata()
                .map(|metadata| metadata.runtime.display_label())
        })
        .collect::<Vec<_>>();
    runtimes.sort_unstable();
    assert_eq!(runtimes, ["Docker", "Docker", "Podman", "Podman"]);
    assert!(
        processes
            .iter()
            .any(|process| process.current_container_metadata().is_none())
    );

    evidence.mark_apps_container_group_ready(false);
    assert!(!evidence.scenario_ready());
    evidence.mark_apps_container_group_ready(true);
    assert!(evidence.scenario_ready());

    let before = processes.len();
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert_eq!(processes.len(), before, "fixture refresh must stay bounded");
}

#[test]
fn apps_identity_matrix_fixture_keeps_three_validated_target_shapes() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::AppsIdentityMatrix));
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = Vec::new();

    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert!(evidence.apps_identity_matrix_requested());
    assert_eq!(processes.len(), 3);
    for (name, launcher_id, executable_fragment) in [
        ("chrome", "chrome-mail.desktop", "/opt/google/chrome/chrome"),
        ("snap", "snap.firefox_firefox.desktop", "/usr/bin/snap"),
        (
            "AppRun",
            "portable-editor.desktop",
            "/tmp/.mount_PortableEditor-abc123/AppRun",
        ),
    ] {
        let process = processes
            .iter()
            .find(|process| process.name == name)
            .expect("identity matrix process fixture");
        assert!(process.cmdline.contains(executable_fragment));
        let identity = process
            .current_application_identity()
            .expect("identity matrix must publish an application identity");
        assert_eq!(identity.launcher_id, launcher_id);
        assert!(identity.has_icon_asset());
    }

    evidence.mark_apps_identity_matrix_ready(false);
    assert!(!evidence.scenario_ready());
    evidence.mark_apps_identity_matrix_ready(true);
    assert!(evidence.scenario_ready());
    let before = processes.len();
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    assert_eq!(
        processes.len(),
        before,
        "identity fixture must stay bounded"
    );
}

#[test]
fn health_scenarios_wait_for_exact_visible_fixture_state() {
    for scenario in [
        CaptureScenario::StorageHealth,
        CaptureScenario::SmartSelfTestConfirm,
        CaptureScenario::SensorCenter,
    ] {
        let mut evidence = CaptureEvidence::for_test(Some(scenario));
        assert!(evidence.system_health_fixture_requested());
        let mut snapshot = SystemSnapshot::default();
        evidence.on_snapshot(&mut snapshot);
        let mut processes = Vec::new();
        assert!(
            evidence
                .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
                .is_none()
        );
        let mut page = TopPage::Apps;
        let mut dashboard = DashboardState::new();
        let mut filesystems = FilesystemHealthSnapshot::default();
        let mut sensors = SensorCenterSnapshot::default();
        let outcome = evidence.on_system_health_state(
            &mut page,
            &mut dashboard,
            &mut snapshot,
            &mut filesystems,
            &mut sensors,
        );
        assert!(outcome.ready());
        assert_eq!(page, TopPage::System);
        assert_eq!(dashboard.section, SystemPageSection::Health);
        let selected_disk = &snapshot.disks[0];
        assert!(
            evidence
                .system_health_report_for(
                    &selected_disk.device_id,
                    selected_disk.device_generation,
                )
                .is_some(),
            "capture keeps one complete typed observation for the visible disk"
        );
        assert_eq!(
            matches!(
                outcome,
                SystemHealthCaptureOutcome::ReadyWithConfirmation(_)
            ),
            scenario == CaptureScenario::SmartSelfTestConfirm
        );
        assert!(evidence.scenario_ready());
    }
}

#[test]
fn dynamic_device_capture_installs_battery_and_fan_fixture_after_readiness() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::BatteryFanPerformance));
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = Vec::new();
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_none()
    );
    let mut page = TopPage::Apps;
    let mut power_supplies = PowerSupplySnapshot::default();
    let mut sensors = SensorCenterSnapshot::default();
    assert!(evidence.on_dynamic_device_state(&mut page, &mut power_supplies, &mut sensors,));
    assert_eq!(page, TopPage::Performance);
    assert_eq!(power_supplies.batteries.len(), 1);
    assert!(
        sensors
            .readings
            .iter()
            .any(|reading| reading.quantity() == &SensorQuantity::FanSpeed)
    );
    assert!(!evidence.scenario_ready());
    let (store, ingestor) =
        TelemetryStore::shared_with_correlated_ingestion(HistoryRetention::uniform(32));
    assert!(evidence.seed_dynamic_capture_history(&store.system_history, &ingestor, 10_000));
    assert!(evidence.scenario_ready());
    assert!(!evidence.on_dynamic_device_state(&mut page, &mut power_supplies, &mut sensors,));
}

#[test]
fn partition_capture_installs_mounted_and_unmounted_children() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::PartitionDiskUsage));
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);

    assert!(evidence.scenario_ready());
    assert_eq!(snapshot.disks.len(), 1);
    assert_eq!(snapshot.disks[0].partitions.len(), 3);
    assert_eq!(
        snapshot.disks[0].partitions[0].current_used_bytes(),
        Some(600 * 1024 * 1024 * 1024)
    );
    assert_eq!(
        snapshot.disks[0].partitions[1].mount_point,
        "/mnt/capture/long-mount-point-for-layout-regression/home"
    );
    assert_eq!(snapshot.disks[0].partitions[2].current_used_bytes(), None);
    assert_eq!(snapshot.disks[0].partitions[2].current_free_bytes(), None);
}

#[test]
fn process_memory_capture_fixture_keeps_pss_and_swap_separate() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::ProcessMemoryPssSwap));
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    let mut processes = Vec::new();
    assert!(matches!(
        evidence.on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes),
        Some(CaptureProcessAction::Properties(
            _,
            ProcessDetailsSection::Overview
        ))
    ));
    let process = processes.first().expect("properties process");
    assert_eq!(process.current_memory_bytes(), Some(315 * 1024 * 1024));
    assert_eq!(process.current_memory_pss_bytes(), Some(240 * 1024 * 1024));
    assert_eq!(process.memory_uss_bytes(), Some(192 * 1024 * 1024));
    assert_eq!(process.current_swap_bytes(), Some(64 * 1024 * 1024));
    assert!(
        !evidence.scenario_ready(),
        "the semantic action alone cannot certify pixels"
    );
    assert!(evidence.schedule_process_properties_presentation(true));
    evidence.mark_process_properties_presented(true);
    assert!(evidence.scenario_ready());
    assert!(
        evidence
            .on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes)
            .is_some()
    );
    assert_eq!(processes.len(), 1, "fixture refresh stays bounded");
}

#[test]
fn smart_scenario_prepares_explicit_missing_tool_state() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::SmartMissingTool));
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    assert!(evidence.telemetry_ready());
    assert!(evidence.scenario_ready());
    assert_eq!(snapshot.disks.len(), 1);
    let disk = &snapshot.disks[0];
    assert_eq!(disk.smart_availability, SmartAvailability::MissingTool);
    assert!(disk.smart_temperature_c.is_none());
    assert!(disk.smart_critical_warning.is_none());
    assert!(disk.smart_power_on_hours.is_none());
}

#[test]
fn mc02_hotplug_case_hotplug_capture_exposes_disconnect_after_stable_identity_was_seen() {
    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::DeviceHotplug));
    let mut snapshot = SystemSnapshot::default();
    evidence.on_snapshot(&mut snapshot);
    assert_eq!(snapshot.disks[0].device_id, "disk:wwid:capture-hotplug");
    assert_eq!(snapshot.disks[0].device_generation.get(), 1);
    assert!(!evidence.scenario_ready());
    evidence.on_snapshot(&mut snapshot);
    assert!(snapshot.disks.is_empty());
    assert!(evidence.scenario_ready());

    // The disconnect projection remains stable while the screenshot runner
    // settles. A later provider refresh must then publish the same stable
    // identity as a new generation. This is the recovery half of the hot-plug
    // contract; the screenshot marker remains on the disconnected frame.
    for _ in 0..3 {
        evidence.on_snapshot(&mut snapshot);
        assert!(snapshot.disks.is_empty());
    }
    evidence.on_snapshot(&mut snapshot);
    assert_eq!(snapshot.disks.len(), 1);
    assert_eq!(snapshot.disks[0].device_id, "disk:wwid:capture-hotplug");
    assert_eq!(snapshot.disks[0].device_generation.get(), 2);
}

#[test]
fn intel_and_alert_capture_states_keep_optional_values_honest() {
    let mut intel = CaptureEvidence::for_test(Some(CaptureScenario::IntelGpuTelemetry));
    let mut snapshot = SystemSnapshot::default();
    intel.on_snapshot(&mut snapshot);
    let gpu = &snapshot.gpu[0];
    assert_eq!(gpu.current_utilization_pct(), Some(37.0));
    assert_eq!(gpu.current_frequency_mhz(), Some(1_850));
    assert_eq!(gpu.current_idle_residency_pct(), Some(62.0));
    assert_eq!(gpu.current_temperature_c(), None);
    assert_eq!(gpu.current_power_w(), None);
    assert_eq!(gpu.current_memory_total_bytes(), None);
    let mut alert = CaptureEvidence::for_test(Some(CaptureScenario::ActiveAlert));
    alert.on_snapshot(&mut snapshot);
    assert_eq!(snapshot.disks[0].smart_critical_warning, Some(true));
}

#[test]
fn gpu_engine_inventory_capture_seeds_five_typed_aggregate_and_engine_frames() {
    use crate::gpui_app::history_samples::gpu_engine_samples;
    use taskforest_core::core::DeviceGeneration;
    use taskmanager_shell::presentation::gpu_chart_metric::GpuChartMetric;
    use taskmanager_telemetry_store::TelemetryStore;
    use taskmanager_telemetry_store::live_graph::LiveGraphHistory;

    let mut evidence = CaptureEvidence::for_test(Some(CaptureScenario::GpuEngineInventory));
    let mut snapshot = SystemSnapshot {
        timestamp_ms: 10_000,
        ..SystemSnapshot::default()
    };
    evidence.on_snapshot(&mut snapshot);
    let gpu = &snapshot.gpu[0];
    assert_eq!(gpu.device_id, "gpu:capture:engine-inventory");
    assert_eq!(gpu.device_generation, DeviceGeneration::new(1));
    assert_eq!(gpu.engines.len(), 2);
    assert!(!evidence.scenario_ready());

    let mut processes = Vec::new();
    evidence.on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes);
    let (store, ingestor) =
        TelemetryStore::shared_with_correlated_ingestion(HistoryRetention::uniform(32));
    let graph_cache = crate::gpui_app::graph::new_graph_cache();
    let live_graph = LiveGraphHistory::from_store(store.clone(), 32);
    assert!(evidence.seed_gpu_engine_inventory_history(
        &store.system_history,
        &ingestor,
        snapshot.timestamp_ms,
    ));
    assert!(evidence.scenario_ready());
    let aggregate_samples = gpu_chart_metric_history(
        &live_graph,
        "gpu:capture:engine-inventory",
        1,
        GpuChartMetric::Utilization,
    );
    assert_eq!(aggregate_samples.len(), 5);
    assert_eq!(
        aggregate_samples.last().copied(),
        gpu.current_utilization_pct(),
        "the captured current aggregate fact must equal the last graphed sample"
    );
    for engine in ["Render/3D", "Video Decode"] {
        let samples = gpu_engine_samples(
            &graph_cache,
            &store.system_history,
            "gpu:capture:engine-inventory",
            DeviceGeneration::new(1),
            engine,
        );
        assert_eq!(samples.len(), 5, "{engine} must retain every capture frame");
        assert_eq!(
            samples.last().copied(),
            gpu.engines
                .iter()
                .find(|candidate| candidate.name == engine)
                .map(|candidate| candidate.usage_pct),
            "the captured current {engine} fact must equal the last graphed sample"
        );
    }
}

#[test]
fn system_inventory_capture_waits_for_fixture_layout_and_visible_scroll_before_marker() {
    for scenario in [CaptureScenario::SystemNpu, CaptureScenario::SystemHardware] {
        let mut evidence = CaptureEvidence::for_test(Some(scenario));
        let mut snapshot = SystemSnapshot::default();
        let mut processes = Vec::new();
        evidence.on_snapshot(&mut snapshot);
        evidence.on_processes_update(true, PROCESSES_OBSERVED_AT_MS, &mut processes);

        let fixture = evidence
            .system_hardware_npu_fixture()
            .expect("system NPU capture installs the typed NPU fixture");
        assert!(fixture.is_success());
        evidence.mark_system_inventory_fixture_ready(true);
        assert!(evidence.system_inventory_layout_requested());
        assert!(evidence.schedule_system_inventory_scroll());
        assert!(!evidence.schedule_system_inventory_scroll());
        evidence.mark_system_inventory_scroll_applied(false);
        assert!(evidence.system_inventory_layout_requested());

        assert!(evidence.schedule_system_inventory_scroll());
        evidence.mark_system_inventory_scroll_applied(true);
        assert!(evidence.scenario_ready());
        assert!(!evidence.system_inventory_layout_requested());
    }
}

/// The capture-evidence route runs the production shell, where the privileged
/// `telemetry.cpu.msr` lane cannot produce a readout on the disposable capture
/// host. The capture hook must seed the same synthetic readout the demo
/// builders use — exactly once, and only while capture evidence is enabled —
/// so the receipt shows the real-time thermal-status row and the live path
/// never does.
#[test]
fn capture_seeds_the_synthetic_thermal_status_readout_once() {
    i18n::set_language(i18n::Language::En);
    let mut evidence = CaptureEvidence::for_test(None);
    let mut shell = DirectTrackState::default();
    assert!(
        evidence.seed_msr_readout(&mut shell),
        "the capture hook must seed the synthetic readout"
    );
    assert_eq!(
        msr_thermal_status_segments(shell.msr_readout_state()),
        vec!["CPU 0 Asserted", "CPU 1 —"],
        "the capture receipt must fold the same synthetic readout as the demo"
    );
    assert!(
        !evidence.seed_msr_readout(&mut shell),
        "the capture hook must seed exactly once per session"
    );

    let mut live = CaptureEvidence::default();
    assert!(
        !live.seed_msr_readout(&mut shell),
        "the production live path must never seed the fixture readout"
    );
}
