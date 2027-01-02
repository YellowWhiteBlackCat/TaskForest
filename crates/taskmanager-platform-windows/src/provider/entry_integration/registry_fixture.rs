//! Pure registry-value fixture parser, reversible write/restore planner, and
//! post-state verifier for the Task Manager entry replacement (ADR-069).
//!
//! Fixture format (one value per line):
//! `HIVE\Key\Path|ValueName|ValueData`. Blank lines and lines starting with
//! `#` or `;` are ignored. No real registry I/O is performed.

use taskforest_core::core::system_entry::{
    MAX_TASK_MANAGER_KEY_CHARS, MAX_TASK_MANAGER_VALUE_DATA_CHARS,
    MAX_TASK_MANAGER_VALUE_NAME_CHARS, RegistryHive, RegistryValueState, TaskManagerEntryLocation,
};

/// Maximum fixture lines accepted before malformed rejection.
pub const MAX_REGISTRY_FIXTURE_LINES: usize = 1024;
/// Maximum characters accepted on one fixture line.
pub const MAX_REGISTRY_FIXTURE_LINE_CHARS: usize = 4096;
/// Maximum registry entries retained in one fixture snapshot.
pub const MAX_REGISTRY_FIXTURE_ENTRIES: usize = 512;

/// Fixture input read outcome. Permission denial and missing keys are typed
/// outcomes, never folded into an empty fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryFixtureRead {
    FixtureText(String),
    PermissionDenied,
    MissingKey,
}

/// Typed malformed-line issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryFixtureLineIssue {
    MissingFields,
    UnknownHive,
    EmptyKeyPath,
    EmptyValueName,
    WhitespacePadding,
    ControlCharacter,
    Wildcard,
    TooLong,
    ValueTooLong,
}

/// Typed registry fixture error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryFixtureError {
    PermissionDenied,
    MissingKey {
        key_path: Option<String>,
    },
    MalformedLine {
        line: usize,
        issue: RegistryFixtureLineIssue,
    },
    DuplicateValue {
        line: usize,
        location: TaskManagerEntryLocation,
    },
    TooManyEntries {
        count: usize,
        max: usize,
    },
    LineTooLong {
        line: usize,
        chars: usize,
        max: usize,
    },
    StateChanged {
        expected: RegistryValueState,
        actual: RegistryValueState,
    },
    PostStateMismatch {
        expected: RegistryValueState,
        actual: RegistryValueState,
    },
}

/// One parsed registry value entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryFixtureEntry {
    pub location: TaskManagerEntryLocation,
    pub data: String,
}

/// Parsed, deterministically ordered registry fixture snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegistryFixtureSnapshot {
    entries: Vec<RegistryFixtureEntry>,
}

fn same_location(left: &TaskManagerEntryLocation, right: &TaskManagerEntryLocation) -> bool {
    left.hive == right.hive
        && left.key_path.eq_ignore_ascii_case(&right.key_path)
        && left.value_name.eq_ignore_ascii_case(&right.value_name)
}

fn same_key(location: &TaskManagerEntryLocation, hive: RegistryHive, key_path: &str) -> bool {
    location.hive == hive && location.key_path.eq_ignore_ascii_case(key_path)
}

fn sort_entries(entries: &mut [RegistryFixtureEntry]) {
    entries.sort_by(|left, right| {
        left.location
            .hive
            .stable_token()
            .cmp(right.location.hive.stable_token())
            .then_with(|| {
                left.location
                    .key_path
                    .to_ascii_lowercase()
                    .cmp(&right.location.key_path.to_ascii_lowercase())
            })
            .then_with(|| {
                left.location
                    .value_name
                    .to_ascii_lowercase()
                    .cmp(&right.location.value_name.to_ascii_lowercase())
            })
    });
}

impl RegistryFixtureSnapshot {
    /// Parsed entries in deterministic order.
    #[must_use]
    pub fn entries(&self) -> &[RegistryFixtureEntry] {
        &self.entries
    }

    /// Current value at one location; absence is explicit `Absent`.
    #[must_use]
    pub fn get(&self, location: &TaskManagerEntryLocation) -> RegistryValueState {
        match self
            .entries
            .iter()
            .find(|entry| same_location(&entry.location, location))
        {
            Some(entry) => RegistryValueState::Present {
                data: entry.data.clone(),
            },
            None => RegistryValueState::Absent,
        }
    }

    /// Whether any value exists under one key path.
    #[must_use]
    pub fn contains_key(&self, hive: RegistryHive, key_path: &str) -> bool {
        self.entries
            .iter()
            .any(|entry| same_key(&entry.location, hive, key_path))
    }

    /// Require the key path to exist, returning typed `MissingKey` otherwise.
    pub fn require_key(
        &self,
        hive: RegistryHive,
        key_path: &str,
    ) -> Result<(), RegistryFixtureError> {
        if self.contains_key(hive, key_path) {
            Ok(())
        } else {
            Err(RegistryFixtureError::MissingKey {
                key_path: Some(key_path.to_owned()),
            })
        }
    }

    /// Render canonical fixture text for round-trip verification.
    #[must_use]
    pub fn render(&self) -> String {
        let mut output = String::new();
        for entry in &self.entries {
            output.push_str(entry.location.hive.windows_prefix());
            output.push('\\');
            output.push_str(&entry.location.key_path);
            output.push('|');
            output.push_str(&entry.location.value_name);
            output.push('|');
            output.push_str(&entry.data);
            output.push('\n');
        }
        output
    }
}

fn parse_hive(token: &str) -> Option<RegistryHive> {
    match token.trim().to_ascii_uppercase().as_str() {
        "HKCU" | "HKEY_CURRENT_USER" => Some(RegistryHive::CurrentUser),
        "HKLM" | "HKEY_LOCAL_MACHINE" => Some(RegistryHive::LocalMachine),
        _ => None,
    }
}

fn parse_fixture_line(
    line_number: usize,
    raw: &str,
) -> Result<Option<RegistryFixtureEntry>, RegistryFixtureError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
        return Ok(None);
    }
    if trimmed.chars().any(char::is_control) {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::ControlCharacter,
        });
    }
    let mut parts = trimmed.splitn(3, '|');
    let key_part = parts.next().unwrap_or("");
    let value_part = parts.next();
    let data_part = parts.next();
    let (Some(value_name), Some(data)) = (value_part, data_part) else {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::MissingFields,
        });
    };
    let Some((hive_token, key_path)) = key_part.split_once('\\') else {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::MissingFields,
        });
    };
    let Some(hive) = parse_hive(hive_token) else {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::UnknownHive,
        });
    };
    if key_path.is_empty() {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::EmptyKeyPath,
        });
    }
    if key_path.trim() != key_path || value_name.trim() != value_name {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::WhitespacePadding,
        });
    }
    if key_path.chars().any(char::is_control) || value_name.chars().any(char::is_control) {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::ControlCharacter,
        });
    }
    if value_name.is_empty() {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::EmptyValueName,
        });
    }
    if key_path.contains('*')
        || key_path.contains('?')
        || value_name.contains('*')
        || value_name.contains('?')
    {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::Wildcard,
        });
    }
    if key_path.chars().count() > MAX_TASK_MANAGER_KEY_CHARS
        || value_name.chars().count() > MAX_TASK_MANAGER_VALUE_NAME_CHARS
    {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::TooLong,
        });
    }
    if data.chars().any(char::is_control) {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::ControlCharacter,
        });
    }
    if data.chars().count() > MAX_TASK_MANAGER_VALUE_DATA_CHARS {
        return Err(RegistryFixtureError::MalformedLine {
            line: line_number,
            issue: RegistryFixtureLineIssue::ValueTooLong,
        });
    }
    Ok(Some(RegistryFixtureEntry {
        location: TaskManagerEntryLocation::new(hive, key_path, value_name),
        data: data.to_owned(),
    }))
}

/// Parse fixture text into a deterministic snapshot.
pub fn parse_registry_fixture_text(
    text: &str,
) -> Result<RegistryFixtureSnapshot, RegistryFixtureError> {
    let mut entries: Vec<RegistryFixtureEntry> = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        let chars = raw.chars().count();
        if chars > MAX_REGISTRY_FIXTURE_LINE_CHARS {
            return Err(RegistryFixtureError::LineTooLong {
                line: line_number,
                chars,
                max: MAX_REGISTRY_FIXTURE_LINE_CHARS,
            });
        }
        if let Some(entry) = parse_fixture_line(line_number, raw)? {
            if entries
                .iter()
                .any(|existing| same_location(&existing.location, &entry.location))
            {
                return Err(RegistryFixtureError::DuplicateValue {
                    line: line_number,
                    location: entry.location,
                });
            }
            if entries.len() >= MAX_REGISTRY_FIXTURE_ENTRIES {
                return Err(RegistryFixtureError::TooManyEntries {
                    count: entries.len() + 1,
                    max: MAX_REGISTRY_FIXTURE_ENTRIES,
                });
            }
            entries.push(entry);
        }
    }
    if text.lines().count() > MAX_REGISTRY_FIXTURE_LINES {
        return Err(RegistryFixtureError::TooManyEntries {
            count: text.lines().count(),
            max: MAX_REGISTRY_FIXTURE_LINES,
        });
    }
    sort_entries(&mut entries);
    Ok(RegistryFixtureSnapshot { entries })
}

/// Parse fixture input, preserving typed permission-denied and missing-key
/// outcomes.
pub fn parse_registry_fixture(
    read: &RegistryFixtureRead,
) -> Result<RegistryFixtureSnapshot, RegistryFixtureError> {
    match read {
        RegistryFixtureRead::FixtureText(text) => parse_registry_fixture_text(text),
        RegistryFixtureRead::PermissionDenied => Err(RegistryFixtureError::PermissionDenied),
        RegistryFixtureRead::MissingKey => Err(RegistryFixtureError::MissingKey { key_path: None }),
    }
}

/// One reversible registry fixture operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryFixtureOperation {
    SetValue {
        location: TaskManagerEntryLocation,
        data: String,
    },
    DeleteValue {
        location: TaskManagerEntryLocation,
    },
}

/// Reversible write/restore plan computed against a fixture snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryFixtureWritePlan {
    pub location: TaskManagerEntryLocation,
    pub prior_value: RegistryValueState,
    pub new_value: RegistryValueState,
    pub operations: Vec<RegistryFixtureOperation>,
    pub rollback_operations: Vec<RegistryFixtureOperation>,
    pub expected_post_state: RegistryValueState,
    pub key_present_before: bool,
}

/// Compute the write and inverse operations for one registry value update.
#[must_use]
pub fn plan_registry_value_write(
    fixture: &RegistryFixtureSnapshot,
    location: &TaskManagerEntryLocation,
    new_value: RegistryValueState,
) -> RegistryFixtureWritePlan {
    let prior_value = fixture.get(location);
    let operations = match &new_value {
        RegistryValueState::Present { data } => vec![RegistryFixtureOperation::SetValue {
            location: location.clone(),
            data: data.clone(),
        }],
        RegistryValueState::Absent if prior_value.is_absent() => Vec::new(),
        RegistryValueState::Absent => vec![RegistryFixtureOperation::DeleteValue {
            location: location.clone(),
        }],
    };
    let rollback_operations = match &prior_value {
        RegistryValueState::Present { data } => vec![RegistryFixtureOperation::SetValue {
            location: location.clone(),
            data: data.clone(),
        }],
        RegistryValueState::Absent if new_value.is_absent() => Vec::new(),
        RegistryValueState::Absent => vec![RegistryFixtureOperation::DeleteValue {
            location: location.clone(),
        }],
    };
    RegistryFixtureWritePlan {
        location: location.clone(),
        prior_value,
        expected_post_state: new_value.clone(),
        new_value,
        operations,
        rollback_operations,
        key_present_before: fixture.contains_key(location.hive, &location.key_path),
    }
}

/// Parse fixture input and compute a reversible write plan, propagating typed
/// malformed/permission-denied/missing-key outcomes.
pub fn plan_registry_write_from_fixture(
    read: &RegistryFixtureRead,
    location: &TaskManagerEntryLocation,
    new_value: RegistryValueState,
) -> Result<RegistryFixtureWritePlan, RegistryFixtureError> {
    let snapshot = parse_registry_fixture(read)?;
    Ok(plan_registry_value_write(&snapshot, location, new_value))
}

/// Apply fixture operations in memory to compute the post-state fixture.
/// This is a pure fixture transform, not a registry write.
#[must_use]
pub fn apply_registry_fixture_operations(
    snapshot: &RegistryFixtureSnapshot,
    operations: &[RegistryFixtureOperation],
) -> RegistryFixtureSnapshot {
    let mut entries = snapshot.entries.clone();
    for operation in operations {
        match operation {
            RegistryFixtureOperation::SetValue { location, data } => {
                if let Some(existing) = entries
                    .iter_mut()
                    .find(|entry| same_location(&entry.location, location))
                {
                    existing.data = data.clone();
                } else {
                    entries.push(RegistryFixtureEntry {
                        location: location.clone(),
                        data: data.clone(),
                    });
                }
            }
            RegistryFixtureOperation::DeleteValue { location } => {
                entries.retain(|entry| !same_location(&entry.location, location));
            }
        }
    }
    sort_entries(&mut entries);
    RegistryFixtureSnapshot { entries }
}

/// Verify the observed fixture post-state at one location against the
/// expected value, returning typed mismatch or read errors.
pub fn verify_registry_fixture_post_state(
    read: &RegistryFixtureRead,
    location: &TaskManagerEntryLocation,
    expected: &RegistryValueState,
) -> Result<RegistryValueState, RegistryFixtureError> {
    let snapshot = parse_registry_fixture(read)?;
    let actual = snapshot.get(location);
    if &actual == expected {
        Ok(actual)
    } else {
        Err(RegistryFixtureError::PostStateMismatch {
            expected: expected.clone(),
            actual,
        })
    }
}

/// Compute a restore plan from the fixture observed after the write. The
/// current value must still equal the write plan's new value; otherwise
/// `StateChanged` fails closed.
pub fn plan_registry_restore(
    fixture_after_write: &RegistryFixtureSnapshot,
    original: &RegistryFixtureWritePlan,
) -> Result<RegistryFixtureWritePlan, RegistryFixtureError> {
    let actual = fixture_after_write.get(&original.location);
    if actual != original.new_value {
        return Err(RegistryFixtureError::StateChanged {
            expected: original.new_value.clone(),
            actual,
        });
    }
    Ok(RegistryFixtureWritePlan {
        location: original.location.clone(),
        prior_value: original.new_value.clone(),
        new_value: original.prior_value.clone(),
        operations: original.rollback_operations.clone(),
        rollback_operations: original.operations.clone(),
        expected_post_state: original.prior_value.clone(),
        key_present_before: fixture_after_write
            .contains_key(original.location.hive, &original.location.key_path),
    })
}

/// Parse fixture input observed after the write and compute the restore plan.
pub fn plan_registry_restore_from_fixture(
    read_after_write: &RegistryFixtureRead,
    original: &RegistryFixtureWritePlan,
) -> Result<RegistryFixtureWritePlan, RegistryFixtureError> {
    let snapshot = parse_registry_fixture(read_after_write)?;
    plan_registry_restore(&snapshot, original)
}
