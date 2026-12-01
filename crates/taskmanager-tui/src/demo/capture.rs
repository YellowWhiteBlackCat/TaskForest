//! Capture readiness and normal settings input preparation.

use crate::{TuiApp, TuiSurface};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use taskforest_core::core::metrics::{ScalarAvailability, SmartAvailability};
use taskforest_core::core::session::{
    SessionControlAction, SessionFamily, SessionFamilyFact, SessionIncarnation, SessionItem,
};
use taskforest_core::core::target::SessionId;
use taskmanager_application::{AppPage, ConfirmationKind};
use taskmanager_shell::fixture::process_insights::process_properties_capture_data_ready;
use taskmanager_shell::fixture::process_tree::{
    seed_shell_container_groups, seed_shell_process_tree_with_partial_aggregate,
};
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
use taskmanager_shell::presentation::command_identity_summary;
use taskmanager_ui_contract::navigation::NavOrientation;

/// A scene is ready only when its requested product state exists.
#[must_use]
pub(crate) fn scene_capture_ready(app: &TuiApp) -> bool {
    let Ok(scene) = std::env::var("TM_TUI_CAPTURE_SCENE") else {
        return true;
    };
    if matches!(scene.as_str(), "keyboard-help" | "keyboard-help-end") {
        app.help_open() && (scene != "keyboard-help-end" || app.help_scroll > 0)
    } else if matches!(
        scene.as_str(),
        "process-properties-performance"
            | "process-memory-pss-swap"
            | "process-network-details"
            | "process-gpu-details"
            | "process-resource-limits"
            | "process-isolation"
    ) {
        app.process_properties().is_some()
            && process_properties_capture_data_ready(&app.shell, &scene)
    } else if scene == "active-alert" {
        app.health_open()
            && app.health_review.mode == crate::health_review::HealthReviewMode::ActiveAlerts
            && !app
                .shell
                .projection()
                .alert_center
                .active_alerts()
                .is_empty()
    } else if matches!(
        scene.as_str(),
        "battery-fan-performance" | "battery-live-performance"
    ) {
        app.projection()
            .power_supplies
            .as_ref()
            .is_some_and(|power| {
                power.batteries.iter().any(|battery| {
                    battery.current_capacity_pct() == Some(78)
                        && app
                            .shell
                            .history
                            .battery_capacity_pct_for(&battery.id)
                            .len()
                            >= 8
                        && app.shell.history.battery_power_w_for(&battery.id).len() >= 8
                })
            })
    } else if matches!(scene.as_str(), "smart-missing-tool" | "smart-permission") {
        let expected = if scene == "smart-missing-tool" {
            SmartAvailability::MissingTool
        } else {
            SmartAvailability::PermissionDenied
        };
        app.projection().snapshot.as_ref().is_some_and(|snapshot| {
            snapshot
                .disks
                .iter()
                .any(|disk| disk.smart_availability == expected)
        })
    } else if matches!(scene.as_str(), "storage-health" | "sensor-center") {
        let expected = if scene == "storage-health" {
            crate::health_review::HealthReviewMode::Storage
        } else {
            crate::health_review::HealthReviewMode::Sensors
        };
        app.health_open()
            && app.health_review.mode == expected
            && app
                .projection()
                .storage_health_projection()
                .is_some_and(|(snapshot, _)| snapshot.filesystems.len() == 3)
            && app
                .projection()
                .sensors
                .as_ref()
                .is_some_and(|snapshot| snapshot.readings.len() == 4)
    } else if scene == "apps-zero-gray" {
        app.prefs.gray_zero
            && app
                .selected_detail_process()
                .is_some_and(|process| process.current_cpu_percentage() == Some(0.0))
    } else if scene == "apps-empty" {
        app.page() == AppPage::Applications
            && app
                .projection()
                .processes
                .as_ref()
                .is_some_and(|processes| processes.is_empty())
            && app.query.trim().is_empty()
    } else if scene == "apps-identity-matrix" {
        app.page() == AppPage::Applications
            && app
                .selected_detail_process()
                .is_some_and(|process| command_identity_summary(&process).is_some())
    } else if matches!(scene.as_str(), "event-center" | "health-review-events") {
        app.health_open()
            && app.health_review.mode == crate::health_review::HealthReviewMode::Events
            && !app.projection().alert_center.event_history().is_empty()
    } else if scene == "users-session-confirmation" {
        app.page() == AppPage::Users
            && app.shell.confirmation_kind() == Some(ConfirmationKind::SessionControl)
            && app.shell.pending_session().is_some_and(|pending| {
                pending.action == SessionControlAction::Disconnect
                    && pending.session.identity().is_some()
            })
    } else if scene == "alert-rules-manager" {
        app.health_open()
            && !app
                .shell
                .projection()
                .alert_center
                .managed_rules()
                .is_empty()
    } else if scene == "startup-failure-evidence" {
        app.shell
            .projection()
            .startup_boot_evidence
            .as_ref()
            .is_some_and(|evidence| {
                evidence.failed_units.len() >= 3 && evidence.critical_chain.len() >= 2
            })
    } else if scene == "settings-zero-gray" {
        app.settings_open()
            && app.settings_form.field == 24
            && app.settings_form.gray_zero
            && app.prefs.gray_zero
    } else if scene == "settings-switch-focus" {
        app.settings_open() && app.settings_form.field == 2
    } else if scene == "device-hotplug" {
        app.projection().snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.disks.iter().any(|disk| {
                disk.device_id == "disk:hotplug:usb0"
                    && disk.device_generation.get() == 2
                    && disk.media_removable() == Some(true)
            })
        })
    } else if scene == "apps-group-expanded" {
        let rows = app.process_rows_snapshot();
        rows.iter()
            .filter(|row| matches!(row, crate::process_view::ProcessRow::TreeNode { .. }))
            .count()
            >= 7
            && rows.iter().all(|row| {
                !matches!(
                    row,
                    crate::process_view::ProcessRow::Group {
                        expanded: false,
                        ..
                    } | crate::process_view::ProcessRow::TreeNode {
                        has_children: true,
                        collapsed: true,
                        ..
                    }
                )
            })
            && rows.get(app.selected).is_some_and(|row| {
                matches!(
                    row,
                    crate::process_view::ProcessRow::Group { aggregate, .. }
                        if matches!(aggregate.cpu().availability(), ScalarAvailability::Partial(_))
                            && aggregate.cpu().current_member_count() + 1
                                == aggregate.cpu().member_count()
                            && matches!(
                                aggregate.memory().availability(),
                                ScalarAvailability::Partial(_)
                            )
                            && aggregate.memory().current_member_count() + 1
                                == aggregate.memory().member_count()
                )
            })
    } else if scene == "apps-container-group" {
        let rows = app.process_rows_snapshot();
        let containers: Vec<_> = rows
            .iter()
            .filter_map(|row| match row {
                crate::process_view::ProcessRow::Group {
                    container_badge: Some(badge),
                    expanded: true,
                    count,
                    ..
                } => Some((badge.as_str(), *count)),
                _ => None,
            })
            .collect();
        containers.len() == 2
            && containers
                .iter()
                .any(|(badge, count)| *badge == "Docker" && *count == 2)
            && containers
                .iter()
                .any(|(badge, count)| *badge == "Podman" && *count == 2)
            && rows
                .iter()
                .filter(|row| matches!(row, crate::process_view::ProcessRow::TreeNode { .. }))
                .count()
                >= 4
    } else if scene == "keyboard-focus" {
        app.focus_panel == crate::FocusPanel::Details
            && app.shell.selected_process_identity().is_some()
    } else if scene == "vertical-nav" {
        app.nav_orientation == NavOrientation::Vertical && app.page() == AppPage::Applications
    } else if scene == "saved-view-presets" {
        app.local_surface_kind() == Some(crate::TuiSurfaceKind::SavedViews)
            && app
                .saved_views
                .rows
                .iter()
                .any(|preset| preset.is_user_saved())
    } else if scene == "sidebar-edit" {
        app.local_surface_kind() == Some(crate::TuiSurfaceKind::SidebarEditor)
            && app
                .sidebar_entries()
                .iter()
                .any(|entry| entry.key == "memory")
    } else {
        true
    }
}

pub(crate) fn prepare_users_session_confirmation(app: &mut TuiApp) {
    app.shell.application.active_page = AppPage::Users;
    app.selected = 0;

    let session = SessionItem {
        id: SessionId::new("capture-session-7"),
        incarnation: Some(SessionIncarnation::LinuxLogind {
            boot_id: String::from("capture-boot"),
            created_monotonic_usec: 7,
        }),
        uid: 1000,
        user: String::from("capture-user"),
        seat: Some(String::from("seat0")),
        tty: Some(String::from("tty1")),
        timestamp: None,
        family: SessionFamilyFact::Observed(SessionFamily::Console),
    };
    seed_projection_fact(
        &mut app.shell,
        ProjectionSeedFact::Sessions(Some(vec![session])),
    );

    if app.open_session_menu() {
        app.session_menu_select();
    }
}

pub(super) fn prepare_capture_settings(app: &mut TuiApp, field: usize, change: bool) {
    app.open_local_surface(TuiSurface::Settings);
    for _ in 0..field {
        let _ = crate::runtime::handle_settings_key(
            app,
            KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
        );
    }
    if change {
        let _ = crate::runtime::handle_settings_key(
            app,
            KeyEvent::new(KeyCode::Right, KeyModifiers::NONE),
        );
        let _ = crate::runtime::handle_settings_key(
            app,
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        );
        prepare_capture_settings(app, field, false);
    }
}

pub(super) fn prepare_expanded_tree(app: &mut TuiApp) {
    app.shell.application.active_page = AppPage::Applications;
    let _ = seed_shell_process_tree_with_partial_aggregate(&mut app.shell);
    app.shell.query = "capture-".into();
    let _ = crate::runtime::handle_key(app, KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL));
    app.selected = 1;
    app.sync_grouped_application_selection();
}

pub(super) fn prepare_container_groups(app: &mut TuiApp) {
    app.shell.application.active_page = AppPage::Applications;
    let _ = seed_shell_container_groups(&mut app.shell);
    app.shell.query.clear();
    app.set_tree_expanded(true);
    app.selected = 0;
    app.sync_grouped_application_selection();
}

pub(super) fn prepare_help(app: &mut TuiApp, end: bool) {
    let _ = crate::runtime::handle_key(app, KeyEvent::new(KeyCode::F(1), KeyModifiers::NONE));
    if end {
        for _ in 0..10 {
            let _ = crate::runtime::handle_key(
                app,
                KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE),
            );
        }
    }
}

pub(super) fn prepare_zero_gray(app: &mut TuiApp) {
    app.shell.application.active_page = AppPage::Applications;
    app.prefs.gray_zero = true;
    app.shell.query = "k".into();
    let _ = crate::runtime::handle_key(app, KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
}

pub(super) fn prepare_empty_processes(app: &mut TuiApp) {
    app.shell.application.active_page = AppPage::Applications;
    app.shell.query.clear();
    seed_projection_fact(
        &mut app.shell,
        ProjectionSeedFact::Processes(Some(Vec::new())),
    );
    app.selected = 0;
    app.reconcile_applications_cursor();
}
