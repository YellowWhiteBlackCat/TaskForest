//! `taskforest-n` — the NSH frontend product binary (ADR-065).
//!
//! Thin by law: it hands this product's capability set to the shared CLI
//! harness (`taskmanager_cli::run`).

#![forbid(unsafe_code)]

use taskmanager_nsh::run_cli;

fn main() {
    run_cli("taskforest-n");
}
