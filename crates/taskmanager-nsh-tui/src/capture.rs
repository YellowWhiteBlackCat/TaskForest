//! Opt-in capture receipt for the real terminal frame.
//!
//! The private capture runner supplies `TM_TUI_CAPTURE_MARKER_FILE` and waits
//! for a painted-frame receipt before it screenshots the window. This module
//! resolves that receipt from the same environment signals the runner passes,
//! applies the requested demo page/device through the shared session, and
//! emits exactly one marker set after the terminal backend has flushed a
//! frame. Without the marker path the product performs no capture work.

use std::cell::RefCell;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;

use taskmanager_application::{AppAction, AppPage};
use taskmanager_nsh_surface::bridge::Session;

use crate::profile::TerminalProfile;

const MARKER_PATH_ENV: &str = "TM_TUI_CAPTURE_MARKER_FILE";
const PAGE_ENV: &str = "TM_TUI_CAPTURE_PAGE";
const DEVICE_ENV: &str = "TM_TUI_CAPTURE_DEVICE";
const SCENE_ENV: &str = "TM_TUI_CAPTURE_SCENE";

fn page_for(page: Option<&str>, scene: Option<&str>) -> AppPage {
    match scene {
        Some("application-history-replay") => AppPage::AppHistory,
        Some("system-npu" | "system-hardware" | "system-dashboard" | "history-60m") => {
            AppPage::System
        }
        Some(
            "process-force-kill"
            | "process-context-menu"
            | "process-tree-confirm"
            | "process-batch-confirm"
            | "process-properties-performance"
            | "process-memory-pss-swap"
            | "process-network-details"
            | "process-gpu-details"
            | "process-resource-limits"
            | "process-isolation"
            | "apps-search-highlight"
            | "apps-group-expanded"
            | "apps-container-group"
            | "apps-zero-gray"
            | "apps-empty"
            | "apps-identity-matrix"
            | "keyboard-focus"
            | "vertical-nav",
        ) => AppPage::Applications,
        Some("users-session-confirmation") => AppPage::Users,
        Some("startup-impact" | "startup-failure-evidence" | "startup-boot-markers") => {
            AppPage::Startup
        }
        Some("service-details-logs" | "services-search-highlight") => AppPage::Services,
        _ => match page.unwrap_or("performance") {
            "applications" => AppPage::Applications,
            "services" => AppPage::Services,
            "system" => AppPage::System,
            "startup" => AppPage::Startup,
            "users" => AppPage::Users,
            "app-history" => AppPage::AppHistory,
            _ => AppPage::Performance,
        },
    }
}

/// Apply the runner's demo selectors through the shared owner actions.
///
/// Previewing the session's own projection keeps the marker's page/device
/// decision tied to the state the root actually renders. The shell's
/// initialization refresh is drained first so the visible device rows exist.
pub(super) fn apply_demo_overrides(session: &mut Session) {
    // The private capture runner always sets the marker path. Ordinary demo
    // launches and in-memory tests must keep the product's canonical page.
    if !env::var_os(MARKER_PATH_ENV).is_some_and(|path| !path.is_empty()) {
        return;
    }
    let page = env::var(PAGE_ENV).ok();
    let scene = env::var(SCENE_ENV).ok();
    session.act(AppAction::SelectPage(page_for(
        page.as_deref(),
        scene.as_deref(),
    )));
    if let Some(scene) = scene.as_deref() {
        session.apply_capture_scene(scene);
    }
    let Some(device) = env::var(DEVICE_ENV).ok().filter(|key| !key.is_empty()) else {
        return;
    };
    let rows = session.view_model().sidebar_devices;
    let exact = rows
        .iter()
        .find(|row| row.key == device)
        .map(|row| row.key.clone());
    let key = exact.or_else(|| {
        // A category selector takes the first row in the owner's visible
        // order; a complete owner key always wins over that fallback.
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

/// Bounded painted-frame receipt. One instance per standalone run writes at
/// most once, so a slow or repeated frame cannot duplicate a marker line.
pub(super) struct CaptureReceipt {
    path: Option<OsString>,
    profile: TerminalProfile,
    page: &'static str,
    marked: bool,
}

impl CaptureReceipt {
    pub(super) fn new(demo: bool, profile: TerminalProfile) -> Rc<RefCell<Self>> {
        let path = env::var_os(MARKER_PATH_ENV).filter(|value| !value.is_empty());
        let page = page_for(
            env::var(PAGE_ENV).ok().as_deref(),
            env::var(SCENE_ENV).ok().as_deref(),
        );
        Rc::new(RefCell::new(Self {
            path: demo.then_some(path).flatten(),
            profile,
            page: page_name(page),
            marked: false,
        }))
    }

    pub(super) fn mark_painted(&mut self) -> io::Result<()> {
        if self.marked {
            return Ok(());
        }
        let Some(path) = self.path.as_deref() else {
            return Ok(());
        };
        let body = format!(
            "TUI_CAPTURE_MARKER event=demo_data_ready mode=demo\n\
             TUI_CAPTURE_MARKER event=frame_ready page={}\n{}",
            self.page,
            self.profile.marker()
        );
        fs::write(PathBuf::from(path), body)?;
        self.marked = true;
        Ok(())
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

#[cfg(test)]
#[path = "../tests/headless/capture_receipt_tests.rs"]
mod tests;
