//! Per-process custom category labels, highlight badges, and alias tags.
//!
//! The persisted configuration carries the exact live identity (`pid` plus
//! provider start token) as plain integers so invalid or hand-edited records
//! never break configuration decoding. Resolution requires an exact live key
//! match against the shared projection: an entry without a valid live key,
//! or with empty text after trimming, cannot appear as a fabricated label.
//! Every mutation is bounded and last-write-wins per identity so config
//! growth stays finite.

use serde::{Deserialize, Serialize};

use super::{ProcessItem, ProcessLiveKey};

/// Maximum custom label entries retained in one configuration.
pub const MAX_PROCESS_CUSTOM_LABELS: usize = 128;
/// Maximum alias tag length in Unicode scalar values.
pub const MAX_PROCESS_LABEL_ALIAS_CHARS: usize = 48;
/// Maximum category label length in Unicode scalar values.
pub const MAX_PROCESS_LABEL_CATEGORY_CHARS: usize = 32;

/// One persisted custom label assignment for a live process identity.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessCustomLabelConfig {
    /// Process id at assignment time (validated with `start_token`).
    pub pid: u32,
    /// Provider-issued start token for the exact process instance.
    pub start_token: u64,
    /// User-defined alias tag replacing the displayed process name.
    pub alias: String,
    /// User-defined category label shown as a badge.
    pub category: String,
    /// Whether the category badge receives highlight emphasis.
    pub highlight: bool,
}

impl ProcessCustomLabelConfig {
    /// Exact live identity, or `None` when the persisted key is invalid.
    #[must_use]
    pub const fn target(&self) -> Option<ProcessLiveKey> {
        ProcessLiveKey::new(self.pid, self.start_token)
    }
}

/// Resolved runtime label over the shared process projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessCustomLabel {
    /// Alias tag, when one was configured.
    pub alias: Option<String>,
    /// Category label, when one was configured.
    pub category: Option<String>,
    /// Whether the category badge is highlighted.
    pub highlight: bool,
}

/// Validation failure for a custom label write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessCustomLabelError {
    /// The persisted identity did not carry a non-zero pid and start token.
    MissingIdentity,
    /// Both alias and category were empty after trimming.
    Empty,
}

impl ProcessCustomLabelError {
    /// Stable machine token for diagnostics and tests.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::MissingIdentity => "missing_identity",
            Self::Empty => "empty",
        }
    }

    /// Locale catalog key for the typed validation copy.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::MissingIdentity => "proc.custom_label_identity_unavailable",
            Self::Empty => "proc.custom_label_empty",
        }
    }
}

/// Trim, collapse whitespace, and bound one custom-label text field.
#[must_use]
pub fn sanitize_process_label_text(value: &str, max_chars: usize) -> String {
    let collapsed = value.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(max_chars).collect::<String>()
}

/// Validate and normalize one persisted custom-label assignment.
pub fn sanitize_process_custom_label(
    config: &ProcessCustomLabelConfig,
) -> Result<ProcessCustomLabelConfig, ProcessCustomLabelError> {
    config
        .target()
        .ok_or(ProcessCustomLabelError::MissingIdentity)?;
    let alias = sanitize_process_label_text(&config.alias, MAX_PROCESS_LABEL_ALIAS_CHARS);
    let category = sanitize_process_label_text(&config.category, MAX_PROCESS_LABEL_CATEGORY_CHARS);
    if alias.is_empty() && category.is_empty() {
        return Err(ProcessCustomLabelError::Empty);
    }
    Ok(ProcessCustomLabelConfig {
        pid: config.pid,
        start_token: config.start_token,
        alias,
        category,
        highlight: config.highlight,
    })
}

/// Insert or replace one label, retaining the newest bounded assignments.
pub fn set_process_custom_label(
    labels: &mut Vec<ProcessCustomLabelConfig>,
    config: &ProcessCustomLabelConfig,
) -> Result<ProcessCustomLabelConfig, ProcessCustomLabelError> {
    let normalized = sanitize_process_custom_label(config)?;
    let target = normalized.target();
    labels.retain(|entry| entry.target() != target);
    while labels.len() >= MAX_PROCESS_CUSTOM_LABELS {
        labels.remove(0);
    }
    labels.push(normalized.clone());
    Ok(normalized)
}

/// Remove the label attached to one exact live identity.
pub fn remove_process_custom_label(
    labels: &mut Vec<ProcessCustomLabelConfig>,
    target: ProcessLiveKey,
) -> bool {
    let before = labels.len();
    labels.retain(|entry| entry.target() != Some(target));
    labels.len() != before
}

/// Normalize a loaded configuration in place, keeping the last valid record
/// per identity and bounding the retained history.
pub fn normalize_process_custom_labels(labels: &mut Vec<ProcessCustomLabelConfig>) {
    let mut normalized = Vec::with_capacity(labels.len().min(MAX_PROCESS_CUSTOM_LABELS));
    for entry in labels.iter() {
        let Ok(entry) = sanitize_process_custom_label(entry) else {
            continue;
        };
        let target = entry.target();
        normalized.retain(|existing: &ProcessCustomLabelConfig| existing.target() != target);
        while normalized.len() >= MAX_PROCESS_CUSTOM_LABELS {
            normalized.remove(0);
        }
        normalized.push(entry);
    }
    *labels = normalized;
}

/// Resolve the configured custom label for one observed process row.
#[must_use]
pub fn process_custom_label_for(
    process: &ProcessItem,
    labels: &[ProcessCustomLabelConfig],
) -> Option<ProcessCustomLabel> {
    let key = ProcessLiveKey::from_process(process)?;
    let config = labels
        .iter()
        .rev()
        .find(|entry| entry.target() == Some(key))?;
    let normalized = sanitize_process_custom_label(config).ok()?;
    Some(ProcessCustomLabel {
        alias: (!normalized.alias.is_empty()).then_some(normalized.alias),
        category: (!normalized.category.is_empty()).then_some(normalized.category),
        highlight: normalized.highlight,
    })
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_custom_label_tests.rs"]
mod tests;
