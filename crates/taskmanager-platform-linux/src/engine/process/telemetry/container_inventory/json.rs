//! Pure Docker/Podman container-list JSON fixture parser.
//!
//! Accepts either one JSON array of container objects or JSON Lines (one
//! Docker `docker ps --format '{{json .}}'`-style object per line). Field
//! names tolerate the common Docker/Podman spellings; omitted or `null`
//! scalar fields stay typed missing and are never invented as zero.

use serde_json::{Map, Value};

use taskforest_core::core::container_inventory::{
    ContainerField, ContainerHostScope, ContainerInventoryEntry, ContainerInventoryIdentity,
    ContainerOwningApp, ContainerResourceFacts, ContainerRestartPolicy, ContainerRunState,
    ContainerSourceSnapshot, MAX_CONTAINER_APP_CHARS, MAX_CONTAINER_ID_CHARS,
    MAX_CONTAINER_NAME_CHARS,
};
use taskforest_core::core::process::ContainerRuntime;

use super::{MAX_CONTAINER_FIXTURE_BYTES, MAX_CONTAINER_FIXTURE_ROWS, bound_text, finish_source};

/// Parse a read-only container-list JSON fixture into one typed source.
///
/// An empty or whitespace-only payload is malformed (a reachable runtime that
/// returns nothing cannot be treated as an observed empty list). A valid empty
/// JSON array is an observed empty list; malformed JSON or a non-array,
/// non-JSONL shape is a typed malformed source instead.
#[must_use]
pub fn parse_container_list_json(
    runtime: ContainerRuntime,
    input: &str,
) -> ContainerSourceSnapshot {
    if input.len() > MAX_CONTAINER_FIXTURE_BYTES {
        return ContainerSourceSnapshot::malformed(runtime);
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return ContainerSourceSnapshot::malformed(runtime);
    }
    let mut entries = Vec::new();
    let mut malformed_rows = 0_usize;

    if trimmed.starts_with('[') {
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            return ContainerSourceSnapshot::malformed(runtime);
        };
        let Some(items) = value.as_array() else {
            return ContainerSourceSnapshot::malformed(runtime);
        };
        for item in items {
            if entries.len() >= MAX_CONTAINER_FIXTURE_ROWS {
                malformed_rows = malformed_rows.saturating_add(1);
                continue;
            }
            match parse_container_entry(runtime, item) {
                Some(entry) => entries.push(entry),
                None => malformed_rows = malformed_rows.saturating_add(1),
            }
        }
    } else {
        for line in trimmed.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if entries.len() >= MAX_CONTAINER_FIXTURE_ROWS {
                malformed_rows = malformed_rows.saturating_add(1);
                continue;
            }
            let parsed = serde_json::from_str::<Value>(line)
                .ok()
                .and_then(|value| parse_container_entry(runtime, &value));
            match parsed {
                Some(entry) => entries.push(entry),
                None => malformed_rows = malformed_rows.saturating_add(1),
            }
        }
    }

    finish_source(runtime, entries, malformed_rows)
}

fn parse_container_entry(
    runtime: ContainerRuntime,
    value: &Value,
) -> Option<ContainerInventoryEntry> {
    let object = value.as_object()?;
    let raw_id = string_field(object, &["id", "Id", "ID", "container_id"])?;
    let container_id = bound_text(&raw_id, MAX_CONTAINER_ID_CHARS);
    if container_id.is_empty() {
        return None;
    }
    let name = name_field(object)
        .map(|raw| bound_text(raw.trim_start_matches('/'), MAX_CONTAINER_NAME_CHARS));
    let mut identity =
        ContainerInventoryIdentity::new(ContainerHostScope::local(), runtime, container_id);
    if let Some(name) = name
        && !name.is_empty()
    {
        identity = identity.with_name(name);
    }
    let mut entry = ContainerInventoryEntry::new(identity);
    entry.state = parse_state_field(object)?;
    entry.restart_policy = parse_restart_policy_field(object)?;
    entry.owning_app = parse_owning_app_field(object);
    entry.facts = ContainerResourceFacts {
        cpu_percent: parse_percent_field(object, &["cpu_percent", "CpuPercent", "CPUPercent"])?,
        memory_usage_bytes: parse_u64_field(object, &["memory_usage_bytes", "MemoryUsageBytes"])?,
        memory_limit_bytes: parse_u64_field(object, &["memory_limit_bytes", "MemoryLimitBytes"])?,
        network_rx_bytes: parse_u64_field(object, &["network_rx_bytes", "NetworkRxBytes"])?,
        network_tx_bytes: parse_u64_field(object, &["network_tx_bytes", "NetworkTxBytes"])?,
        block_read_bytes: parse_u64_field(object, &["block_read_bytes", "BlockReadBytes"])?,
        block_write_bytes: parse_u64_field(object, &["block_write_bytes", "BlockWriteBytes"])?,
        restart_count: parse_u64_field(object, &["restart_count", "RestartCount"])?,
    };
    Some(entry)
}

fn lookup<'a>(object: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    keys.iter()
        .filter_map(|key| object.get(*key))
        .find(|value| !value.is_null())
}

fn string_field(object: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    let value = lookup(object, keys)?;
    match value {
        Value::String(text) => {
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_owned())
        }
        _ => None,
    }
}

fn name_field(object: &Map<String, Value>) -> Option<String> {
    let value = lookup(object, &["name", "Name", "names", "Names"])?;
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Array(items) => items
            .iter()
            .find_map(|item| item.as_str().map(str::to_owned)),
        _ => None,
    }
}

fn parse_state_field(object: &Map<String, Value>) -> Option<ContainerField<ContainerRunState>> {
    let Some(value) = lookup(object, &["state", "State", "status", "Status"]) else {
        return Some(ContainerField::Missing);
    };
    match value {
        Value::String(text) => match ContainerRunState::from_code(text) {
            Some(state) => Some(ContainerField::observed(state)),
            None => Some(ContainerField::Missing),
        },
        _ => None,
    }
}

fn parse_restart_policy_field(
    object: &Map<String, Value>,
) -> Option<ContainerField<ContainerRestartPolicy>> {
    let value = lookup(object, &["restart_policy", "RestartPolicy"]).or_else(|| {
        object
            .get("HostConfig")
            .and_then(Value::as_object)
            .and_then(|host| host.get("RestartPolicy"))
            .filter(|value| !value.is_null())
    });
    let Some(value) = value else {
        return Some(ContainerField::Missing);
    };
    match value {
        Value::String(text) => match ContainerRestartPolicy::from_code(text) {
            Some(policy) => Some(ContainerField::observed(policy)),
            None => Some(ContainerField::Missing),
        },
        Value::Object(policy) => {
            let name = policy
                .get("Name")
                .and_then(Value::as_str)
                .or_else(|| policy.get("name").and_then(Value::as_str));
            let Some(name) = name else {
                return Some(ContainerField::Missing);
            };
            let retries = policy
                .get("MaximumRetryCount")
                .or_else(|| policy.get("maximum_retry_count"))
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .filter(|value| *value > 0);
            let parsed = if name.eq_ignore_ascii_case("on-failure") {
                ContainerRestartPolicy::OnFailure {
                    max_retries: retries,
                }
            } else {
                match ContainerRestartPolicy::from_code(name) {
                    Some(policy) => policy,
                    None => return Some(ContainerField::Missing),
                }
            };
            Some(ContainerField::observed(parsed))
        }
        _ => None,
    }
}

fn parse_owning_app_field(object: &Map<String, Value>) -> ContainerField<ContainerOwningApp> {
    if let Some(value) = lookup(object, &["owning_app", "app", "App", "owner", "Owner"]) {
        match value {
            Value::String(text) => {
                let id = bound_text(text, MAX_CONTAINER_APP_CHARS);
                if !id.is_empty() {
                    return ContainerField::observed(ContainerOwningApp { id, name: None });
                }
            }
            Value::Object(app) => {
                if let Some(app) = parse_owning_app_object(app) {
                    return ContainerField::observed(app);
                }
            }
            _ => {}
        }
    }
    if let Some(labels) = object.get("Labels").and_then(Value::as_object) {
        for key in [
            "app",
            "com.docker.compose.project",
            "com.docker.compose.service",
        ] {
            if let Some(Value::String(text)) = labels.get(key) {
                let id = bound_text(text, MAX_CONTAINER_APP_CHARS);
                if !id.is_empty() {
                    let name = labels
                        .get("com.docker.compose.service")
                        .and_then(Value::as_str)
                        .map(|value| bound_text(value, MAX_CONTAINER_APP_CHARS))
                        .filter(|value| !value.is_empty());
                    return ContainerField::observed(ContainerOwningApp { id, name });
                }
            }
        }
    }
    ContainerField::Missing
}

fn parse_owning_app_object(app: &Map<String, Value>) -> Option<ContainerOwningApp> {
    let raw_id = app
        .get("id")
        .or_else(|| app.get("Id"))
        .and_then(Value::as_str)?;
    let id = bound_text(raw_id, MAX_CONTAINER_APP_CHARS);
    if id.is_empty() {
        return None;
    }
    let name = app
        .get("name")
        .or_else(|| app.get("Name"))
        .and_then(Value::as_str)
        .map(|value| bound_text(value, MAX_CONTAINER_APP_CHARS))
        .filter(|value| !value.is_empty());
    Some(ContainerOwningApp { id, name })
}

fn parse_u64_field(object: &Map<String, Value>, keys: &[&str]) -> Option<ContainerField<u64>> {
    let Some(value) = lookup(object, keys) else {
        return Some(ContainerField::Missing);
    };
    value.as_u64().map(ContainerField::observed)
}

fn parse_percent_field(object: &Map<String, Value>, keys: &[&str]) -> Option<ContainerField<f32>> {
    let Some(value) = lookup(object, keys) else {
        return Some(ContainerField::Missing);
    };
    let number = value.as_f64()?;
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    let percent = number as f32;
    percent
        .is_finite()
        .then(|| ContainerField::observed(percent))
}
