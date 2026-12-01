//! Capture-only systems applied after one accepted platform batch.

use crate::gpui_app::processes_view::rows::expand_all;
use gpui::Context;
use taskforest_core::core::DiagnosticBundleError;
use taskforest_core::core::DiagnosticBundleErrorKind;
use taskforest_core::core::identity::ProviderId;
use taskforest_core::core::metrics::ScalarAvailability;
use taskforest_core::core::process::ProcessCategory;
use taskforest_core::core::session::SessionControlAction;
use taskforest_core::core::source::{SourceOutcome, SourceStatus};
use taskmanager_application::ProcessDetailsSection;
use taskmanager_application::TelemetryRefreshPolicyChange;
use taskmanager_application::diagnostics::DiagnosticBundleUiState;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_application::{PendingConfirmation, PlatformEventBatch};
use taskmanager_shell::SortCol;
use taskmanager_shell::SortDir;
use taskmanager_shell::app::alert_rows::AlertRowFamily;
use taskmanager_shell::fixture::DirectTrackSeedFact;
use taskmanager_shell::fixture::process_insights::process_insights_projection;
use taskmanager_shell::fixture::seed_direct_track_fact;
use taskmanager_shell::fixture::setup::setup_script_info;
use taskmanager_shell::fixture::smbios_memory::seed_direct_memory_inventory;

use super::super::capture::session_control_fixture;
use super::super::{CaptureProcessAction, RootView, SelectedDevice, TopPage, WindowSurfaceKind};
use taskforest_core::core::process::ContainerRuntime;

use taskmanager_application::first_run::FirstRunController;
use taskmanager_application::process_category_projection::category_expansion_key;
use taskmanager_shell::container_expansion_key;

pub(super) fn apply_platform_batch(
    view: &mut RootView,
    batch: PlatformEventBatch,
    cx: &mut Context<RootView>,
) {
    let changes = view.apply_platform_event_batch(batch, cx);
    if changes.frame_commit.is_committed() {
        view.sync_capture_snapshot_system();
        view.telemetry_frame_state = view.projection().telemetry_frame_state();
    }
    if changes.frame_commit.is_committed() || changes.dynamic_devices {
        let selected = view.selected;
        if view.capture_evidence.preserve_hotplug_selection() {
            view.reconcile_device_selection();
        } else {
            view.select_device(selected);
        }
    }
    apply_process_capture(view, changes.processes, cx);
    apply_inventory_capture(
        view,
        changes.services,
        changes.startup,
        changes.startup || changes.startup_evidence,
        cx,
    );
    apply_shell_capture(view, cx);
    view.publish_accessibility_snapshot();
    cx.notify();
}

fn apply_process_capture(view: &mut RootView, processes_updated: bool, cx: &mut Context<RootView>) {
    if let Some(action) = view.sync_capture_process_system(processes_updated) {
        match action {
            CaptureProcessAction::ApplicationSelection(root_identity) => {
                view.page = TopPage::Apps;
                view.select_application_root(root_identity);
            }
            CaptureProcessAction::Batch(intent) => {
                view.page = TopPage::Apps;
                let anchor = intent.targets.last().and_then(|target| target.live_key());
                view.replace_process_selection(
                    intent.targets.iter().filter_map(|target| target.live_key()),
                    anchor,
                );
                view.arm_confirmation(PendingConfirmation::ProcessBatch(intent));
                view.capture_evidence.mark_process_batch_ready(
                    view.process_batch_confirmation().is_some(),
                    view.selected_process_count(),
                );
            }
            CaptureProcessAction::Properties(identity, section) => {
                view.open_process_details(identity, section);
            }
            CaptureProcessAction::Insights(identity) => {
                view.open_process_details(identity, ProcessDetailsSection::Insights);
                view.select_process_insight_facet(view.capture_evidence.properties_insight_facet());
                if let Some(projection) = view
                    .process_properties_target()
                    .cloned()
                    .and_then(process_insights_projection)
                {
                    view.process_insights.install_capture_projection(projection);
                }
            }
        }
    }
    apply_process_page_capture(view, cx);
}

fn apply_process_page_capture(view: &mut RootView, cx: &mut Context<RootView>) {
    if view.capture_evidence.apps_search_highlight_requested() {
        view.page = TopPage::Apps;
        view.set_process_query("f");
        if let Some(input) = view.search_input.as_ref().cloned() {
            input.update(cx, |state, cx| state.set_value("f", cx));
        }
    }
    if view.capture_evidence.sidebar_hidden_requested() {
        view.page = TopPage::Performance;
        view.sidebar_visible = false;
        view.capture_evidence
            .mark_sidebar_hidden_ready(!view.sidebar_visible);
    }
    if view.capture_evidence.sidebar_edit_requested() {
        view.page = TopPage::Performance;
        view.sidebar_visible = true;
        view.sidebar_edit_mode = true;
        view.capture_evidence
            .mark_sidebar_edit_ready(view.sidebar_edit_mode);
    }
    if view.capture_evidence.telemetry_paused_requested() {
        view.page = TopPage::Performance;
        view.telemetry_refresh_policy
            .apply(TelemetryRefreshPolicyChange::SetControlHeld(true));
        view.capture_evidence
            .mark_telemetry_paused_ready(view.telemetry_refresh_policy.is_paused());
    }
    if view.capture_evidence.apps_group_expanded_requested() {
        configure_category_apps(view);
        view.set_process_query("capture-browser");
        expand_all(view);
        let (rows, _, _) = view.processes_projection();
        let aggregate_partial = rows.iter().any(|row| {
            row.cpu_aggregate
                .as_ref()
                .is_some_and(|cpu| matches!(cpu.availability(), ScalarAvailability::Partial(_)))
                && row.memory_aggregate.as_ref().is_some_and(|memory| {
                    matches!(memory.availability(), ScalarAvailability::Partial(_))
                })
        });
        let expanded = aggregate_partial
            && rows.iter().any(|row| row.depth >= 3)
            && rows
                .iter()
                .filter(|row| row.process_identity.is_some())
                .count()
                == 3
            && rows.iter().all(|row| !row.has_children || !row.collapsed);
        view.capture_evidence
            .mark_apps_group_expanded_ready(expanded);
    }
    if view.capture_evidence.apps_container_group_requested() {
        view.page = TopPage::Apps;
        view.set_process_query("");
        view.processes_state.expanded_apps.clear();
        for runtime in [ContainerRuntime::Docker, ContainerRuntime::Podman] {
            let id = match runtime {
                ContainerRuntime::Docker => {
                    "9f2c1d4e8a7b6c5d4e3f2a1b0c9d8e7f6a5b4c3d2e1f0a9b8c7d6e5f4a3b2c1d"
                }
                ContainerRuntime::Podman => {
                    "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f809"
                }
                _ => continue,
            };
            let metadata = taskforest_core::core::process::ContainerMetadata::new(runtime, id);
            view.processes_state
                .expanded_apps
                .insert(container_expansion_key(&metadata));
        }
        let (rows, _, _) = view.processes_projection();
        let buckets: Vec<_> = rows
            .iter()
            .filter(|row| row.container_badge.is_some())
            .collect();
        let ready = buckets.len() == 2
            && buckets.iter().all(|row| !row.collapsed)
            && rows
                .iter()
                .filter(|row| row.container_badge.is_none() && row.process_identity.is_some())
                .count()
                >= 4;
        view.capture_evidence.mark_apps_container_group_ready(ready);
    }
    if view.capture_evidence.performance_chart_detached_requested() {
        view.page = TopPage::Performance;
        view.selected = SelectedDevice::Cpu;
        view.detach_performance_chart(cx);
        let detached =
            view.detached_chart.session().is_some() && view.detached_chart_window.is_some();
        view.capture_evidence
            .mark_performance_chart_detached_ready(detached);
    }
    if view.capture_evidence.apps_identity_matrix_requested() {
        view.set_process_query("");
        configure_category_apps(view);
        let (rows, _, _) = view.processes_projection();
        let expected = ["Mail PWA", "Firefox (Snap)", "Portable Editor (AppImage)"];
        let ready = expected.iter().all(|name| {
            rows.iter().any(|row| {
                row.application_identity.as_ref().is_some_and(|identity| {
                    identity.display_name == *name && identity.has_icon_asset()
                })
            })
        });
        view.capture_evidence.mark_apps_identity_matrix_ready(ready);
    }
    if view.capture_evidence.system_about_requested() {
        view.page = TopPage::System;
        view.dashboard.section = SystemPageSection::Hardware;
        view.show_system_about();
        view.capture_evidence.mark_system_about_ready(
            view.window_surface_kind() == Some(WindowSurfaceKind::SystemAbout),
        );
    }
    if view.capture_evidence.about_requested() {
        view.page = TopPage::System;
        view.dashboard.section = SystemPageSection::Hardware;
        view.show_about();
        view.capture_evidence
            .mark_about_ready(view.window_surface_kind() == Some(WindowSurfaceKind::About));
    }
    if view.capture_evidence.first_run_requested() {
        view.first_run = FirstRunController::from_observation(Some(setup_script_info()));
        view.show_first_run();
        view.capture_evidence
            .mark_first_run_ready(view.first_run_open());
    }
}

fn configure_category_apps(view: &mut RootView) {
    view.page = TopPage::Apps;
    view.set_process_sort(SortCol::Cpu, SortDir::Desc);
    view.processes_state.expanded_apps.clear();
    view.processes_state
        .expanded_apps
        .insert(category_expansion_key(ProcessCategory::Application));
}

fn apply_inventory_capture(
    view: &mut RootView,
    services_updated: bool,
    startup_updated: bool,
    restore_startup_fixture: bool,
    cx: &mut Context<RootView>,
) {
    let service_capture_update =
        services_updated || view.capture_evidence.service_inventory_capture_requested();
    if let Some(service) = view.sync_capture_service_system(service_capture_update) {
        view.page = TopPage::Services;
        view.open_service_details(service.clone());
        super::super::capture::service_logs::seed(view, &service);
        view.capture_evidence
            .mark_service_details_ready(view.service_details_target().is_some());
    }
    if view.capture_evidence.services_search_highlight_requested() {
        view.page = TopPage::Services;
        view.shell.services.set_query("4");
        if let Some(input) = view.services_search.as_ref().cloned() {
            input.update(cx, |state, cx| state.set_value("4", cx));
        }
    }
    let startup_capture_update =
        startup_updated || view.capture_evidence.startup_inventory_capture_requested();
    if view.sync_capture_startup_system(
        startup_capture_update,
        restore_startup_fixture || startup_capture_update,
    ) {
        view.page = TopPage::Startup;
        let entries = view.startup_entries_rc().clone();
        view.capture_evidence
            .mark_startup_impact_ready(true, &entries);
        let evidence = view.startup_boot_evidence().cloned();
        view.capture_evidence
            .mark_startup_failure_evidence_ready(true, evidence.as_ref());
        view.capture_evidence.mark_startup_boot_markers_ready(
            true,
            view.startup_boot_evidence().is_some()
                && view.capture_evidence.startup_boot_baseline().is_some(),
        );
    }
}

fn apply_shell_capture(view: &mut RootView, cx: &mut Context<RootView>) {
    // Capture evidence runs the production shell, where the privileged
    // `telemetry.cpu.msr` lane cannot produce a readout on the disposable
    // capture host. Seed the same synthetic readout the demo builders use so
    // the receipt shows the real-time thermal-status row. FIXTURE DATA, not a
    // live privileged read: the seed is a no-op unless capture evidence is
    // enabled.
    let _ = view.capture_evidence.seed_msr_readout(&mut view.shell);
    if view
        .capture_evidence
        .session_control_confirmation_requested()
    {
        let session = session_control_fixture();
        seed_direct_track_fact(
            &mut view.shell,
            DirectTrackSeedFact::Sessions(Some(vec![session.clone()])),
        );
        seed_direct_track_fact(
            &mut view.shell,
            DirectTrackSeedFact::SessionsSource(Some(vec![SourceStatus {
                provider: ProviderId::borrowed("capture.sessions"),
                outcome: SourceOutcome::Available,
                item_count: 1,
            }])),
        );
        let projection = view.projection();
        view.materialized.replace_sessions(
            projection.sessions_revision,
            projection.sessions.clone().unwrap_or_default(),
            projection.sessions_source.clone().unwrap_or_default(),
        );
        view.page = TopPage::Users;
        view.selected_session = session.identity();
        let armed =
            view.request_session_control_confirmation(&session, SessionControlAction::Disconnect);
        let visible_intent = matches!(
            view.pending_confirmation(),
            Some(PendingConfirmation::SessionControl(intent))
                if intent.session.identity() == session.identity()
                    && intent.action == SessionControlAction::Disconnect
        );
        view.capture_evidence
            .mark_session_control_confirmation_ready(armed && visible_intent);
    }
    if let Some(snapshot) = view.capture_evidence.system_hardware_npu_fixture() {
        seed_direct_memory_inventory(&mut view.shell);
        seed_direct_track_fact(&mut view.shell, DirectTrackSeedFact::NpuInventory(snapshot));
        let revision = view.projection().system_revision;
        let snapshot = view.projection().npu_inventory.clone();
        view.materialized.replace_npu_inventory(revision, snapshot);
        let installed = view.npu_inventory().is_some_and(|inventory| {
            inventory.is_success()
                && inventory
                    .devices
                    .iter()
                    .any(|device| device.device_id.as_str() == "accel:capture-npu0")
        });
        view.capture_evidence
            .mark_system_inventory_fixture_ready(installed);
    }
    if view.capture_evidence.active_alert_capture_enabled() {
        let mut snapshot = view.system_snapshot().clone();
        for elapsed in [0, 10_000] {
            snapshot.timestamp_ms = snapshot.timestamp_ms.saturating_add(elapsed);
            let _ = view.shell.evaluate_alerts(&snapshot, snapshot.timestamp_ms);
        }
        let active = view
            .shell
            .projection()
            .alert_center
            .active_alerts()
            .to_vec();
        let ready = !active.is_empty();
        let revision = view
            .shell
            .projection()
            .alert_row_projection_generation(AlertRowFamily::Active)
            .data_revision()
            .get();
        view.materialize_active_alerts(revision, active);
        if ready {
            view.capture_evidence.mark_active_alert_ready();
        }
    }
    let timestamp_ms = view.system_snapshot().timestamp_ms;
    if view.capture_evidence.seed_gpu_engine_inventory_history(
        &view.telemetry.system_history,
        &view.telemetry_ingestor,
        timestamp_ms,
    ) {
        view.page = TopPage::Performance;
        view.select_device(SelectedDevice::Gpu(0));
    }
    if view.capture_evidence.history_replay_open_requested() {
        view.page = TopPage::Performance;
        if view.history_replay_entry_available() {
            view.toggle_history_replay(cx);
            view.capture_evidence.note_history_replay_opened();
        }
    }
    if view.capture_evidence.diagnostic_preview_requested() {
        view.page = TopPage::System;
        view.open_diagnostic_preview();
        view.capture_evidence
            .mark_diagnostic_preview_ready(matches!(
                view.diagnostic_bundle_state(),
                Some(DiagnosticBundleUiState::Preview(_))
            ));
    }
    if view.capture_evidence.diagnostic_failure_requested() {
        view.page = TopPage::System;
        view.show_diagnostic_bundle_state(DiagnosticBundleUiState::Failed(
            DiagnosticBundleError::new(DiagnosticBundleErrorKind::Io),
        ));
        view.capture_evidence
            .mark_diagnostic_failure_ready(matches!(
                view.diagnostic_bundle_state(),
                Some(DiagnosticBundleUiState::Failed(_))
            ));
    }
    view.prepare_dashboard_capture_history();
    let panel = view.capture_evidence.on_dashboard_state(
        &mut view.dashboard,
        &view.telemetry.system_history,
        &view.telemetry_ingestor,
        timestamp_ms,
    );
    if let Some(events) = view.capture_evidence.take_event_history_fixture() {
        view.shell.replace_alert_event_history(events);
    }
    if let Some(panel) = panel {
        view.show_dashboard_panel(panel);
    }
}
