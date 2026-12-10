//! NSH frontend product for TaskForest (ADR-065).
//!
//! The GPUI host serves NSH: `nsh-platform-gpui` runs a GPUI Fast
//! application whose window renders this crate's Rust root component.
//! The root binds the shared snapshot summary collected through the
//! app-host seam; the shared CLI harness (`taskmanager-cli`, ADR-051)
//! owns argv parsing and the neutral modes.

#![forbid(unsafe_code)]

#[cfg(all(not(debug_assertions), not(feature = "hardware-all")))]
compile_error!(
    "release builds require the default `hardware-all` feature; \
     vendor-specific TaskForest artifacts are not supported"
);

mod bridge;
pub mod feature_coverage;
mod root;
mod theme_binding;

pub use bridge::{ListRow, PageKind, ProcRow, Session, SessionStatus, ViewModel};
pub use feature_coverage::feature_coverage_declaration;

use nsh_platform_gpui::{AppOptions, AppSource, Root, run_app, set_ui_sets};
use taskmanager_assets::embedded_fonts;
use taskmanager_assets::product::{NAME, NSH_APP_ID};
use taskmanager_cli::{FrontendHandlers, run};

fn run_gui(app_id: Option<String>, demo: bool) {
    root::set_demo(demo);
    set_ui_sets(vec![nsh_base::registry()]);
    let mut app_root = Root::of::<root::TaskForestRoot>()
        .tokens(theme_binding::tokens())
        .app_id(app_id.unwrap_or_else(|| NSH_APP_ID.to_owned()));
    for font in embedded_fonts() {
        app_root = app_root.font(font.into_owned());
    }
    let options = AppOptions {
        app_id: NSH_APP_ID.to_owned(),
        title: NAME.to_owned(),
        size: (1180, 780),
        ..AppOptions::default()
    };
    if run_app(AppSource::Rust(app_root), options) != std::process::ExitCode::SUCCESS {
        std::process::exit(1);
    }
}

/// Entry point helper for the `taskforest-n` product binary.
pub fn run_cli(binary_name: &'static str) {
    run(
        binary_name,
        FrontendHandlers {
            run_gui,
            snapshot_text: None,
            capture_window: None,
        },
    );
}
