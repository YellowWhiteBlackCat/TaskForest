//! The TaskForest NSH host for character-cell terminals.

#![forbid(unsafe_code)]

#[cfg(all(not(debug_assertions), not(feature = "hardware-all")))]
compile_error!(
    "release builds require the default `hardware-all` feature; \
     vendor-specific TaskForest artifacts are not supported"
);

mod capture;
mod clipboard;
pub mod feature_coverage;
mod functional;
mod profile;
mod root;
mod transport;

pub use feature_coverage::feature_coverage_declaration;
pub use functional::functional_declaration;

use taskmanager_cli::{FrontendHandlers, FrontendHost, run};
use taskmanager_nsh_surface::snapshot::snapshot_text;

fn run_terminal(app_id: Option<String>, demo: bool) {
    match transport::run(app_id, demo) {
        Ok(0) => {}
        Ok(status) => std::process::exit(status),
        Err(error) => {
            eprintln!("taskforest-nt: {error}");
            std::process::exit(1);
        }
    }
}

/// Launch the NSH terminal, or let the shared CLI handle a neutral mode.
pub fn run_cli(binary_name: &'static str) {
    run(
        binary_name,
        FrontendHandlers {
            host: FrontendHost::Terminal,
            run_gui: run_terminal,
            snapshot_text: Some(snapshot_text),
        },
    );
}

#[cfg(test)]
#[path = "../tests/gui/terminal_tests.rs"]
mod tests;
