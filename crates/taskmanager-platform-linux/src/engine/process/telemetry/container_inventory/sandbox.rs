//! Pure line-oriented Flatpak/Snap facts fixture parser.
//!
//! Each non-empty, non-comment line starts with the sandbox application id,
//! followed by whitespace-separated `key=value` tokens (`state`, `name`,
//! `app`, `app_name`, `restart_policy`, `restart_count`, `cpu_percent`,
//! `memory_usage_bytes`, `memory_limit_bytes`, `network_rx_bytes`,
//! `network_tx_bytes`, `block_read_bytes`, `block_write_bytes`). Omitted keys
//! stay typed missing; malformed tokens reject the line and mark the source
//! malformed/partial instead of fabricating values.

use taskforest_core::core::container_inventory::{
    ContainerField, ContainerHostScope, ContainerInventoryEntry, ContainerInventoryIdentity,
    ContainerOwningApp, ContainerResourceFacts, ContainerRestartPolicy, ContainerRunState,
    ContainerSourceSnapshot, MAX_CONTAINER_APP_CHARS, MAX_CONTAINER_ID_CHARS,
    MAX_CONTAINER_NAME_CHARS,
};
use taskforest_core::core::process::ContainerRuntime;

use super::{MAX_CONTAINER_FIXTURE_BYTES, MAX_CONTAINER_FIXTURE_ROWS, bound_text, finish_source};

/// Parse Flatpak/Snap installed-or-running facts from a line fixture.
///
/// An empty or comment-only fixture is an observed empty list. Malformed lines
/// yield a malformed source when no valid row exists, or a partial source
/// (`ProviderFault`) when valid rows coexist with malformed lines.
#[must_use]
pub fn parse_sandbox_facts(runtime: ContainerRuntime, input: &str) -> ContainerSourceSnapshot {
    if !matches!(runtime, ContainerRuntime::Flatpak | ContainerRuntime::Snap) {
        return ContainerSourceSnapshot::unsupported(runtime);
    }
    if input.len() > MAX_CONTAINER_FIXTURE_BYTES {
        return ContainerSourceSnapshot::malformed(runtime);
    }
    let mut entries = Vec::new();
    let mut malformed_lines = 0_usize;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if entries.len() >= MAX_CONTAINER_FIXTURE_ROWS {
            malformed_lines = malformed_lines.saturating_add(1);
            continue;
        }
        match parse_sandbox_line(runtime, trimmed) {
            Some(entry) => entries.push(entry),
            None => malformed_lines = malformed_lines.saturating_add(1),
        }
    }
    finish_source(runtime, entries, malformed_lines)
}

fn parse_sandbox_line(runtime: ContainerRuntime, line: &str) -> Option<ContainerInventoryEntry> {
    let mut tokens = line.split_whitespace();
    let raw_id = tokens.next()?;
    if raw_id.contains('=') {
        return None;
    }
    let id = bound_text(raw_id, MAX_CONTAINER_ID_CHARS);
    if id.is_empty() {
        return None;
    }
    let mut state = ContainerField::Missing;
    let mut name: Option<String> = None;
    let mut app_id: Option<String> = None;
    let mut app_name: Option<String> = None;
    let mut restart_policy = ContainerField::Missing;
    let mut facts = ContainerResourceFacts::default();
    for token in tokens {
        let (key, value) = token.split_once('=')?;
        if value.is_empty() {
            return None;
        }
        match key {
            "state" => {
                let parsed = ContainerRunState::from_code(value)?;
                state = ContainerField::observed(parsed);
            }
            "name" => {
                let bounded = bound_text(value, MAX_CONTAINER_NAME_CHARS);
                if bounded.is_empty() {
                    return None;
                }
                name = Some(bounded);
            }
            "app" => {
                let bounded = bound_text(value, MAX_CONTAINER_APP_CHARS);
                if bounded.is_empty() {
                    return None;
                }
                app_id = Some(bounded);
            }
            "app_name" => {
                let bounded = bound_text(value, MAX_CONTAINER_APP_CHARS);
                if !bounded.is_empty() {
                    app_name = Some(bounded);
                }
            }
            "restart_policy" => {
                let parsed = ContainerRestartPolicy::from_code(value)?;
                restart_policy = ContainerField::observed(parsed);
            }
            "restart_count" => {
                facts.restart_count = ContainerField::observed(value.parse::<u64>().ok()?);
            }
            "cpu_percent" => {
                let parsed = value.parse::<f32>().ok()?;
                if !parsed.is_finite() || parsed < 0.0 {
                    return None;
                }
                facts.cpu_percent = ContainerField::observed(parsed);
            }
            "memory_usage_bytes" => {
                facts.memory_usage_bytes = ContainerField::observed(value.parse::<u64>().ok()?);
            }
            "memory_limit_bytes" => {
                facts.memory_limit_bytes = ContainerField::observed(value.parse::<u64>().ok()?);
            }
            "network_rx_bytes" => {
                facts.network_rx_bytes = ContainerField::observed(value.parse::<u64>().ok()?);
            }
            "network_tx_bytes" => {
                facts.network_tx_bytes = ContainerField::observed(value.parse::<u64>().ok()?);
            }
            "block_read_bytes" => {
                facts.block_read_bytes = ContainerField::observed(value.parse::<u64>().ok()?);
            }
            "block_write_bytes" => {
                facts.block_write_bytes = ContainerField::observed(value.parse::<u64>().ok()?);
            }
            _ => {}
        }
    }
    let mut identity =
        ContainerInventoryIdentity::new(ContainerHostScope::local(), runtime, id.clone());
    if let Some(name) = &name {
        identity = identity.with_name(name.clone());
    }
    let owning_app = match app_id {
        Some(app) => ContainerField::observed(ContainerOwningApp {
            id: app,
            name: app_name.or_else(|| name.clone()),
        }),
        None => ContainerField::observed(ContainerOwningApp {
            id,
            name: name.clone(),
        }),
    };
    let mut entry = ContainerInventoryEntry::new(identity);
    entry.state = state;
    entry.restart_policy = restart_policy;
    entry.owning_app = owning_app;
    entry.facts = facts;
    Some(entry)
}
