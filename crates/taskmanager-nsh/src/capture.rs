//! Opt-in demo capture selectors for the NSH desktop product.
//!
//! The headless Wayland compositor capture script (`scripts/capture-nsh.sh`)
//! launches `taskforest-n --demo` with `TM_NSH_CAPTURE_*` environment variables
//! and waits for the receipt written by [`apply_demo_overrides`] before
//! snapshotting the real window via `niri msg action screenshot-window`.
//! Without `TM_NSH_CAPTURE_MARKER_FILE` (or outside demo mode), this module
//! does nothing.

use std::env;
use std::fs;
use std::path::PathBuf;

use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_application::{AppAction, AppPage, ProcessDetailsSection, ProcessInsightFacet};
use taskmanager_nsh_surface::bridge::{ProcessView, PropertiesAction};
use taskmanager_nsh_surface::bridge::{Session, SharedSession, ViewModel, borrow_session};
use taskmanager_theme::tokens::UiSize;

const MARKER_PATH_ENV: &str = "TM_NSH_CAPTURE_MARKER_FILE";
const PAGE_ENV: &str = "TM_NSH_CAPTURE_PAGE";
const DEVICE_ENV: &str = "TM_NSH_CAPTURE_DEVICE";
const PANEL_ENV: &str = "TM_NSH_CAPTURE_PANEL";
const MODE_ENV: &str = "TM_NSH_CAPTURE_MODE";
const UI_SIZE_ENV: &str = "TM_NSH_CAPTURE_UI_SIZE";

pub(crate) fn preview_svg() -> bool {
    env::var_os(MARKER_PATH_ENV).is_some_and(|path| !path.is_empty())
        && env::var(PANEL_ENV).as_deref() == Ok("svg-preview")
}

pub(crate) fn open_process_menu_on_mount() -> bool {
    env::var_os(MARKER_PATH_ENV).is_some_and(|path| !path.is_empty())
        && env::var(PANEL_ENV).as_deref() == Ok("io-priority")
}

fn page_for(value: Option<&str>) -> Option<AppPage> {
    match value? {
        "applications" => Some(AppPage::Applications),
        "performance" => Some(AppPage::Performance),
        "system" => Some(AppPage::System),
        "services" => Some(AppPage::Services),
        "startup" => Some(AppPage::Startup),
        "users" => Some(AppPage::Users),
        "app-history" => Some(AppPage::AppHistory),
        _ => None,
    }
}

fn page_name(page: AppPage) -> &'static str {
    match page {
        AppPage::Applications => "applications",
        AppPage::Performance => "performance",
        AppPage::System => "system",
        AppPage::Services => "services",
        AppPage::Startup => "startup",
        AppPage::Users => "users",
        AppPage::AppHistory => "app-history",
    }
}

fn select_device(session: &mut Session, device: &str) {
    let rows = session.view_model().sidebar_devices;
    let exact = rows
        .iter()
        .find(|row| row.key == device)
        .map(|row| row.key.clone());
    let key = exact.or_else(|| {
        rows.iter()
            .find(|row| {
                row.key
                    .split_once(':')
                    .map_or(row.key.as_str(), |(prefix, _)| prefix)
                    == device
            })
            .map(|row| row.key.clone())
    });
    if let Some(key) = key {
        session.select_device(&key);
    }
}

fn open_panel(session: &mut Session, panel: &str) {
    match panel {
        "settings" => session.open_settings(),
        "alerts" => session.open_alerts(),
        "alert-rules" => session.open_alert_rules(),
        "alert-events" => session.open_alert_events(),
        "containers" => session.open_containers(),
        "health" => session.open_health(),
        "storage-depletion" => {
            session.seed_demo_storage_depletion();
            session.set_system_section(SystemPageSection::Health);
        }
        "storage-pools" => {
            session.seed_demo_storage_pools();
            session.set_system_section(SystemPageSection::Health);
        }
        "saved-views" => session.open_saved_views(),
        "app-history-table" => session.seed_demo_app_history(),
        "snapshot-diff" => {
            session.seed_demo_app_history();
            session.seed_demo_snapshot_diff();
        }
        "leaderboard-evolution" => {
            session.seed_demo_app_history();
            session.seed_demo_leaderboard_evolution();
        }
        "about" => session.open_about(),
        "help" => session.open_help(),
        "run-task" => session.open_run_task(),
        "resource-limits" => {
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_resource_limits();
        }
        "io-priority" => {
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
        }
        "io-priority-properties" => {
            session.seed_demo_io_priority();
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_properties();
            if let Some(properties) = session.view_model().properties {
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Section(ProcessDetailsSection::Performance),
                );
            }
        }
        "command-identity" => {
            session.seed_demo_command_mismatch();
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_properties();
            if let Some(properties) = session.view_model().properties {
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Section(ProcessDetailsSection::Command),
                );
            }
        }
        "device-handles" => {
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_properties();
            if let Some(properties) = session.view_model().properties {
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Section(ProcessDetailsSection::Insights),
                );
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Facet(ProcessInsightFacet::OpenFiles),
                );
            }
        }
        "isolation" => {
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_properties();
            if let Some(properties) = session.view_model().properties {
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Section(ProcessDetailsSection::Insights),
                );
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Facet(ProcessInsightFacet::Isolation),
                );
            }
        }
        "threads" => {
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_properties();
            if let Some(properties) = session.view_model().properties {
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Section(ProcessDetailsSection::Insights),
                );
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Facet(ProcessInsightFacet::Threads),
                );
            }
        }
        "open-files" => {
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_properties();
            if let Some(properties) = session.view_model().properties {
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Section(ProcessDetailsSection::Insights),
                );
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Facet(ProcessInsightFacet::OpenFiles),
                );
            }
        }
        "memory-maps" => {
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_properties();
            if let Some(properties) = session.view_model().properties {
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Section(ProcessDetailsSection::Insights),
                );
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Facet(ProcessInsightFacet::MemoryMaps),
                );
            }
        }
        "memory-probe" => {
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_properties();
            if let Some(properties) = session.view_model().properties {
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Section(ProcessDetailsSection::Insights),
                );
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Facet(ProcessInsightFacet::MemoryMaps),
                );
            }
            session.seed_demo_memory_probe();
        }
        "pipe-peers" | "pipe-graph" | "uds-peers" => {
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_properties();
            if let Some(properties) = session.view_model().properties {
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Section(ProcessDetailsSection::Insights),
                );
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Facet(ProcessInsightFacet::OpenFiles),
                );
            }
            if panel == "uds-peers" {
                session.seed_demo_uds_peers();
            } else {
                session.seed_demo_pipe_peers();
            }
        }
        "network" => {
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_properties();
            if let Some(properties) = session.view_model().properties {
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Section(ProcessDetailsSection::Insights),
                );
                let _ = session.apply_process_properties(
                    properties.lease,
                    PropertiesAction::Facet(ProcessInsightFacet::Network),
                );
            }
        }
        "properties" => {
            session.select_row(0);
            session.open_properties();
        }
        "numa-thrashing" => session.seed_demo_numa_thrashing(),
        "variable-speed-replay" => session.seed_demo_performance_replay(),
        "process-label" => {
            session.seed_demo_process_label();
            session.set_process_view(ProcessView::Flat);
            session.select_row(0);
            session.open_properties();
        }
        "history-bookmarks" => {
            session.seed_demo_performance_replay();
            session.seed_demo_history_bookmarks();
        }
        "service-details" => session.open_service_details(),
        _ => {}
    }
}

fn apply_mode(session: &mut Session, target: &str) {
    for _ in 0..4 {
        let current = format!("{:?}", session.view_model().appearance.mode).to_ascii_lowercase();
        let matched = match target {
            "light" => current.contains("light"),
            "dark" => current.contains("dark"),
            "system" | "follow-native" => current.contains("native"),
            _ => true,
        };
        if matched {
            return;
        }
        session.cycle_mode();
    }
}

fn apply_ui_size(session: &mut Session, target: &str) {
    let desired = match target.trim().to_ascii_lowercase().as_str() {
        "small" => UiSize::Small,
        "standard" => UiSize::Standard,
        "large" => UiSize::Large,
        _ => return,
    };
    let want_font = desired.body_font_size().0;
    for _ in 0..UiSize::ALL.len() {
        if (session.view_model().ui_font_size - want_font).abs() < f32::EPSILON {
            return;
        }
        session.cycle_ui_size();
    }
}

/// Apply opt-in capture selectors to a newly mounted demo session and return
/// the refreshed [`ViewModel`]. Returns `initial` unchanged outside demo mode
/// or when `TM_NSH_CAPTURE_MARKER_FILE` is unset.
pub(crate) fn apply_demo_overrides(
    demo: bool,
    session: &SharedSession,
    initial: ViewModel,
) -> ViewModel {
    if !demo {
        return initial;
    }
    let Some(marker_path) = env::var_os(MARKER_PATH_ENV).filter(|v| !v.is_empty()) else {
        return initial;
    };
    let page_env = env::var(PAGE_ENV).ok();
    let device_env = env::var(DEVICE_ENV).ok();
    let panel_env = env::var(PANEL_ENV).ok();
    let mode_env = env::var(MODE_ENV).ok();
    let size_env = env::var(UI_SIZE_ENV).ok();

    let vm = {
        let mut owner = borrow_session(session);
        if let Some(mode) = mode_env.as_deref().filter(|s| !s.is_empty()) {
            apply_mode(&mut owner, mode);
        }
        if let Some(ui_size) = size_env.as_deref().filter(|s| !s.is_empty()) {
            apply_ui_size(&mut owner, ui_size);
        }
        if let Some(page) = page_for(page_env.as_deref()) {
            owner.act(AppAction::SelectPage(page));
        }
        if let Some(device) = device_env.as_deref().filter(|s| !s.is_empty()) {
            select_device(&mut owner, device);
        }
        if let Some(panel) = panel_env.as_deref().filter(|s| !s.is_empty()) {
            open_panel(&mut owner, panel);
        }
        owner.view_model()
    };

    let selected_page = page_for(page_env.as_deref()).map_or("default", page_name);
    let device = device_env.as_deref().unwrap_or("");
    let panel = panel_env.as_deref().unwrap_or("");
    let mode = mode_env.as_deref().unwrap_or("");
    let ui_size = size_env.as_deref().unwrap_or("");
    let body = format!(
        "NSH_CAPTURE_MARKER event=demo_data_ready mode=demo\n\
         NSH_CAPTURE_MARKER event=frame_ready page={selected_page} device={device} panel={panel} theme={mode} ui_size={ui_size}\n"
    );
    let _ = fs::write(PathBuf::from(marker_path), body);
    vm
}
