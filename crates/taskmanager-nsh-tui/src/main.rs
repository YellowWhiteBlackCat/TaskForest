//! NSH terminal product entry. The shared CLI owns all argument handling.

#![forbid(unsafe_code)]

use taskmanager_nsh_tui::run_cli;

fn main() {
    run_cli("taskforest-nt");
}
