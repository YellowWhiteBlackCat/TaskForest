//! Windows entry integration fixture seam (PLAT-0906 / ADR-069).
//!
//! This module is a pure fixture seam: it parses bounded registry-value and
//! hotkey-registration fixture text, computes reversible write/restore
//! operations, and verifies post-state from supplied fixture text. It never
//! touches the real registry, registers a hotkey, spawns a process, calls an
//! unsafe API, or reads a clock, and it compiles on every target including
//! Linux CI.
//!
//! Reason for the scoped dead-code exemption: the fixture seam is consumed by
//! the mounted behavior tests and by the later composition wiring slice; the
//! owning provider registry file is not edited by this vertical slice.

#![cfg_attr(not(test), allow(dead_code))]

mod hotkey_fixture;
mod registry_fixture;

#[cfg(test)]
#[path = "../../tests/headless/platform_windows_entry_integration.rs"]
mod tests;
