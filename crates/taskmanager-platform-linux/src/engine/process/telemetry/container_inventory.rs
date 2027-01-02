//! Read-only container/sandbox inventory fixture parsers (OPS-0916, Linux).
//!
//! This module is a pure seam over fixture strings: it never opens a filesystem
//! path, never contacts a Docker/Podman/Flatpak/Snap daemon or socket, never
//! spawns a command and never performs any container control action. Callers
//! hand in bounded fixture strings captured from read-only facts (runtime
//! container-list JSON, line-oriented Flatpak/Snap facts, or cgroup/proc-style
//! paths) plus explicit typed failure fixtures (daemon unreachable, permission
//! denied, runtime absent, unsupported). Every parser returns core inventory
//! types with typed malformed/missing/partial outcomes; malformed input is
//! never folded into an observed empty list.

// This vertical slice is mounted and exercised through tests; wiring it into
// runtime composition is a separate task, so non-test dead code is scoped here.
#![cfg_attr(not(test), allow(dead_code, unused_imports))]

mod json;
mod sandbox;

use taskforest_core::FailureKind;
use taskforest_core::core::container_inventory::{
    ContainerHostScope, ContainerInventoryEntry, ContainerInventoryIdentity,
    ContainerInventorySnapshot, ContainerSourceSnapshot, MAX_CONTAINER_ID_CHARS,
    MAX_CONTAINER_NAME_CHARS,
};
use taskforest_core::core::process::{ContainerRuntime, parse_cgroup_container_metadata};

pub use json::parse_container_list_json;
pub use sandbox::parse_sandbox_facts;

/// Hard byte ceiling accepted by any fixture parser.
pub const MAX_CONTAINER_FIXTURE_BYTES: usize = 1_048_576;
/// Hard ceiling on rows or lines parsed from one fixture string.
pub const MAX_CONTAINER_FIXTURE_ROWS: usize = 1_024;

/// Typed read-only failure a runtime probe can report in a fixture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContainerFixtureFailure {
    DaemonUnavailable,
    PermissionDenied,
    RuntimeAbsent,
    Unsupported,
}

/// Convert a typed fixture read failure into the core source snapshot.
#[must_use]
pub fn fixture_failure_source(
    runtime: ContainerRuntime,
    failure: ContainerFixtureFailure,
) -> ContainerSourceSnapshot {
    match failure {
        ContainerFixtureFailure::DaemonUnavailable => {
            ContainerSourceSnapshot::daemon_unavailable(runtime)
        }
        ContainerFixtureFailure::PermissionDenied => {
            ContainerSourceSnapshot::permission_denied(runtime)
        }
        ContainerFixtureFailure::RuntimeAbsent => ContainerSourceSnapshot::runtime_absent(runtime),
        ContainerFixtureFailure::Unsupported => ContainerSourceSnapshot::unsupported(runtime),
    }
}

/// Parse cgroup/`/proc`-style fixture lines for one runtime family.
///
/// Each line may be a raw cgroup path or a `hierarchy:controllers:path`
/// record from `/proc/<pid>/cgroup`. Lines belonging to another runtime or
/// plain host cgroups are ignored. A line carrying this runtime's container
/// marker but no usable identity is counted as malformed: a source with only
/// malformed lines is malformed, while a source with valid rows plus malformed
/// lines is partial (`ProviderFault`).
#[must_use]
pub fn parse_cgroup_path_fixture(
    runtime: ContainerRuntime,
    input: &str,
) -> ContainerSourceSnapshot {
    if input.len() > MAX_CONTAINER_FIXTURE_BYTES {
        return ContainerSourceSnapshot::malformed(runtime);
    }
    let markers = runtime_cgroup_markers(runtime);
    if markers.is_empty() {
        return ContainerSourceSnapshot::unsupported(runtime);
    }
    let mut entries = Vec::new();
    let mut malformed_lines = 0_usize;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        match parse_cgroup_container_metadata(trimmed) {
            Some(metadata) => {
                if metadata.runtime != runtime {
                    continue;
                }
                if entries.len() >= MAX_CONTAINER_FIXTURE_ROWS {
                    malformed_lines = malformed_lines.saturating_add(1);
                    continue;
                }
                let container_id = bound_text(&metadata.container_id, MAX_CONTAINER_ID_CHARS);
                if container_id.is_empty() {
                    malformed_lines = malformed_lines.saturating_add(1);
                    continue;
                }
                let mut identity = ContainerInventoryIdentity::new(
                    ContainerHostScope::local(),
                    runtime,
                    container_id,
                );
                if let Some(name) = metadata.name {
                    let name = bound_text(&name, MAX_CONTAINER_NAME_CHARS);
                    if !name.is_empty() {
                        identity = identity.with_name(name);
                    }
                }
                entries.push(ContainerInventoryEntry::new(identity));
            }
            None => {
                if markers.iter().any(|marker| trimmed.contains(marker)) {
                    malformed_lines = malformed_lines.saturating_add(1);
                }
            }
        }
    }
    finish_source(runtime, entries, malformed_lines)
}

/// Convenience helper combining parsed source snapshots into one bounded
/// inventory snapshot.
#[must_use]
pub fn inventory_snapshot_from_sources(
    observed_at_ms: u64,
    sources: Vec<ContainerSourceSnapshot>,
) -> ContainerInventorySnapshot {
    ContainerInventorySnapshot::from_sources(observed_at_ms, sources)
}

fn runtime_cgroup_markers(runtime: ContainerRuntime) -> &'static [&'static str] {
    match runtime {
        ContainerRuntime::Docker => &["docker-", "/docker/"],
        ContainerRuntime::Podman => &["libpod-", "/libpod/"],
        ContainerRuntime::Containerd => &["cri-containerd-", "containerd-"],
        ContainerRuntime::Crio => &["crio-"],
        ContainerRuntime::Flatpak => &["app-flatpak-"],
        ContainerRuntime::Snap => &["snap."],
        ContainerRuntime::Other => &[],
    }
}

pub(super) fn finish_source(
    runtime: ContainerRuntime,
    entries: Vec<ContainerInventoryEntry>,
    malformed_lines: usize,
) -> ContainerSourceSnapshot {
    if malformed_lines == 0 {
        ContainerSourceSnapshot::observed(runtime, entries)
    } else if entries.is_empty() {
        ContainerSourceSnapshot::malformed(runtime)
    } else {
        ContainerSourceSnapshot::partial(runtime, entries, FailureKind::ProviderFault)
    }
}

pub(super) fn bound_text(value: &str, max_chars: usize) -> String {
    value.trim().chars().take(max_chars).collect()
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_container_inventory_tests.rs"]
mod tests;
