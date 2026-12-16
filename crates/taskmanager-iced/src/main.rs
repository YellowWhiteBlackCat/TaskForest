//! `taskforest-i` — the iced desktop product binary (ADR-051).
//!
//! Thin by law: it hands this product's capability set to the shared CLI
//! harness (`taskmanager_cli::run`). The iced product has no `--snapshot`
//! capability (TUI's); on Windows its `--capture-window` helper captures only
//! the exact marker-identified `taskforest-i` window with Windows.Graphics.Capture.

#![forbid(unsafe_code)]
// The GUI product must not allocate a console when launched from the Start
// Menu: a console-subsystem PE makes Windows open a terminal window beside
// the app window. Piped/redirected stdout still works; only interactive
// terminal echo is given up.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use taskmanager_cli::run::CaptureHandler;
use taskmanager_cli::{FrontendHandlers, FrontendHost, run};

#[cfg(target_os = "windows")]
#[path = "capture_windows.rs"]
mod capture_windows;

/// Launch the iced frontend. The desktop `app_id` is accepted and ignored so
/// the CLI surface stays uniform across products (the iced window identity
/// comes from the crate's own composition edge).
fn run_gui(app_id: Option<String>, demo: bool) {
    // The iced product's `run` shares its name with the CLI harness `run`
    // imported above; the block-scoped import shadows it for this function only.
    use taskmanager_iced::run;

    let _ = app_id;
    if let Err(error) = run(demo) {
        eprintln!("taskforest-i: {error}");
        std::process::exit(1);
    }
}

#[cfg(target_os = "windows")]
fn capture_window(out: &std::path::Path) -> Result<(), String> {
    capture_windows::run(out)
}

#[cfg(target_os = "windows")]
fn capture_window_handler() -> Option<CaptureHandler> {
    Some(capture_window)
}

#[cfg(not(target_os = "windows"))]
fn capture_window_handler() -> Option<CaptureHandler> {
    None
}

fn main() {
    run(
        "taskforest-i",
        FrontendHandlers {
            host: FrontendHost::Desktop,
            run_gui,
            snapshot_text: None,
            capture_window: capture_window_handler(),
        },
    );
}
